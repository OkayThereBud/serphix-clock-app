use serphix::media::*;

#[test]
fn rgb565_packing() {
    assert_eq!(rgb565(255, 255, 255), 0xFFFF);
    assert_eq!(rgb565(255, 0, 0), 0xF800);
    assert_eq!(rgb565(0, 255, 0), 0x07E0);
    assert_eq!(rgb565(0, 0, 255), 0x001F);
}

#[test]
fn image_is_cropped_to_screen() {
    // A 100×100 solid red PNG.
    let img = image::RgbImage::from_pixel(100, 100, image::Rgb([255, 0, 0]));
    let mut png = Vec::new();
    image::DynamicImage::ImageRgb8(img)
        .write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png)
        .unwrap();
    let (px, preview) = standby_image(&png).unwrap();
    assert_eq!(px.len(), 307_200);
    assert_eq!(&px[..2], &[0xF8, 0x00]);
    assert!(preview.starts_with(b"\x89PNG"));
}

#[test]
fn resample_and_encode() {
    let rate = 48_000;
    let samples: Vec<f32> = (0..rate).map(|i| (i as f32 * 440.0 * std::f32::consts::TAU / rate as f32).sin() * 0.5).collect();
    let pcm = Pcm { rate, samples };
    let down = resample(&pcm, VOICE_RATE);
    assert_eq!(down.samples.len(), 16_000);
    let mp3 = voice_mp3(&pcm).unwrap();
    // 1 s at 16 kbps is about 2 KB.
    assert!((1_000..4_000).contains(&mp3.len()), "{} bytes", mp3.len());
    // Decodes back to roughly 1 s of 16 kHz audio.
    let back = decode_audio(mp3, Some("mp3")).unwrap();
    assert_eq!(back.rate, 16_000);
    assert!((0.9..1.2).contains(&back.seconds()), "{} s", back.seconds());
}

#[test]
fn wav_header() {
    let w = wav(&Pcm { rate: 16_000, samples: vec![0.0; 10] });
    assert_eq!(&w[..4], b"RIFF");
    assert_eq!(w.len(), 44 + 20);
}
