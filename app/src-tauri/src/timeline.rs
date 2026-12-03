//! Bo'lak (part) uchun yangi vaqt chizig'i: qaysi video qismi qancha tezlikda olinadi va TTS bo'laklari qayerga qo'yiladi.
use crate::{srt::Seg, timing};

/// Manba videosining [src_start, src_end) qismi `tempo` tezlikda olinadi va `out_ms` uzunlikda chiqadi.
#[derive(Clone, Debug, PartialEq)]
pub struct Piece {
    pub src_start_ms: i64,
    pub src_end_ms: i64,
    pub tempo: f64,
    pub out_ms: i64,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Placement {
    pub seg_index: usize,
    /// Yangi vaqt chizig'idagi boshlanish.
    pub out_start_ms: i64,
    pub target_ms: i64,
    pub audio_tempo: f64,
}

pub struct Timeline {
    pub pieces: Vec<Piece>,
    pub placements: Vec<Placement>,
    pub total_ms: i64,
}

/// `segs` — bo'lak ichidagi (0 dan boshlanadigan) tarjima segmentlari, `tts_ms[i]` — i-segment TTS uzunligi.
pub fn build(part_len_ms: i64, segs: &[Seg], tts_ms: &[i64]) -> Timeline {
    let mut raw: Vec<Piece> = Vec::new();
    let mut placements = Vec::new();
    let mut src = 0i64;
    let mut out = 0i64;

    for (i, g) in segs.iter().enumerate() {
        let start = g.start_ms.max(src);
        let end = g.end_ms.min(part_len_ms).max(start + 1);
        if start > src {
            raw.push(Piece { src_start_ms: src, src_end_ms: start, tempo: 1.0, out_ms: start - src });
            out += start - src;
        }
        let slot = end - start;
        let f = timing::fit(slot, tts_ms.get(i).copied().unwrap_or(0));
        let target = if f.target_ms > 0 { f.target_ms } else { slot };
        placements.push(Placement { seg_index: i, out_start_ms: out, target_ms: target, audio_tempo: f.audio_tempo });
        raw.push(Piece { src_start_ms: start, src_end_ms: end, tempo: f.video_tempo, out_ms: target });
        out += target;
        src = end;
    }
    if part_len_ms > src {
        raw.push(Piece { src_start_ms: src, src_end_ms: part_len_ms, tempo: 1.0, out_ms: part_len_ms - src });
        out += part_len_ms - src;
    }

    // Ketma-ket, tezligi o'zgarmagan bo'laklarni birlashtiramiz: ffmpeg chaqiruvlari kamayadi.
    let mut pieces: Vec<Piece> = Vec::new();
    for p in raw {
        match pieces.last_mut() {
            Some(l) if l.tempo == 1.0 && p.tempo == 1.0 && l.src_end_ms == p.src_start_ms => {
                l.src_end_ms = p.src_end_ms;
                l.out_ms += p.out_ms;
            }
            _ => pieces.push(p),
        }
    }
    Timeline { pieces, placements, total_ms: out }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn s(a: i64, b: i64) -> Seg {
        Seg { start_ms: a, end_ms: b, text: "t".into(), speaker: None }
    }

    #[test]
    fn all_fit_means_same_length_and_one_piece() {
        let segs = [s(1000, 4000), s(6000, 9000)];
        let t = build(10_000, &segs, &[3000, 3500]);
        assert_eq!(t.total_ms, 10_000);
        assert_eq!(t.pieces.len(), 1); // hammasi tempo 1.0 -> bitta bo'lak
        assert_eq!(t.placements[0].out_start_ms, 1000);
        assert_eq!(t.placements[1].out_start_ms, 6000);
    }

    #[test]
    fn split_shifts_following_segments() {
        // 2-segment: slot 3s, TTS 6s -> 4.5s; keyingi hamma narsa 1.5s ga suriladi
        let segs = [s(0, 3000), s(5000, 8000)];
        let t = build(10_000, &segs, &[3000, 6000]);
        assert_eq!(t.total_ms, 11_500);
        assert_eq!(t.placements[1].out_start_ms, 5000);
        assert_eq!(t.placements[1].target_ms, 4500);
        let sum: i64 = t.pieces.iter().map(|p| p.out_ms).sum();
        assert_eq!(sum, t.total_ms);
        let slowed = t.pieces.iter().find(|p| p.tempo != 1.0).unwrap();
        assert_eq!((slowed.src_start_ms, slowed.src_end_ms), (5000, 8000));
        assert!((slowed.tempo - 3000.0 / 4500.0).abs() < 1e-9);
    }

    #[test]
    fn pieces_cover_source_without_gaps() {
        let segs = [s(500, 2500), s(2600, 3000), s(4000, 9500)];
        let t = build(10_000, &segs, &[6000, 100, 5000]);
        let mut cur = 0;
        for p in &t.pieces {
            assert_eq!(p.src_start_ms, cur);
            cur = p.src_end_ms;
        }
        assert_eq!(cur, 10_000);
        // segmentlar tartibi va ustma-ust tushmasligi
        for w in t.placements.windows(2) {
            assert!(w[1].out_start_ms >= w[0].out_start_ms + w[0].target_ms);
        }
    }

    #[test]
    fn overlapping_source_segments_are_handled() {
        let segs = [s(0, 3000), s(2000, 5000)];
        let t = build(6000, &segs, &[3000, 3000]);
        assert_eq!(t.pieces.iter().map(|p| p.out_ms).sum::<i64>(), t.total_ms);
    }
}
