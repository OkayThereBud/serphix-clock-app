//! Media the clock accepts: the standby image (RGB565) and voice recordings (16 kHz mono MP3).

use std::sync::mpsc;
use std::thread::JoinHandle;

use anyhow::{anyhow, bail, Context, Result};
use image::imageops::FilterType;

/// Standby image size the app produces.
pub const IMAGE_WIDTH: u32 = 320;
pub const IMAGE_HEIGHT: u32 = 480;
/// Voice format the app records and encodes.
pub const VOICE_RATE: u32 = 16_000;
/// Longest recording we keep, in seconds.
pub const MAX_RECORDING_SECS: u32 = 60;

/// Decodes any common image, crops it to fill 320×480 and converts it to RGB565 big-endian.
/// Also returns a PNG of the cropped picture for previews.
pub fn standby_image(bytes: &[u8]) -> Result<(Vec<u8>, Vec<u8>)> {
    let img = image::load_from_memory(bytes).context("could not read the image")?;
    let img = img.resize_to_fill(IMAGE_WIDTH, IMAGE_HEIGHT, FilterType::Lanczos3).to_rgb8();
    let mut out = Vec::with_capacity((IMAGE_WIDTH * IMAGE_HEIGHT * 2) as usize);
    for p in img.pixels() {
        out.extend_from_slice(&rgb565(p[0], p[1], p[2]).to_be_bytes());
    }
    let mut png = Vec::new();
    image::DynamicImage::ImageRgb8(img)
        .write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png)
        .context("could not make the preview")?;
    Ok((out, png))
}

/// Packs 8-bit RGB into RGB565, as Android's `Bitmap.Config.RGB_565` does.
pub fn rgb565(r: u8, g: u8, b: u8) -> u16 {
    ((r as u16 >> 3) << 11) | ((g as u16 >> 2) << 5) | (b as u16 >> 3)
}

/// Mono audio as floats in -1..1.
#[derive(Debug, Clone, Default)]
pub struct Pcm {
    pub rate: u32,
    pub samples: Vec<f32>,
}

impl Pcm {
    pub fn seconds(&self) -> f32 {
        if self.rate == 0 {
            0.0
        } else {
            self.samples.len() as f32 / self.rate as f32
        }
    }
}

/// Averages interleaved channels down to mono.
pub fn downmix(interleaved: &[f32], channels: usize) -> Vec<f32> {
    if channels <= 1 {
        return interleaved.to_vec();
    }
    interleaved.chunks(channels).map(|f| f.iter().sum::<f32>() / f.len() as f32).collect()
}

/// Resamples mono audio. When going down, a windowed-sinc low-pass removes what would alias.
pub fn resample(input: &Pcm, rate: u32) -> Pcm {
    if input.rate == rate || input.samples.is_empty() || input.rate == 0 {
        return Pcm { rate, samples: input.samples.clone() };
    }
    let filtered = if rate < input.rate {
        low_pass(&input.samples, 0.45 * rate as f32 / input.rate as f32)
    } else {
        input.samples.clone()
    };
    let step = input.rate as f64 / rate as f64;
    let len = (filtered.len() as f64 / step).floor() as usize;
    let mut out = Vec::with_capacity(len);
    for i in 0..len {
        let pos = i as f64 * step;
        let i0 = pos.floor() as usize;
        let frac = (pos - i0 as f64) as f32;
        let a = filtered[i0];
        let b = *filtered.get(i0 + 1).unwrap_or(&a);
        out.push(a + (b - a) * frac);
    }
    Pcm { rate, samples: out }
}

/// FIR low-pass; `cutoff` is a fraction of the sample rate (0–0.5).
fn low_pass(x: &[f32], cutoff: f32) -> Vec<f32> {
    const TAPS: usize = 63;
    let m = (TAPS - 1) as f32;
    let mut h: Vec<f32> = (0..TAPS)
        .map(|n| {
            let t = n as f32 - m / 2.0;
            let sinc = if t == 0.0 { 2.0 * cutoff } else { (2.0 * std::f32::consts::PI * cutoff * t).sin() / (std::f32::consts::PI * t) };
            let window = 0.42 - 0.5 * (2.0 * std::f32::consts::PI * n as f32 / m).cos() + 0.08 * (4.0 * std::f32::consts::PI * n as f32 / m).cos();
            sinc * window
        })
        .collect();
    let sum: f32 = h.iter().sum();
    h.iter_mut().for_each(|v| *v /= sum);
    let half = TAPS / 2;
    (0..x.len())
        .map(|i| {
            let mut acc = 0.0;
            for (k, hk) in h.iter().enumerate() {
                let j = i as isize + k as isize - half as isize;
                if j >= 0 && (j as usize) < x.len() {
                    acc += hk * x[j as usize];
                }
            }
            acc
        })
        .collect()
}

fn to_i16(samples: &[f32]) -> Vec<i16> {
    samples.iter().map(|s| (s.clamp(-1.0, 1.0) * i16::MAX as f32).round() as i16).collect()
}

/// Encodes 16 kHz mono audio the way the app's LAME settings do: 16 kbps CBR, quality 7.
pub fn encode_mp3(pcm: &Pcm) -> Result<Vec<u8>> {
    use mp3lame_encoder::{Bitrate, Builder, FlushNoGap, MonoPcm, Quality};
    let pcm = resample(pcm, VOICE_RATE);
    let mut enc = Builder::new()
        .ok_or_else(|| anyhow!("LAME did not start"))?
        .with_num_channels(1)
        .map_err(|e| anyhow!("LAME channels: {e:?}"))?
        .with_sample_rate(VOICE_RATE)
        .map_err(|e| anyhow!("LAME sample rate: {e:?}"))?
        .with_brate(Bitrate::Kbps16)
        .map_err(|e| anyhow!("LAME bitrate: {e:?}"))?
        .with_quality(Quality::Ok)
        .map_err(|e| anyhow!("LAME quality: {e:?}"))?
        .build()
        .map_err(|e| anyhow!("LAME build: {e:?}"))?;
    let samples = to_i16(&pcm.samples);
    let mut out = Vec::new();
    for block in samples.chunks(16_000) {
        out.reserve(mp3lame_encoder::max_required_buffer_size(block.len()));
        enc.encode_to_vec(MonoPcm(block), &mut out).map_err(|e| anyhow!("LAME encode: {e:?}"))?;
    }
    out.reserve(7200);
    enc.flush_to_vec::<FlushNoGap>(&mut out).map_err(|e| anyhow!("LAME flush: {e:?}"))?;
    Ok(out)
}

/// Decodes an audio file (MP3, WAV, FLAC, OGG, M4A…) to mono.
pub fn decode_audio(bytes: Vec<u8>, extension: Option<&str>) -> Result<Pcm> {
    use symphonia::core::codecs::audio::AudioDecoderOptions;
    use symphonia::core::codecs::CodecParameters;
    use symphonia::core::errors::Error;
    use symphonia::core::formats::probe::Hint;
    use symphonia::core::formats::{FormatOptions, TrackType};
    use symphonia::core::io::{MediaSourceStream, MediaSourceStreamOptions};
    use symphonia::core::meta::MetadataOptions;

    let mss = MediaSourceStream::new(Box::new(std::io::Cursor::new(bytes)), MediaSourceStreamOptions::default());
    let mut hint = Hint::new();
    if let Some(ext) = extension {
        hint.with_extension(ext);
    }
    let mut reader = symphonia::default::get_probe()
        .probe(&hint, mss, FormatOptions::default(), MetadataOptions::default())
        .context("not an audio file this program can read")?;
    let track = reader.default_track(TrackType::Audio).ok_or_else(|| anyhow!("the file has no audio track"))?;
    let track_id = track.id;
    let Some(CodecParameters::Audio(params)) = track.codec_params.clone() else {
        bail!("the audio track has no codec information");
    };
    let mut decoder = symphonia::default::get_codecs()
        .make_audio_decoder(&params, &AudioDecoderOptions::default())
        .context("unsupported audio codec")?;

    let mut rate = 0;
    let mut mono = Vec::new();
    let mut buf: Vec<f32> = Vec::new();
    loop {
        let packet = match reader.next_packet() {
            Ok(Some(p)) => p,
            Ok(None) => break,
            Err(Error::IoError(e)) if e.kind() == std::io::ErrorKind::UnexpectedEof => break,
            Err(e) => return Err(e).context("could not read the audio"),
        };
        if packet.track_id != track_id {
            continue;
        }
        let decoded = match decoder.decode(&packet) {
            Ok(d) => d,
            Err(Error::DecodeError(_)) => continue,
            Err(e) => return Err(e).context("could not decode the audio"),
        };
        rate = decoded.spec().rate();
        let channels = decoded.spec().channels().count().max(1);
        buf.clear();
        decoded.copy_to_vec_interleaved(&mut buf);
        mono.extend(downmix(&buf, channels));
        if rate > 0 && mono.len() > (rate * MAX_RECORDING_SECS) as usize {
            mono.truncate((rate * MAX_RECORDING_SECS) as usize);
            break;
        }
    }
    if rate == 0 || mono.is_empty() {
        bail!("the file holds no audio");
    }
    Ok(Pcm { rate, samples: mono })
}

/// A microphone recording in progress. The cpal stream lives on its own thread.
pub struct Recorder {
    stop: mpsc::Sender<()>,
    handle: JoinHandle<Result<Pcm>>,
}

impl Recorder {
    /// Starts recording from the default input device.
    pub fn start() -> Result<Recorder> {
        let (stop_tx, stop_rx) = mpsc::channel::<()>();
        let (ready_tx, ready_rx) = mpsc::channel::<Result<()>>();
        let handle = std::thread::spawn(move || record_thread(stop_rx, ready_tx));
        match ready_rx.recv() {
            Ok(Ok(())) => Ok(Recorder { stop: stop_tx, handle }),
            Ok(Err(e)) => Err(e),
            Err(_) => Err(handle.join().map_err(|_| anyhow!("recording thread crashed"))?.err().unwrap_or_else(|| anyhow!("recording failed"))),
        }
    }

    /// Stops recording and returns the audio.
    pub fn stop(self) -> Result<Pcm> {
        let _ = self.stop.send(());
        self.handle.join().map_err(|_| anyhow!("recording thread crashed"))?
    }
}

fn record_thread(stop: mpsc::Receiver<()>, ready: mpsc::Sender<Result<()>>) -> Result<Pcm> {
    use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
    use cpal::SampleFormat;
    use std::sync::{Arc, Mutex};

    let setup = || -> Result<(cpal::Stream, Arc<Mutex<Vec<f32>>>, u32)> {
        let host = cpal::default_host();
        let device = host.default_input_device().ok_or_else(|| anyhow!("no microphone found"))?;
        let supported = device.default_input_config().context("the microphone has no usable format")?;
        let rate = supported.sample_rate();
        let channels = supported.channels() as usize;
        let config = supported.config();
        let data = Arc::new(Mutex::new(Vec::<f32>::new()));
        let limit = (rate * MAX_RECORDING_SECS) as usize;
        let err = |e| eprintln!("microphone error: {e}");
        macro_rules! stream {
            ($t:ty, $conv:expr) => {{
                let data = data.clone();
                device.build_input_stream::<$t, _, _>(
                    config.clone(),
                    move |input: &[$t], _| {
                        let conv: fn($t) -> f32 = $conv;
                        let mut d = data.lock().unwrap();
                        if d.len() < limit {
                            let f: Vec<f32> = input.iter().map(|s| conv(*s)).collect();
                            d.extend(downmix(&f, channels));
                        }
                    },
                    err,
                    None,
                )?
            }};
        }
        let stream = match supported.sample_format() {
            SampleFormat::F32 => stream!(f32, |s| s),
            SampleFormat::I16 => stream!(i16, |s| s as f32 / 32768.0),
            SampleFormat::I32 => stream!(i32, |s| s as f32 / 2_147_483_648.0),
            SampleFormat::U16 => stream!(u16, |s| (s as f32 - 32768.0) / 32768.0),
            SampleFormat::U8 => stream!(u8, |s| (s as f32 - 128.0) / 128.0),
            other => bail!("unsupported microphone sample format {other:?}"),
        };
        stream.play().context("could not start the microphone")?;
        Ok((stream, data, rate))
    };
    let (stream, data, rate) = match setup() {
        Ok(v) => {
            let _ = ready.send(Ok(()));
            v
        }
        Err(e) => {
            let msg = format!("{e:#}");
            let _ = ready.send(Err(e));
            bail!(msg);
        }
    };
    let _ = stop.recv();
    drop(stream);
    let samples = std::mem::take(&mut *data.lock().unwrap());
    Ok(Pcm { rate, samples })
}

/// Recording or file → the MP3 bytes the clock wants.
pub fn voice_mp3(pcm: &Pcm) -> Result<Vec<u8>> {
    if pcm.samples.is_empty() {
        bail!("the recording is empty");
    }
    encode_mp3(pcm)
}

/// 16-bit WAV of the audio, so the UI can play back what will be sent.
pub fn wav(pcm: &Pcm) -> Vec<u8> {
    let data = to_i16(&pcm.samples);
    let bytes = (data.len() * 2) as u32;
    let mut out = Vec::with_capacity(44 + bytes as usize);
    out.extend_from_slice(b"RIFF");
    out.extend_from_slice(&(36 + bytes).to_le_bytes());
    out.extend_from_slice(b"WAVEfmt ");
    out.extend_from_slice(&16u32.to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes());
    out.extend_from_slice(&pcm.rate.to_le_bytes());
    out.extend_from_slice(&(pcm.rate * 2).to_le_bytes());
    out.extend_from_slice(&2u16.to_le_bytes());
    out.extend_from_slice(&16u16.to_le_bytes());
    out.extend_from_slice(b"data");
    out.extend_from_slice(&bytes.to_le_bytes());
    for s in data {
        out.extend_from_slice(&s.to_le_bytes());
    }
    out
}
