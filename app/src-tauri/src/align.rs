//! TTS audiosini qayta transkripsiya qilgandan keyin (so'z vaqtlari bilan) tarjima segmentlari bo'yicha kesish.
//! Tarjima matni va scribe natijasi so'zma-so'z bir xil bo'lmasligi mumkin, shuning uchun harflar soni bo'yicha mos qo'yamiz.

#[derive(Clone, Debug, PartialEq)]
pub struct Word {
    pub text: String,
    pub start_ms: i64,
    pub end_ms: i64,
    pub speaker: Option<String>,
}

fn weight(s: &str) -> usize {
    s.chars().filter(|c| c.is_alphanumeric()).count()
}

const PAD_BEFORE_MS: i64 = 40;
const PAD_AFTER_MS: i64 = 120;

/// Har bir segment uchun audio ichidagi (start, end) ms. So'z topilmasa `None`.
pub fn cut_points(words: &[Word], seg_texts: &[String], audio_ms: i64) -> Vec<Option<(i64, i64)>> {
    let words: Vec<&Word> = words.iter().filter(|w| weight(&w.text) > 0).collect();
    let seg_w: Vec<f64> = seg_texts.iter().map(|t| weight(t) as f64).collect();
    let expected: f64 = seg_w.iter().sum();
    let got: f64 = words.iter().map(|w| weight(&w.text) as f64).sum();
    let mut out: Vec<Option<(i64, i64)>> = vec![None; seg_texts.len()];
    if words.is_empty() || expected <= 0.0 {
        return out;
    }
    let scale = got / expected;

    // chegaralar: i-segmentga tegishli so'zlar uchun (lo_i, hi_i] oralig'i
    let mut bounds = Vec::with_capacity(seg_w.len());
    let mut acc = 0.0;
    for w in &seg_w {
        let lo = acc * scale;
        acc += w;
        bounds.push((lo, acc * scale));
    }
    let mut first: Vec<Option<usize>> = vec![None; seg_texts.len()];
    let mut last: Vec<Option<usize>> = vec![None; seg_texts.len()];
    let mut pos = 0.0;
    for (wi, w) in words.iter().enumerate() {
        let wt = weight(&w.text) as f64;
        let mid = pos + wt / 2.0;
        pos += wt;
        let si = bounds
            .iter()
            .position(|&(lo, hi)| mid > lo && mid <= hi)
            .unwrap_or(seg_texts.len() - 1);
        if seg_w[si] == 0.0 {
            continue;
        }
        first[si].get_or_insert(wi);
        last[si] = Some(wi);
    }
    let mut prev_end = 0i64;
    for si in 0..seg_texts.len() {
        if let (Some(a), Some(b)) = (first[si], last[si]) {
            // oldingi segment tugagan joydan oldin boshlanmasin
            let start = (words[a].start_ms - PAD_BEFORE_MS).max(0).max(prev_end).min(words[a].start_ms);
            let mut end = (words[b].end_ms + PAD_AFTER_MS).min(audio_ms.max(words[b].end_ms));
            // keyingi segmentning birinchi so'zidan (va uning pad'idan) oshib ketmasin
            if let Some(next) = (si + 1..seg_texts.len()).find_map(|k| first[k]) {
                end = end.min((words[next].start_ms - PAD_BEFORE_MS).max(words[b].end_ms));
            }
            if end > start {
                out[si] = Some((start, end));
                prev_end = end;
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn w(t: &str, a: i64, b: i64) -> Word {
        Word { text: t.into(), start_ms: a, end_ms: b, speaker: None }
    }

    #[test]
    fn exact_match() {
        let words = [w("Salom", 100, 500), w("dunyo", 550, 900), w("Qalaysiz", 1500, 2100), w("do'stim", 2150, 2600)];
        let segs = vec!["Salom dunyo".to_string(), "Qalaysiz do'stim".to_string()];
        let c = cut_points(&words, &segs, 3000);
        assert_eq!(c[0], Some((60, 1020)));
        let (s, e) = c[1].unwrap();
        assert_eq!(s, 1460);
        assert!(e > 2600 && e <= 2720);
    }

    #[test]
    fn tolerates_split_and_merged_words() {
        // scribe "ko'rishguncha" ni ikkiga bo'lib berdi, tinish belgilari alohida token
        let words = [
            w("Biz", 0, 200), w("ko'rish", 250, 600), w("guncha", 600, 900), w(",", 900, 900),
            w("xayr", 1300, 1700),
        ];
        let segs = vec!["Biz ko'rishguncha".to_string(), "xayr".to_string()];
        let c = cut_points(&words, &segs, 2000);
        assert_eq!(c[0].unwrap().0, 0);
        assert!(c[0].unwrap().1 <= 1300);
        assert!(c[1].unwrap().0 >= 1200);
    }

    #[test]
    fn empty_inputs() {
        assert_eq!(cut_points(&[], &["a".into()], 1000), vec![None]);
    }

    #[test]
    fn segments_are_ordered_and_disjoint() {
        let words: Vec<Word> = (0..30).map(|i| w("soz", i * 400, i * 400 + 300)).collect();
        let segs: Vec<String> = (0..6).map(|_| "soz soz soz soz soz".to_string()).collect();
        let c = cut_points(&words, &segs, 12_000);
        let mut prev_end = 0;
        for x in c {
            let (s, e) = x.unwrap();
            assert!(s >= prev_end - 1 && e > s);
            prev_end = e;
        }
    }
}
