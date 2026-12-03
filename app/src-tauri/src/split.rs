//! Uzun videoni ~5 daqiqalik bo'laklarga bo'lish. Kesish joyi doim SRT segmenti tugagan joy.
use crate::srt::Seg;

#[derive(Clone, Debug, PartialEq)]
pub struct PartPlan {
    pub start_ms: i64,
    pub end_ms: i64,
    /// Segmentlar bo'lak boshiga nisbatan (0 dan boshlanadi).
    pub segs: Vec<Seg>,
}

pub const TARGET_MS: i64 = 300_000;
pub const TOLERANCE_MS: i64 = 60_000;

pub fn split(segs: &[Seg], total_ms: i64) -> Vec<PartPlan> {
    let total_ms = total_ms.max(segs.last().map(|s| s.end_ms).unwrap_or(0));
    let single = |segs: &[Seg]| vec![PartPlan { start_ms: 0, end_ms: total_ms, segs: segs.to_vec() }];
    if total_ms <= TARGET_MS + TOLERANCE_MS || segs.len() < 2 {
        return single(segs);
    }
    let n = ((total_ms as f64 / TARGET_MS as f64).round() as usize).max(2).min(segs.len());
    let mut cuts: Vec<usize> = Vec::new(); // kesish: shu indeksdagi segment oxirida
    let mut prev: isize = -1;
    for k in 1..n {
        let ideal = total_ms as f64 * k as f64 / n as f64;
        let lo = (prev + 1) as usize;
        let hi = segs.len() - 1 - (n - 1 - k); // keyingi bo'laklar uchun segment qolsin
        if lo >= hi {
            break;
        }
        let best = (lo..hi)
            .min_by(|&a, &b| {
                let da = (segs[a].end_ms as f64 - ideal).abs();
                let db = (segs[b].end_ms as f64 - ideal).abs();
                da.partial_cmp(&db).unwrap()
            })
            .unwrap();
        cuts.push(best);
        prev = best as isize;
    }
    let mut parts = Vec::new();
    let mut start_ms = 0;
    let mut first = 0usize;
    for &c in &cuts {
        let end_ms = segs[c].end_ms;
        parts.push(make(segs, first, c + 1, start_ms, end_ms));
        start_ms = end_ms;
        first = c + 1;
    }
    parts.push(make(segs, first, segs.len(), start_ms, total_ms));
    parts
}

fn make(segs: &[Seg], a: usize, b: usize, start_ms: i64, end_ms: i64) -> PartPlan {
    let segs = segs[a..b]
        .iter()
        .map(|s| Seg { start_ms: s.start_ms - start_ms, end_ms: s.end_ms - start_ms, text: s.text.clone(), speaker: s.speaker.clone() })
        .collect();
    PartPlan { start_ms, end_ms, segs }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mk(total_s: i64, seg_s: i64) -> (Vec<Seg>, i64) {
        let mut v = vec![];
        let mut t = 1000;
        while t + seg_s * 1000 <= total_s * 1000 {
            v.push(Seg { start_ms: t, end_ms: t + seg_s * 1000, text: "x".into(), speaker: None });
            t += seg_s * 1000 + 500;
        }
        (v, total_s * 1000)
    }

    #[test]
    fn short_stays_single() {
        let (s, t) = mk(200, 4);
        let p = split(&s, t);
        assert_eq!(p.len(), 1);
        assert_eq!(p[0].segs.len(), s.len());
    }

    #[test]
    fn thirty_minutes_is_six_parts_cut_at_segment_ends() {
        let (s, t) = mk(1800, 7);
        let p = split(&s, t);
        assert_eq!(p.len(), 6);
        assert_eq!(p[0].start_ms, 0);
        assert_eq!(p.last().unwrap().end_ms, t);
        for w in p.windows(2) {
            assert_eq!(w[0].end_ms, w[1].start_ms); // oraliq yo'q
        }
        for part in &p[..p.len() - 1] {
            // kesish joyi biror segment oxiri
            assert!(s.iter().any(|g| g.end_ms == part.end_ms));
            let len = part.end_ms - part.start_ms;
            assert!((240_000..=360_000).contains(&len), "len={len}");
        }
        let total: usize = p.iter().map(|x| x.segs.len()).sum();
        assert_eq!(total, s.len());
        // segmentlar bo'lak ichida
        for part in &p {
            for g in &part.segs {
                assert!(g.start_ms >= 0 && g.end_ms <= part.end_ms - part.start_ms);
            }
        }
    }
}
