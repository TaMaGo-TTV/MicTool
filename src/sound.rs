//! Audiodateien fürs Soundboard laden und auf 48 kHz Stereo bringen.

use crate::dsp::SR;
use std::fs::File;
use std::path::Path;
use symphonia::core::codecs::audio::AudioDecoderOptions;
use symphonia::core::errors::Error;
use symphonia::core::formats::TrackType;
use symphonia::core::formats::probe::Hint;
use symphonia::core::io::MediaSourceStream;

/// Stereo, 48 kHz, als i16 gespeichert (halb so viel RAM wie f32)
pub struct Clip {
    data: Vec<i16>,
}

/// Längere Dateien gehören nicht in ein Soundboard und würden den Speicher füllen.
const MAX_SECS: usize = 15 * 60;

impl Clip {
    pub fn from_f32(x: &[f32]) -> Self {
        Clip { data: x.iter().map(|v| (v.clamp(-1.0, 1.0) * 32767.0) as i16).collect() }
    }
    pub fn frames(&self) -> usize {
        self.data.len() / 2
    }
    #[inline]
    pub fn frame(&self, i: usize) -> (f32, f32) {
        (self.data[i * 2] as f32 / 32767.0, self.data[i * 2 + 1] as f32 / 32767.0)
    }

    pub fn load(path: &Path) -> Result<Clip, String> {
        let file = File::open(path).map_err(|e| format!("Datei nicht lesbar: {e}"))?;
        let mss = MediaSourceStream::new(Box::new(file), Default::default());
        let mut hint = Hint::new();
        if let Some(e) = path.extension().and_then(|e| e.to_str()) {
            hint.with_extension(e);
        }
        let mut format = symphonia::default::get_probe()
            .probe(&hint, mss, Default::default(), Default::default())
            .map_err(|_| "Unbekanntes Audioformat".to_string())?;
        let track = format.default_track(TrackType::Audio).ok_or("Keine Tonspur gefunden")?;
        let id = track.id;
        let params = track.codec_params.as_ref().and_then(|c| c.audio()).ok_or("Keine Tonspur gefunden")?;
        let mut dec = symphonia::default::get_codecs()
            .make_audio_decoder(params, &AudioDecoderOptions::default())
            .map_err(|_| "Codec wird nicht unterstützt".to_string())?;

        let mut stereo: Vec<f32> = vec![];
        let mut tmp: Vec<f32> = vec![];
        let mut rate = 0u32;
        // Ein Fehler beim Lesen bedeutet meist ein abgeschnittenes Dateiende: das Gelesene behalten
        while let Ok(Some(packet)) = format.next_packet() {
            if packet.track_id != id {
                continue;
            }
            match dec.decode(&packet) {
                Ok(buf) => {
                    rate = buf.spec().rate();
                    let ch = buf.spec().channels().count().max(1);
                    tmp.resize(buf.samples_interleaved(), 0.0);
                    buf.copy_to_slice_interleaved(&mut tmp);
                    stereo.extend(tmp.chunks_exact(ch).flat_map(|f| [f[0], f[if ch > 1 { 1 } else { 0 }]]));
                    if stereo.len() > MAX_SECS * rate as usize * 2 {
                        return Err("Datei ist länger als 15 Minuten".into());
                    }
                }
                Err(Error::DecodeError(_)) => {}
                Err(_) => break,
            }
        }
        if stereo.is_empty() {
            return Err("Datei enthält keinen Ton".into());
        }
        Ok(Clip::from_f32(&resample(&stereo, rate as f32)))
    }

    /// Kurzer Quittungston für Stummschalten (tief) und Freigeben (hoch)
    pub fn beep(on: bool) -> Clip {
        let f = if on { 880.0 } else { 440.0 };
        let n = (SR * 0.09) as usize;
        let x: Vec<f32> = (0..n)
            .flat_map(|i| {
                let t = i as f32 / n as f32;
                let v = (i as f32 * f / SR * std::f32::consts::TAU).sin() * (t * std::f32::consts::PI).sin() * 0.35;
                [v, v]
            })
            .collect();
        Clip::from_f32(&x)
    }
}

/// Gefensterter Sinc, stereo verschachtelt
fn resample(x: &[f32], rate: f32) -> Vec<f32> {
    if (rate - SR).abs() < 0.5 || rate < 1.0 {
        return x.to_vec();
    }
    const HALF: i64 = 16;
    let step = rate as f64 / SR as f64;
    let cut = (1.0 / step).min(1.0) * 0.97;
    let half = (HALF as f64 / cut.min(1.0)).ceil() as i64;
    let frames = x.len() / 2;
    let n = (frames as f64 / step) as usize;
    let mut out = Vec::with_capacity(n * 2);
    for i in 0..n {
        let pos = i as f64 * step;
        let base = pos.floor() as i64;
        let (mut l, mut r, mut sum) = (0.0f64, 0.0f64, 0.0f64);
        for k in -half + 1..=half {
            let j = base + k;
            if j < 0 || j as usize >= frames {
                continue;
            }
            let d = pos - j as f64;
            let a = d * cut * std::f64::consts::PI;
            let sinc = if a.abs() < 1e-9 { 1.0 } else { a.sin() / a };
            let w = sinc * (0.5 + 0.5 * (d / (half as f64 + 1.0) * std::f64::consts::PI).cos());
            l += x[j as usize * 2] as f64 * w;
            r += x[j as usize * 2 + 1] as f64 * w;
            sum += w;
        }
        let g = if sum.abs() > 1e-9 { 1.0 / sum } else { 0.0 };
        out.push((l * g) as f32);
        out.push((r * g) as f32);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn wav(rate: u32, ch: u16, secs: f32) -> Vec<u8> {
        let n = (rate as f32 * secs) as u32;
        let len = n * ch as u32 * 2;
        let mut v = vec![];
        v.extend(b"RIFF");
        v.extend((36 + len).to_le_bytes());
        v.extend(b"WAVEfmt ");
        v.extend(16u32.to_le_bytes());
        v.extend(1u16.to_le_bytes());
        v.extend(ch.to_le_bytes());
        v.extend(rate.to_le_bytes());
        v.extend((rate * ch as u32 * 2).to_le_bytes());
        v.extend((ch * 2).to_le_bytes());
        v.extend(16u16.to_le_bytes());
        v.extend(b"data");
        v.extend(len.to_le_bytes());
        for i in 0..n {
            let s = ((i as f32 / rate as f32 * 1000.0 * std::f32::consts::TAU).sin() * 16000.0) as i16;
            (0..ch).for_each(|_| v.extend(s.to_le_bytes()));
        }
        v
    }

    #[test]
    fn loads_and_resamples_wav() {
        for (rate, ch) in [(44_100, 1), (48_000, 2), (96_000, 2), (22_050, 1)] {
            let path = std::env::temp_dir().join(format!("mictool-test-{}-{rate}-{ch}.wav", std::process::id()));
            std::fs::write(&path, wav(rate, ch, 0.5)).unwrap();
            let clip = Clip::load(&path);
            std::fs::remove_file(&path).unwrap();
            let clip = clip.unwrap();
            assert!((clip.frames() as f32 - 24_000.0).abs() < 1200.0, "{rate}: {}", clip.frames());
            // 1 kHz muss 1 kHz bleiben: Nulldurchgänge zählen
            let mid: Vec<f32> = (4800..14_400).map(|i| clip.frame(i).0).collect();
            let zc = mid.windows(2).filter(|w| w[0] < 0.0 && w[1] >= 0.0).count();
            assert!((199..=201).contains(&zc), "{rate}: {zc}");
            let max = mid.iter().fold(0f32, |a, v| a.max(*v));
            assert!((max - 16000.0 / 32767.0).abs() < 0.01, "{rate}: {max}");
        }
        assert!(Clip::load(Path::new("gibtsnicht.mp3")).is_err());
    }
}
