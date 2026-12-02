//! TTS bo'laklarini yangi vaqt chizig'iga qo'yib, bitta mono WAV hosil qilish.
use anyhow::Result;
use std::path::Path;

pub const SAMPLE_RATE: u32 = 44_100;

pub fn read_wav(path: &Path) -> Result<Vec<f32>> {
    let mut r = hound::WavReader::open(path)?;
    let spec = r.spec();
    let samples: Vec<f32> = match spec.sample_format {
        hound::SampleFormat::Float => r.samples::<f32>().collect::<std::result::Result<_, _>>()?,
        hound::SampleFormat::Int => {
            let max = (1i64 << (spec.bits_per_sample - 1)) as f32;
            r.samples::<i32>().map(|s| s.map(|v| v as f32 / max)).collect::<std::result::Result<_, _>>()?
        }
    };
    Ok(samples)
}

pub fn ms_to_samples(ms: i64) -> usize {
    (ms.max(0) as u64 * SAMPLE_RATE as u64 / 1000) as usize
}

/// `clips`: (boshlanish ms, mono 44.1 kHz PCM). Ustma-ust tushsa, qo'shiladi.
pub fn mix(total_ms: i64, clips: &[(i64, Vec<f32>)]) -> Vec<f32> {
    let mut buf = vec![0f32; ms_to_samples(total_ms)];
    for (start, pcm) in clips {
        let off = ms_to_samples(*start);
        for (i, s) in pcm.iter().enumerate() {
            if let Some(b) = buf.get_mut(off + i) {
                *b += *s;
            }
        }
    }
    for b in &mut buf {
        *b = b.clamp(-1.0, 1.0);
    }
    buf
}

pub fn write_wav(path: &Path, pcm: &[f32]) -> Result<()> {
    let spec = hound::WavSpec { channels: 1, sample_rate: SAMPLE_RATE, bits_per_sample: 16, sample_format: hound::SampleFormat::Int };
    let mut w = hound::WavWriter::create(path, spec)?;
    for s in pcm {
        w.write_sample((s.clamp(-1.0, 1.0) * 32767.0) as i16)?;
    }
    w.finalize()?;
    Ok(())
}

/// Interleaved float WAV (1 yoki 2 kanal).
pub fn write_wav_f32(path: &Path, pcm: &[f32], channels: u16) -> Result<()> {
    let spec = hound::WavSpec { channels, sample_rate: SAMPLE_RATE, bits_per_sample: 32, sample_format: hound::SampleFormat::Float };
    let mut w = hound::WavWriter::create(path, spec)?;
    for s in pcm {
        w.write_sample(*s)?;
    }
    w.finalize()?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn places_clips_at_offsets_and_clamps() {
        let clip = vec![0.8f32; 441]; // 10 ms
        let out = mix(100, &[(20, clip.clone()), (20, clip.clone()), (90, clip)]);
        assert_eq!(out.len(), 4410);
        assert_eq!(out[0], 0.0);
        assert_eq!(out[ms_to_samples(25)], 1.0); // 0.8+0.8 clamp
        assert!(out[ms_to_samples(95)] > 0.7);
        assert_eq!(out.len(), ms_to_samples(100)); // oxiridan oshgani kesildi
    }

    #[test]
    fn wav_roundtrip() {
        let dir = std::env::temp_dir().join("dublix_mix_test.wav");
        write_wav(&dir, &[0.0, 0.5, -0.5]).unwrap();
        let r = read_wav(&dir).unwrap();
        assert_eq!(r.len(), 3);
        assert!((r[1] - 0.5).abs() < 0.001);
    }
}
