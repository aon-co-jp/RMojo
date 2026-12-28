use rmojo_media::*;
fn packet(n: u64) -> [u8; PACKET] {
    let mut p = [0; PACKET];
    encode(n, &[[0.5, -0.5]; FRAMES], &mut p).unwrap();
    p
}
#[test]
fn order() {
    let mut a = Audio::new(u64::MAX, 3).unwrap();
    a.push(&packet(0)).unwrap();
    assert_eq!(a.ready(), 0);
    assert_eq!(a.push(&packet(0)), Err(Error::Duplicate));
    a.push(&packet(u64::MAX)).unwrap();
    assert_eq!(a.ready(), 2);
    let mut out = [[0.; 2]; FRAMES];
    assert!(a.render(&mut out));
    assert!(a.render(&mut out));
    assert_eq!(a.push(&packet(0)), Err(Error::OutsideWindow));
    assert_eq!(a.push(&packet(4)), Err(Error::OutsideWindow));
    let mut bad = packet(1);
    bad[8..12].copy_from_slice(&f32::NAN.to_le_bytes());
    assert_eq!(a.push(&bad), Err(Error::Invalid));
    assert_eq!(a.push(&bad[..10]), Err(Error::Invalid));
    a.reset(88);
    a.push(&packet(88)).unwrap();
    assert_eq!(a.ready(), 1);
}
#[test]
fn dropout() {
    let mut a = Audio::new(0, 4).unwrap();
    a.push(&packet(0)).unwrap();
    a.push(&packet(2)).unwrap();
    let mut out = [[0.; 2]; FRAMES];
    assert!(a.render(&mut out));
    for expected in [false, true] {
        let previous = out[FRAMES - 1];
        assert_eq!(a.render(&mut out), expected);
        assert_eq!(previous, out[0]);
        assert!(out.windows(2).all(|p| (p[0][0] - p[1][0]).abs() < 0.011));
    }
    assert_eq!(a.missing_frames(), 120);
}
#[test]
fn pacing() {
    let mut v = Video::new(3).unwrap();
    for t in [33334, 0, 16667] {
        v.push(t, t).unwrap()
    }
    assert_eq!(v.push(50001, 4), Err(Error::Full));
    assert_eq!(v.present(0), Some(0));
    assert_eq!(v.present(10000), None);
    assert_eq!(v.present(33334), Some(33334));
    assert_eq!(v.skipped(), 1);
    assert_eq!(v.push(16667, 7), Err(Error::OutsideWindow));
}
#[test]
fn jitter() {
    for delay in [0u64, 3] {
        let mut a = Audio::new(0, 8).unwrap();
        let mut v = Video::new(8).unwrap();
        let mut held = 0;
        for tick in 0..100 + delay {
            for n in tick.saturating_sub(3u64)..=tick {
                if n < 100 && n + if n % 5 == 0 { 3 } else { 0 } == tick {
                    let _ = a.push(&packet(n));
                    let _ = v.push(n * 16667, n);
                }
            }
            if tick >= delay {
                a.render(&mut [[0.; 2]; FRAMES]);
                if v.present((tick - delay) * 16667).is_none() {
                    held += 1
                }
            }
        }
        println!(
            "prefill={delay} audio_missing={} video_held={held}",
            a.missing_frames()
        );
        assert_eq!(
            (a.missing_frames(), held),
            if delay == 0 { (2400, 20) } else { (0, 0) }
        );
    }
}
#[test]
fn sync_playout() {
    let mut av = Playout::new(0, 8, 3, 8).unwrap();
    let mut out = [[1.; 2]; FRAMES];
    av.video.push(16667, 1).unwrap();
    av.video.push(0, 0).unwrap();
    for _ in 0..3 {
        assert_eq!(av.tick(&mut out), None);
        assert_eq!(out[0], [0.; 2]);
    }
    assert_eq!(av.clock_us(), 0);
    for n in 0..9 {
        if n != 4 {
            av.audio.push(&packet(n)).unwrap();
        }
        assert_eq!(
            av.tick(&mut out),
            match n {
                0 => Some(0),
                7 => Some(1),
                _ => None,
            }
        );
    }
    assert_eq!(av.audio.missing_frames(), 120);
    assert_eq!(av.clock_us(), 22500);
}
