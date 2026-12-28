#![forbid(unsafe_code)]
//! Bounded playout primitives. Feed packets from an authenticated transport.
use std::{collections::VecDeque, io, net::UdpSocket};

pub const FRAMES: usize = 120;
pub const PACKET: usize = 8 + FRAMES * 8;
pub type Block = [[f32; 2]; FRAMES];

#[derive(Debug, PartialEq, Eq)]
pub enum Error {
    Invalid,
    OutsideWindow,
    Duplicate,
    Full,
}

/// 48 kHz, stereo f32. Sequence number and samples use little endian.
pub fn encode(seq: u64, samples: &Block, out: &mut [u8; PACKET]) -> Result<(), Error> {
    out[..8].copy_from_slice(&seq.to_le_bytes());
    for (v, bytes) in samples
        .iter()
        .flatten()
        .zip(out[8..].as_chunks_mut::<4>().0)
    {
        if !(-1.0..=1.0).contains(v) {
            return Err(Error::Invalid);
        }
        bytes.copy_from_slice(&v.to_le_bytes());
    }
    Ok(())
}

pub struct Audio {
    cursor: usize,
    slots: Box<[Option<Block>]>,
    next: u64,
    last: [f32; 2],
    fade_in: bool,
    missing: u64,
}
impl Audio {
    /// first is the negotiated first sequence number. 2..=40 packets of storage.
    pub fn new(first: u64, capacity: usize) -> Result<Self, Error> {
        if !(2..=40).contains(&capacity) {
            return Err(Error::Invalid);
        }
        Ok(Self {
            cursor: 0,
            slots: vec![None; capacity].into_boxed_slice(),
            next: first,
            last: [0.; 2],
            fade_in: false,
            missing: 0,
        })
    }
    pub fn push(&mut self, data: &[u8]) -> Result<(), Error> {
        if data.len() != PACKET {
            return Err(Error::Invalid);
        }
        let seq = u64::from_le_bytes(data[..8].try_into().unwrap());
        let offset = seq.wrapping_sub(self.next);
        if offset >= self.slots.len() as u64 {
            return Err(Error::OutsideWindow);
        }
        let idx = self.index(offset);
        if self.slots[idx].is_some() {
            return Err(Error::Duplicate);
        }
        let mut block = [[0.; 2]; FRAMES];
        for (sample, b) in block.iter_mut().flatten().zip(data[8..].as_chunks::<4>().0) {
            *sample = f32::from_le_bytes(*b);
            if !(-1.0..=1.0).contains(sample) {
                return Err(Error::Invalid);
            }
        }
        self.slots[idx] = Some(block);
        Ok(())
    }
    fn index(&self, offset: u64) -> usize {
        (self.cursor + offset as usize) % self.slots.len()
    }
    pub fn ready(&self) -> usize {
        (0..self.slots.len())
            .take_while(|&i| self.slots[self.index(i as u64)].is_some())
            .count()
    }
    pub fn missing_frames(&self) -> u64 {
        self.missing
    }
    /// Consume exactly 2.5 ms. No socket access, locking, allocation or timer.
    pub fn render(&mut self, out: &mut Block) -> bool {
        let data = self.slots[self.cursor].take();
        self.cursor = (self.cursor + 1) % self.slots.len();
        self.next = self.next.wrapping_add(1);
        let ok = data.is_some();
        if let Some(block) = data {
            *out = block;
            if self.fade_in {
                for (i, frame) in out.iter_mut().take(48).enumerate() {
                    let gain = i as f32 / 47.;
                    for v in frame {
                        *v *= gain
                    }
                }
            }
        } else {
            self.missing = self.missing.saturating_add(FRAMES as u64);
            for (i, frame) in out.iter_mut().enumerate() {
                let gain = (47usize.saturating_sub(i)) as f32 / 47.;
                *frame = self.last.map(|v| v * gain);
            }
        }
        self.last = out[FRAMES - 1];
        self.fade_in = !ok;
        ok
    }
    /// Discard stale packets after a seek or long interruption.
    pub fn reset(&mut self, first: u64) {
        self.slots.fill(None);
        self.cursor = 0;
        self.next = first;
        self.last = [0.; 2];
        self.fade_in = true;
    }
}

/// Connected local sockets only. Bounded work even if arrivals never stop.
pub struct LocalReceiver(UdpSocket);
impl LocalReceiver {
    pub fn new(socket: UdpSocket) -> io::Result<Self> {
        if !socket.local_addr()?.ip().is_loopback() || !socket.peer_addr()?.ip().is_loopback() {
            return Err(io::ErrorKind::PermissionDenied.into());
        }
        socket.set_nonblocking(true)?;
        Ok(Self(socket))
    }
    pub fn drain(&self, q: &mut Audio) -> io::Result<(usize, usize)> {
        let mut buf = [0; PACKET + 1];
        let (mut good, mut dropped) = (0, 0);
        for _ in 0..16 {
            match self.0.recv(&mut buf) {
                Ok(n) => {
                    if q.push(&buf[..n]).is_ok() {
                        good += 1
                    } else {
                        dropped += 1
                    }
                }
                Err(e) if e.kind() == io::ErrorKind::WouldBlock => break,
                Err(e) => return Err(e),
            }
        }
        Ok((good, dropped))
    }
}

/// Decoded display handles only. Use a common audio/video presentation clock in microseconds.
pub struct Video<T: Copy> {
    queue: VecDeque<(u64, T)>,
    capacity: usize,
    shown: Option<u64>,
    skipped: u64,
}
impl<T: Copy> Video<T> {
    pub fn new(capacity: usize) -> Result<Self, Error> {
        if !(1..=32).contains(&capacity) {
            return Err(Error::Invalid);
        }
        Ok(Self {
            queue: VecDeque::with_capacity(capacity),
            capacity,
            shown: None,
            skipped: 0,
        })
    }
    pub fn push(&mut self, pts: u64, frame: T) -> Result<(), Error> {
        if self.shown.is_some_and(|t| pts <= t) {
            return Err(Error::OutsideWindow);
        }
        let i = self.queue.partition_point(|(t, _)| *t < pts);
        if self.queue.get(i).is_some_and(|(t, _)| *t == pts) {
            return Err(Error::Duplicate);
        }
        if self.queue.len() == self.capacity {
            return Err(Error::Full);
        }
        self.queue.insert(i, (pts, frame));
        Ok(())
    }
    /// None means retain the previous image. Never sleep for a future frame.
    pub fn present(&mut self, now: u64) -> Option<T> {
        let mut result = None;
        while self.queue.front().is_some_and(|(t, _)| *t <= now) {
            let (t, frame) = self.queue.pop_front().unwrap();
            if result.is_some() {
                self.skipped = self.skipped.saturating_add(1)
            }
            result = Some(frame);
            self.shown = Some(t);
        }
        result
    }
    pub fn skipped(&self) -> u64 {
        self.skipped
    }
}

/// Run on a 48 kHz callback clock. Time advances even during loss concealment.
/// Audio sequence numbers and video PTS start at the same media origin.
pub struct Playout<T: Copy> {
    pub audio: Audio,
    pub video: Video<T>,
    startup: u8,
    clock_us: u64,
}
impl<T: Copy> Playout<T> {
    pub fn new(
        first: u64,
        window: usize,
        prefill: u8,
        video_capacity: usize,
    ) -> Result<Self, Error> {
        if prefill as usize >= window {
            return Err(Error::Invalid);
        }
        Ok(Self {
            audio: Audio::new(first, window)?,
            video: Video::new(video_capacity)?,
            startup: prefill,
            clock_us: 0,
        })
    }
    pub fn clock_us(&self) -> u64 {
        self.clock_us
    }
    /// No waiting on an empty queue. During startup emit silence without advancing media time.
    pub fn tick(&mut self, out: &mut Block) -> Option<T> {
        if self.startup != 0 {
            self.startup -= 1;
            out.fill([0.; 2]);
            return None;
        }
        self.audio.render(out);
        let frame = self.video.present(self.clock_us);
        self.clock_us = self.clock_us.saturating_add(2500);
        frame
    }
}
