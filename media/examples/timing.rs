use rmojo_media::*;
use std::{hint::black_box, net::UdpSocket, time::Instant};
fn report(name: &str, mut times: Vec<u128>) {
    times.sort_unstable();
    let n = times.len();
    println!(
        "{name} n={n}, ns p50={} p99={} max={}",
        times[n / 2],
        times[n * 99 / 100],
        times[n - 1]
    );
}
fn main() -> std::io::Result<()> {
    let s = UdpSocket::bind("127.0.0.1:0")?;
    let r = UdpSocket::bind("127.0.0.1:0")?;
    s.connect(r.local_addr()?)?;
    r.connect(s.local_addr()?)?;
    let receiver = LocalReceiver::new(r)?;
    let mut a = Audio::new(0, 8).unwrap();
    let mut v = Video::new(8).unwrap();
    let mut p = [0; PACKET];
    let mut out = [[0.; 2]; FRAMES];
    let (mut net, mut audio, mut video) = (vec![], vec![], vec![]);
    for i in 0..10000 {
        encode(i, &[[0.25, -0.25]; FRAMES], &mut p).unwrap();
        let t = Instant::now();
        s.send(&p)?;
        while receiver.drain(&mut a)?.0 == 0 {
            if t.elapsed().as_millis() > 500 {
                return Err(std::io::ErrorKind::TimedOut.into());
            }
            std::thread::yield_now();
        }
        net.push(t.elapsed().as_nanos());
        let t = Instant::now();
        assert!(a.render(black_box(&mut out)));
        black_box(&out);
        audio.push(t.elapsed().as_nanos());
        v.push(i * 16667, i).unwrap();
        let t = Instant::now();
        assert_eq!(black_box(v.present(i * 16667)), Some(i));
        video.push(t.elapsed().as_nanos());
    }
    report("loopback UDP send through PCM queue", net);
    report("render 120 frames", audio);
    report("video handle selection", video);
    Ok(())
}
