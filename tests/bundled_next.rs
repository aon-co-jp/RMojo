#![cfg(feature = "next-io")]
use rmojo::{media, rnextcore, rnextio};

#[test]
fn bundled_audio_path() {
    let pool = rnextcore::Buffers::new(1, media::PACKET).unwrap();
    let mut audio = media::Audio::new(0, 8).unwrap();
    let mut packet = pool.take().unwrap();
    let samples = [[0.25, -0.25]; media::FRAMES];
    media::encode(0, &samples, (&mut packet[..]).try_into().unwrap()).unwrap();
    rnextio::check_datagram(&packet, Some(1200)).unwrap();
    assert_eq!(rnextio::media::threshold(2, 8, 1, 1).unwrap(), 4);
    audio.push(&packet).unwrap();
    drop(packet);
    assert!(pool.take().unwrap().iter().all(|&b| b == 0));
    let mut out = [[0.; 2]; media::FRAMES];
    assert!(audio.render(&mut out));
    assert_eq!(out, samples);
}
