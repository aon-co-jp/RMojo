#![forbid(unsafe_code)]
use std::{
    io,
    ops::{Deref, DerefMut},
    sync::mpsc,
    thread,
};

/// Sum a nonnegative half-open range without changing checked i64 overflow semantics.
/// Other ranges return None so the caller can use its ordinary interpreter.
#[inline]
pub fn range_sum(initial: i64, start: i64, end: i64) -> Option<i64> {
    if start < 0 || end < start {
        return None;
    }
    let count = i128::from(end - start);
    let sum = (i128::from(start) + i128::from(end) - 1) * count / 2;
    i64::try_from(i128::from(initial) + sum).ok()
}

/// Mathematical sum with one final i64 range check. Use for bulk data, not VM stepwise addition.
pub fn parallel_sum(values: &[i64], workers: usize) -> io::Result<i64> {
    if !(1..=64).contains(&workers) {
        return Err(io::ErrorKind::InvalidInput.into());
    }
    let n = workers
        .min(values.len().div_ceil(32768))
        .min(thread::available_parallelism().map_or(1, usize::from));
    let sum = |chunk: &[i64]| chunk.iter().map(|&v| i128::from(v)).sum::<i128>();
    let total = if n <= 1 {
        sum(values)
    } else {
        thread::scope(|scope| -> io::Result<i128> {
            let mut jobs = Vec::with_capacity(n);
            for chunk in values.chunks(values.len().div_ceil(n)) {
                jobs.push(thread::Builder::new().spawn_scoped(scope, move || sum(chunk))?);
            }
            let mut total = 0;
            for j in jobs {
                total += j.join().map_err(|_| io::Error::other("worker failed"))?;
            }
            Ok(total)
        })?
    };
    i64::try_from(total).map_err(|_| io::Error::new(io::ErrorKind::InvalidData, "sum overflow"))
}

/// A single owner lends bounded byte buffers to worker threads. No waiting on exhaustion.
pub struct Buffers {
    tx: mpsc::SyncSender<Vec<u8>>,
    rx: mpsc::Receiver<Vec<u8>>,
}
pub struct Lease {
    bytes: Vec<u8>,
    tx: mpsc::SyncSender<Vec<u8>>,
}
impl Buffers {
    pub fn new(count: usize, size: usize) -> io::Result<Self> {
        if !(1..=4096).contains(&count) || size == 0 || size > (64 * 1024 * 1024) / count {
            return Err(io::ErrorKind::InvalidInput.into());
        }
        let (tx, rx) = mpsc::sync_channel(count);
        for _ in 0..count {
            tx.try_send(vec![0; size]).map_err(io::Error::other)?
        }
        Ok(Self { tx, rx })
    }
    pub fn take(&self) -> Option<Lease> {
        self.rx.try_recv().ok().map(|bytes| Lease {
            bytes,
            tx: self.tx.clone(),
        })
    }
}
impl Deref for Lease {
    type Target = [u8];
    fn deref(&self) -> &[u8] {
        &self.bytes
    }
}
impl DerefMut for Lease {
    fn deref_mut(&mut self) -> &mut [u8] {
        &mut self.bytes
    }
}
impl Drop for Lease {
    fn drop(&mut self) {
        self.bytes.fill(0);
        let _ = self.tx.try_send(std::mem::take(&mut self.bytes));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn range() {
        for start in 0..64 {
            for end in start..100 {
                assert_eq!(
                    range_sum(-20, start, end),
                    Some(-20 + (start..end).sum::<i64>())
                );
            }
        }
        assert_eq!(range_sum(i64::MAX, 0, 2), None);
        assert_eq!(range_sum(1, -1, 2), None);
        assert_eq!(range_sum(i64::MIN, 0, i64::MAX), None);
    }
    #[test]
    fn bulk() {
        let data = vec![3; 150000];
        assert_eq!(parallel_sum(&data, 4).unwrap(), 450000);
        assert!(parallel_sum(&[i64::MAX, 1], 1).is_err());
        assert_eq!(parallel_sum(&[], 2).unwrap(), 0);
        assert!(parallel_sum(&[], 0).is_err());
    }
    #[test]
    fn reuse() {
        let pool = Buffers::new(1, 128).unwrap();
        let mut buf = pool.take().unwrap();
        buf[0] = 99;
        assert!(pool.take().is_none());
        thread::spawn(move || drop(buf)).join().unwrap();
        assert_eq!(pool.take().unwrap()[0], 0);
        assert!(Buffers::new(4096, usize::MAX).is_err());
    }
}
