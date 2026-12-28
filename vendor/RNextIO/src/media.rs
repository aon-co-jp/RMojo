use hyper::body::Bytes;
use std::{io, time::Duration};
use tokio::sync::mpsc;

/// All sizes are in datagrams. Only one producer may feed each queue.
#[inline]
pub fn threshold(base: usize, capacity: usize, block: usize, missing: u64) -> io::Result<usize> {
    if block == 0 || block > capacity || base > capacity - block || capacity > 4800 {
        return Err(io::ErrorKind::InvalidInput.into());
    }
    Ok((base + if missing > 0 { 2 } else { 0 }).min(capacity - block))
}

fn reserve(
    tx: &mpsc::Sender<Bytes>,
    base: usize,
    missing: u64,
) -> io::Result<mpsc::Permit<'_, Bytes>> {
    let capacity = tx.max_capacity();
    let limit = threshold(base, capacity, 1, missing)?;
    if tx.is_closed() {
        return Err(io::ErrorKind::BrokenPipe.into());
    }
    if capacity - tx.capacity() > limit {
        return Err(io::ErrorKind::WouldBlock.into());
    }
    tx.try_reserve().map_err(|e| match e {
        mpsc::error::TrySendError::Full(_) => io::ErrorKind::WouldBlock.into(),
        mpsc::error::TrySendError::Closed(_) => io::ErrorKind::BrokenPipe.into(),
    })
}

/// The only await is network I/O. No VM, worker dispatch or per-packet policy timer.
pub async fn receive(
    conn: &quinn::Connection,
    tx: &mpsc::Sender<Bytes>,
    base: usize,
    missing: u64,
) -> io::Result<()> {
    let permit = reserve(tx, base, missing)?;
    let data = tokio::time::timeout(Duration::from_secs(2), conn.read_datagram()).await??;
    crate::check_datagram(&data, Some(1200))?;
    permit.send(data);
    Ok(())
}

#[test]
fn queue() {
    let (tx, mut rx) = mpsc::channel(3);
    reserve(&tx, 0, 0).unwrap().send(Bytes::from_static(b"a"));
    assert_eq!(
        reserve(&tx, 0, 0).unwrap_err().kind(),
        io::ErrorKind::WouldBlock
    );
    reserve(&tx, 0, 1).unwrap().send(Bytes::from_static(b"b"));
    reserve(&tx, 0, 1).unwrap().send(Bytes::from_static(b"c"));
    assert!(reserve(&tx, 0, 1).is_err());
    for want in [b"a", b"b", b"c"] {
        assert_eq!(&rx.try_recv().unwrap()[..], want)
    }
    drop(rx);
    assert_eq!(
        reserve(&tx, 0, 1).unwrap_err().kind(),
        io::ErrorKind::BrokenPipe
    );
}
