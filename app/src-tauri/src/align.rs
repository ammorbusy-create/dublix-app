//! TTS audiosini scribe-v2 so'z vaqtlari bo'yicha tarjima gaplariga kesish.
//!
//! 1. Ikkala tomondagi so'zlar normallashtiriladi (kichik harf, apostroflar bir xil, tinish belgilarisiz).
//! 2. Gaplar so'zlari bitta ketma-ket ro'yxatga yoziladi va scribe so'zlari bilan TARTIB bo'yicha moslanadi
//!    (global ketma-ketlik moslash; noto'g'ri eshitilgan so'z o'xshashlik >= 0.6 bo'lsa mos deb olinadi).
//! 3. Har gap uchun birinchi/oxirgi moslashgan so'z; chetdagi topilmagan so'zlar soniga qarab kengaytiriladi;
//!    gaplar ustma-ust chiqmaydi; hech so'zi topilmagan gapga qo'shnilari orasidagi so'zlar taqsimlanadi.
//! 4. Kesish chegarasi gaplar orasidagi bo'shliqning o'rtasidan o'tadi (so'z ichiga hech qachon tushmaydi):
//!      cut_start[i] = max(start[i] - 80ms, (end[i-1] + start[i]) / 2)
//!      cut_end[i]   = min(end[i]  + 100ms, (end[i] + start[i+1]) / 2)

#[derive(Clone, Debug, PartialEq)]
pub struct Word {
    pub text: String,
    pub start_ms: i64,
    pub end_ms: i64,
    pub speaker: Option<String>,
}

pub const PAD_BEFORE_MS: i64 = 80;
pub const PAD_AFTER_MS: i64 = 100;
const SIMILAR: f64 = 0.6;

/// Kichik harf, apostroflar `'` ga, `'` dan boshqa tinish belgilari olib tashlanadi.
pub fn normalize(s: &str) -> String {
    s.chars()
        .map(|c| match c {
            'ʻ' | 'ʼ' | '’' | '‘' | '`' | '´' => '\'',
            c => c,
        })
        .flat_map(char::to_lowercase)
        .filter(|c| c.is_alphanumeric() || *c == '\'')
        .collect::<String>()
        .trim_matches('\'')
        .to_string()
}

/// O'xshashlik 0..1 (Levenshtein masofasi asosida).
pub fn similarity(a: &str, b: &str) -> f64 {
    let (a, b): (Vec<char>, Vec<char>) = (a.chars().collect(), b.chars().collect());
    if a.is_empty() && b.is_empty() {
        return 1.0;
    }
    let mut prev: Vec<usize> = (0..=b.len()).collect();
    for i in 1..=a.len() {
        let mut cur = vec![i; b.len() + 1];
        for j in 1..=b.len() {
            let cost = usize::from(a[i - 1] != b[j - 1]);
            cur[j] = (prev[j] + 1).min(cur[j - 1] + 1).min(prev[j - 1] + cost);
        }
        prev = cur;
    }
    1.0 - prev[b.len()] as f64 / a.len().max(b.len()) as f64
}

/// Ikki ro'yxatni tartib bo'yicha moslaydi: har bir `a` tokeni uchun mos `b` indeksi (yoki None).
fn align_sequences(a: &[String], b: &[String]) -> Vec<Option<usize>> {
    let (n, m) = (a.len(), b.len());
    // ball: aniq mos +3, o'xshash +2, almashtirish -1, tashlab ketish -1
    let score = |i: usize, j: usize| -> i32 {
        if a[i] == b[j] {
            3
        } else if similarity(&a[i], &b[j]) >= SIMILAR {
            2
        } else {
            -1
        }
    };
    let w = m + 1;
    let mut dp = vec![0i32; (n + 1) * w];
    let mut bt = vec![0u8; (n + 1) * w]; // 1=diag 2=up(a tashlandi) 3=left(b tashlandi)
    for i in 1..=n {
        dp[i * w] = -(i as i32);
        bt[i * w] = 2;
    }
    for j in 1..=m {
        dp[j] = -(j as i32);
        bt[j] = 3;
    }
    for i in 1..=n {
        for j in 1..=m {
            let d = dp[(i - 1) * w + j - 1] + score(i - 1, j - 1);
            let u = dp[(i - 1) * w + j] - 1;
            let l = dp[i * w + j - 1] - 1;
            let (v, k) = if d >= u && d >= l { (d, 1) } else if u >= l { (u, 2) } else { (l, 3) };
            dp[i * w + j] = v;
            bt[i * w + j] = k;
        }
    }
    let mut out = vec![None; n];
    let (mut i, mut j) = (n, m);
    while i > 0 && j > 0 {
        match bt[i * w + j] {
            1 => {
                if a[i - 1] == b[j - 1] || similarity(&a[i - 1], &b[j - 1]) >= SIMILAR {
                    out[i - 1] = Some(j - 1);
                }
                i -= 1;
                j -= 1;
            }
            2 => i -= 1,
            _ => j -= 1,
        }
    }
    out
}

/// Har bir gap uchun audio ichidagi kesish oralig'i (ms). So'zlar umuman bo'lmasa — None.
pub fn cut_points(words: &[Word], seg_texts: &[String], audio_ms: i64) -> Vec<Option<(i64, i64)>> {
    let n = seg_texts.len();
    let words: Vec<&Word> = words.iter().filter(|w| !normalize(&w.text).is_empty()).collect();
    if words.is_empty() || n == 0 {
        return vec![None; n];
    }
    // gap tokenlari (qaysi gapga tegishli ekani bilan)
    let mut toks: Vec<String> = vec![];
    let mut owner: Vec<usize> = vec![];
    for (si, t) in seg_texts.iter().enumerate() {
        for w in t.split_whitespace() {
            let nw = normalize(w);
            if !nw.is_empty() {
                toks.push(nw);
                owner.push(si);
            }
        }
    }
    let scribe: Vec<String> = words.iter().map(|w| normalize(&w.text)).collect();
    let map = align_sequences(&toks, &scribe);

    // har gap: birinchi/oxirgi moslashgan so'z + chetdagi topilmaganlar soniga kengaytirish
    let mut range: Vec<Option<(usize, usize)>> = vec![None; n];
    for si in 0..n {
        let idx: Vec<usize> = (0..toks.len()).filter(|&k| owner[k] == si).collect();
        let matched: Vec<(usize, usize)> = idx.iter().enumerate().filter_map(|(p, &k)| map[k].map(|j| (p, j))).collect();
        if let (Some(&(pf, jf)), Some(&(pl, jl))) = (matched.first(), matched.last()) {
            let before = pf; // gap boshidagi topilmagan so'zlar
            let after = idx.len() - 1 - pl;
            range[si] = Some((jf.saturating_sub(before), (jl + after).min(words.len() - 1)));
        }
    }
    // ustma-ust chiqmasin (tartib saqlansin)
    let mut last_end: Option<usize> = None;
    for si in 0..n {
        if let Some((a, b)) = range[si] {
            let a = match last_end {
                Some(le) if a <= le => le + 1,
                _ => a,
            };
            if a > b || a >= words.len() {
                range[si] = None;
            } else {
                range[si] = Some((a, b));
                last_end = Some(b);
            }
        }
    }
    // topilmagan gaplar: qo'shnilari orasidagi so'zlar teng (so'zlar soniga qarab) taqsimlanadi
    let mut si = 0;
    while si < n {
        if range[si].is_some() {
            si += 1;
            continue;
        }
        let run_start = si;
        while si < n && range[si].is_none() {
            si += 1;
        }
        let from = (0..run_start).rev().find_map(|k| range[k].map(|r| r.1 + 1)).unwrap_or(0);
        let to = (si..n).find_map(|k| range[k].map(|r| r.0)).unwrap_or(words.len()); // tegmaslik chegarasi
        if to <= from {
            continue;
        }
        let weights: Vec<usize> = (run_start..si).map(|k| seg_texts[k].split_whitespace().count().max(1)).collect();
        let total: usize = weights.iter().sum();
        let avail = to - from;
        let mut acc = 0;
        for (k, w) in (run_start..si).zip(&weights) {
            let a = from + avail * acc / total;
            acc += w;
            let b = from + avail * acc / total;
            if b > a {
                range[k] = Some((a, b - 1));
            }
        }
    }

    // vaqtlar va bo'shliq o'rtasidan kesish
    let st: Vec<Option<(i64, i64)>> = range
        .iter()
        .map(|r| r.map(|(a, b)| (words[a].start_ms, words[b].end_ms.max(words[a].start_ms))))
        .collect();
    let mut out = vec![None; n];
    for i in 0..n {
        let Some((s, e)) = st[i] else { continue };
        let prev_end = (0..i).rev().find_map(|k| st[k].map(|x| x.1));
        let next_start = (i + 1..n).find_map(|k| st[k].map(|x| x.0));
        let mut cs = (s - PAD_BEFORE_MS).max(0);
        if let Some(pe) = prev_end {
            cs = cs.max((pe + s) / 2);
        }
        let mut ce = (e + PAD_AFTER_MS).min(audio_ms.max(e));
        if let Some(ns) = next_start {
            ce = ce.min((e + ns) / 2);
        }
        if ce > cs {
            out[i] = Some((cs, ce));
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
    fn normalization_and_similarity() {
        assert_eq!(normalize("O‘zbekiston,"), "o'zbekiston");
        assert_eq!(normalize("G`ULOM!"), "g'ulom");
        assert_eq!(normalize("«Salom»"), "salom");
        assert!(similarity("sug'orasan", "sugorasan") >= 0.6);
        assert!(similarity("salom", "xayr") < 0.6);
    }

    #[test]
    fn exact_match_cuts_in_gap_middle() {
        let words = [w("Salom", 100, 500), w("dunyo", 550, 900), w("Qalaysiz", 1500, 2100), w("do'stim", 2150, 2600)];
        let segs = vec!["Salom dunyo.".to_string(), "Qalaysiz, do‘stim?".to_string()];
        let c = cut_points(&words, &segs, 3000);
        assert_eq!(c[0], Some((20, 1000)));      // 100-80 ; min(900+100, (900+1500)/2=1200)
        assert_eq!(c[1], Some((1420, 2700)));    // max(1500-80, 1200) ; min(2600+100, 3000)
    }

    #[test]
    fn close_sentences_split_at_midpoint() {
        // gaplar orasida atigi 60 ms: chegara aynan o'rtada, hech qaysi so'z ichiga tushmaydi
        let words = [w("bir", 0, 400), w("ikki", 460, 900)];
        let c = cut_points(&words, &["bir".into(), "ikki".into()], 1000);
        assert_eq!(c[0].unwrap().1, 430);
        assert_eq!(c[1].unwrap().0, 430);
    }

    #[test]
    fn misheard_and_missing_words_do_not_shift_boundaries() {
        // scribe: "sug'orasan" -> "sugorasan" (o'xshash), "har" tashlab ketilgan, ortiqcha "eee" qo'shilgan
        let words = [
            w("Gulni", 0, 300), w("sevsang", 320, 700), w("uni", 720, 900), w("sugorasan", 920, 1500),
            w("eee", 1600, 1700),
            w("Sevgi", 2000, 2400), w("kungi", 2450, 2800), w("qaror", 2850, 3300),
        ];
        let segs = vec!["Gulni sevsang, uni sug'orasan.".to_string(), "Sevgi — har kungi qaror.".to_string()];
        let c = cut_points(&words, &segs, 3500);
        let (a0, b0) = c[0].unwrap();
        let (a1, b1) = c[1].unwrap();
        assert_eq!(a0, 0);
        assert!(b0 >= 1500 && b0 <= 1920, "1-gap oxiri: {b0}");   // "sugorasan" to'liq, "Sevgi" ga tegmaydi
        assert!(a1 >= 1700 && a1 <= 1920, "2-gap boshi: {a1}");
        assert_eq!(b1, 3400);
    }

    #[test]
    fn sentence_without_any_match_gets_words_between_neighbours() {
        let words = [w("a1", 0, 200), w("x", 300, 500), w("y", 600, 800), w("b1", 1000, 1200)];
        let segs = vec!["a1".to_string(), "butunlay boshqa".to_string(), "b1".to_string()];
        let c = cut_points(&words, &segs, 1300);
        let mid = c[1].unwrap();
        assert!(mid.0 >= 200 && mid.1 <= 1000, "{mid:?}");
        assert!(c[0].unwrap().1 <= mid.0 && mid.1 <= c[2].unwrap().0);
    }

    #[test]
    fn ordered_and_disjoint_on_long_input() {
        let words: Vec<Word> = (0..300).map(|i| w(&format!("soz{}", i % 7), i * 400, i * 400 + 300)).collect();
        let segs: Vec<String> = (0..60).map(|k| (0..5).map(|j| format!("soz{}", (k * 5 + j) % 7)).collect::<Vec<_>>().join(" ")).collect();
        let c = cut_points(&words, &segs, 120_000);
        let mut prev = 0;
        for x in c {
            let (s, e) = x.unwrap();
            assert!(s >= prev && e > s);
            prev = e;
        }
    }

    #[test]
    fn empty_inputs() {
        assert_eq!(cut_points(&[], &["a".into()], 1000), vec![None]);
    }
}
