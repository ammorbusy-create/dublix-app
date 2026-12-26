//! Moslash qoidasi. f = TTS uzunligi / segment uzunligi.
//!  * f <= 1.0       -> TTS qisqa/teng: tabiiy tezlik (1.0x), video tegilmaydi, qolgan joy sukut.
//!  * 1.0 < f <= 1.5 -> faqat audio tezlashadi (segment vaqtiga sig'adi), video tegilmaydi.
//!  * f > 1.5        -> 50/50: maqsad = (segment + TTS) / 2, lekin audio 1.65x dan oshmaydi.

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Fit {
    pub target_ms: i64,
    /// Audio tezligi (>1 tezlashadi, <1 sekinlashadi).
    pub audio_tempo: f64,
    /// Video tezligi (>1 tezlashadi, <1 sekinlashadi).
    pub video_tempo: f64,
    pub split: bool,
}

const MAX_AUDIO_TEMPO: f64 = 1.65;

pub fn fit(slot_ms: i64, tts_ms: i64) -> Fit {
    if slot_ms <= 0 || tts_ms <= 0 {
        return Fit { target_ms: slot_ms.max(0), audio_tempo: 1.0, video_tempo: 1.0, split: false };
    }
    let f = tts_ms as f64 / slot_ms as f64;
    if f <= 1.0 {
        Fit { target_ms: slot_ms, audio_tempo: 1.0, video_tempo: 1.0, split: false }
    } else if f <= 1.5 {
        Fit { target_ms: slot_ms, audio_tempo: f, video_tempo: 1.0, split: false }
    } else {
        let half = (slot_ms + tts_ms) as f64 / 2.0;
        let target = half.max(tts_ms as f64 / MAX_AUDIO_TEMPO);
        Fit {
            target_ms: target.round() as i64,
            audio_tempo: tts_ms as f64 / target,
            video_tempo: slot_ms as f64 / target,
            split: true,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn close(a: f64, b: f64) -> bool {
        (a - b).abs() < 1e-9
    }

    #[test]
    fn within_range_only_audio() {
        let f = fit(4000, 5000);
        assert_eq!(f.target_ms, 4000);
        assert!(close(f.audio_tempo, 1.25) && close(f.video_tempo, 1.0) && !f.split);
        let f = fit(4000, 2400); // 0.6 -> audio cho'zilmaydi, 1.0x qoladi
        assert_eq!(f.target_ms, 4000);
        assert!(close(f.audio_tempo, 1.0) && close(f.video_tempo, 1.0) && !f.split);
        let f = fit(4000, 6000); // aynan 1.5
        assert!(!f.split);
    }

    #[test]
    fn user_example_tts_longer() {
        let f = fit(3000, 6000);
        assert!(f.split);
        assert_eq!(f.target_ms, 4500);
        assert!(close(f.audio_tempo, 6000.0 / 4500.0)); // tezlashadi
        assert!(close(f.video_tempo, 3000.0 / 4500.0)); // video sekinlashadi
    }

    #[test]
    fn user_example_tts_shorter() {
        let f = fit(6000, 3000);
        assert!(!f.split);
        assert_eq!(f.target_ms, 6000);
        assert!(close(f.audio_tempo, 1.0)); // tabiiy ovoz, cho'zilmaydi
        assert!(close(f.video_tempo, 1.0)); // video tezlashmaydi
    }

    #[test]
    fn extreme_tts_clamps_audio_tempo() {
        let f = fit(1000, 5000);
        assert!(f.split);
        assert!(f.audio_tempo <= MAX_AUDIO_TEMPO + 1e-6);
        assert!(f.target_ms >= 3030);
    }

    #[test]
    fn degenerate() {
        assert_eq!(fit(0, 1000).audio_tempo, 1.0);
        assert_eq!(fit(1000, 0).video_tempo, 1.0);
    }
}
