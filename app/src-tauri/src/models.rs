//! SRT natijasi: so'zlar (vaqtlari bilan) va ulardan segmentlar yasash.
use crate::{align::Word, srt::Seg};

pub struct Transcript {
    pub words: Vec<Word>,
    pub language: Option<String>,
}

/// So'zlardan SRT segmentlari: pauza, gap oxiri, gapiruvchi almashishi yoki uzunlik bo'yicha.
pub fn words_to_segments(words: &[Word]) -> Vec<Seg> {
    const MAX_MS: i64 = 8000;
    const MAX_CHARS: usize = 120;
    const PAUSE_MS: i64 = 600;
    let mut segs = Vec::new();
    let mut cur: Vec<&Word> = Vec::new();
    let flush = |cur: &mut Vec<&Word>, segs: &mut Vec<Seg>| {
        if let (Some(a), Some(b)) = (cur.first(), cur.last()) {
            let text = join_words(cur.iter().map(|w| w.text.as_str()));
            segs.push(Seg { start_ms: a.start_ms, end_ms: b.end_ms.max(a.start_ms + 200), text, speaker: a.speaker.clone() });
        }
        cur.clear();
    };
    for w in words {
        if let Some(last) = cur.last() {
            let gap = w.start_ms - last.end_ms;
            let dur = w.end_ms - cur[0].start_ms;
            let chars: usize = cur.iter().map(|x| x.text.chars().count() + 1).sum();
            let ends_sentence = last.text.ends_with(['.', '!', '?', '…', '。', '！', '？']);
            let soft = last.text.ends_with([',', ';', ':', '،']);
            let long_enough = last.end_ms - cur[0].start_ms >= 1200;
            if gap >= PAUSE_MS
                || w.speaker != last.speaker
                || (ends_sentence && long_enough)
                || dur > MAX_MS
                || chars > MAX_CHARS
                || (soft && last.end_ms - cur[0].start_ms > 5000)
            {
                flush(&mut cur, &mut segs);
            }
        }
        cur.push(w);
    }
    flush(&mut cur, &mut segs);
    segs
}

/// Xitoy/yapon/tay yozuvi: harflar orasiga bo'sh joy qo'yilmaydi.
fn is_cjk(c: char) -> bool {
    matches!(c as u32, 0x3040..=0x30FF | 0x3400..=0x4DBF | 0x4E00..=0x9FFF | 0xF900..=0xFAFF | 0xFF00..=0xFFEF | 0x0E00..=0x0E7F | 0x3000..=0x303F)
}

fn join_words<'a>(it: impl Iterator<Item = &'a str>) -> String {
    let mut s = String::new();
    for w in it {
        let cjk = s.chars().last().map(is_cjk).unwrap_or(false) && w.trim_start().chars().next().map(is_cjk).unwrap_or(false);
        let w = if cjk { w.trim_start() } else { w };
        let attach = cjk || w.starts_with(['.', ',', '!', '?', ';', ':', '…', ')', '%']) || w.starts_with('\'');
        if !s.is_empty() && !attach {
            s.push(' ');
        }
        s.push_str(w);
    }
    s
}

#[cfg(test)]
mod tests {
    use super::*;

    fn w(t: &str, a: i64, b: i64, sp: Option<&str>) -> Word {
        Word { text: t.into(), start_ms: a, end_ms: b, speaker: sp.map(String::from) }
    }

    #[test]
    fn segments_split_on_speaker_and_pause() {
        let words = vec![
            w("Salom", 0, 400, Some("speaker_00")), w("dunyo.", 450, 900, Some("speaker_00")),
            w("Qalaysan", 1000, 1500, Some("speaker_01")), w("?", 1500, 1550, Some("speaker_01")),
            w("Yaxshi", 3000, 3400, Some("speaker_01")),
        ];
        let s = words_to_segments(&words);
        assert_eq!(s.len(), 3);
        assert_eq!(s[0].text, "Salom dunyo.");
        assert_eq!(s[1].text, "Qalaysan?");
        assert_eq!(s[1].speaker.as_deref(), Some("speaker_01"));
        assert_eq!(s[2].start_ms, 3000);
    }

    #[test]
    fn cjk_tokens_join_without_spaces() {
        let words = vec![w("你", 0, 200, None), w("好", 200, 400, None), w("世界", 400, 800, None), w("。", 800, 850, None)];
        assert_eq!(words_to_segments(&words)[0].text, "你好世界。");
    }
}
