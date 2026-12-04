//! 2-rejim (Qo'lda): tashqi AI uchun tarjima prompti, javobni tekshirish va TTS matni.
use crate::{langs, srt::Seg};

/// Tarjima prompti — qisqa, inglizcha (har qanday AI aniq tushunadi), javob formati dastur uchun qat'iy.
pub fn translation_prompt(target: &str, segs: &[Seg]) -> String {
    let n = segs.len();
    let name = langs::get(target).map(|l| l.english).unwrap_or(target);
    let script = if target == "uz" { " (Latin script)" } else { "" };
    let mut out = format!(
        "Translate these {n} video dubbing lines into {name}{script}.\n\
Reply with exactly {n} lines, numbered 1-{n}, in this format: N | translation\n\
Each translation must be natural speech that fits in its {{seconds}}. One line per number, no merging, no comments.\n\n"
    );
    for (i, s) in segs.iter().enumerate() {
        let sec = (s.end_ms - s.start_ms) as f64 / 1000.0;
        out.push_str(&format!("{} | {{{:.1}s}} {}\n", i + 1, sec, s.text.replace('\n', " ")));
    }
    out
}

/// AI javobini tekshiradi. Xato bo'lsa — foydalanuvchiga tushunarli xabar.
pub fn parse_translation(text: &str, n: usize) -> Result<Vec<String>, String> {
    let mut got: Vec<Option<String>> = vec![None; n];
    for raw in text.lines() {
        let line = raw.trim().trim_matches('`').trim();
        if line.is_empty() {
            continue;
        }
        let Some((num, rest)) = line.split_once('|') else { continue };
        let num = num.trim().trim_start_matches(['*', '#', '-']).trim();
        let Ok(i) = num.parse::<usize>() else { continue };
        let mut body = rest.trim();
        // [SPEAKER_xx] va {soniya} qismlarini olib tashlaymiz
        for (open, close) in [('[', ']'), ('{', '}')] {
            if body.starts_with(open) {
                if let Some(end) = body.find(close) {
                    body = body[end + 1..].trim();
                }
            }
        }
        if i == 0 || i > n {
            return Err(format!("LINE_RANGE:{i}:{n}"));
        }
        if got[i - 1].is_some() {
            return Err(format!("LINE_DUP:{i}"));
        }
        if body.is_empty() {
            return Err(format!("LINE_EMPTY:{i}"));
        }
        got[i - 1] = Some(body.to_string());
    }
    let missing: Vec<String> = got.iter().enumerate().filter(|(_, v)| v.is_none()).map(|(i, _)| (i + 1).to_string()).collect();
    if !missing.is_empty() {
        let list = if missing.len() > 8 { format!("{}, …", missing[..8].join(", ")) } else { missing.join(", ") };
        return Err(format!("LINE_MISSING:{list}:{n}"));
    }
    Ok(got.into_iter().map(|v| v.unwrap()).collect())
}

/// TTS uchun toza matn: har bir segment yangi qatordan, raqamsiz.
pub fn tts_text(segs: &[Seg]) -> String {
    segs.iter().map(|s| s.text.trim()).collect::<Vec<_>>().join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn s(a: i64, b: i64, t: &str) -> Seg {
        Seg { start_ms: a, end_ms: b, text: t.into(), speaker: None }
    }

    #[test]
    fn prompt_format() {
        let p = translation_prompt("uz", &[s(0, 11300, "A student once asked"), s(11300, 14200, "But when")]);
        assert!(p.contains("Translate these 2 video dubbing lines into Uzbek (Latin script)."));
        assert!(p.contains("exactly 2 lines, numbered 1-2"));
        assert!(p.contains("1 | {11.3s} A student once asked"));
        assert!(p.contains("2 | {2.9s} But when"));
        let r = translation_prompt("ru", &[s(0, 1000, "x")]);
        assert!(r.contains("into Russian."));
        assert!(r.len() < 400);
    }

    #[test]
    fn parse_ok_with_noise() {
        let t = "Mana tarjima:\n```\n1 | {11.3s} Bir talaba so'radi\n\n2 | [SPEAKER_00] {2.9s} Lekin gulni sevsang\n3 | Muhabbat — har kungi qaror\n```";
        assert_eq!(parse_translation(t, 3).unwrap(), vec!["Bir talaba so'radi", "Lekin gulni sevsang", "Muhabbat — har kungi qaror"]);
    }

    #[test]
    fn parse_errors() {
        assert_eq!(parse_translation("1 | a\n3 | c", 3).unwrap_err(), "LINE_MISSING:2:3");
        assert_eq!(parse_translation("1 | a\n1 | b", 2).unwrap_err(), "LINE_DUP:1");
        assert_eq!(parse_translation("1 | a\n5 | b", 2).unwrap_err(), "LINE_RANGE:5:2");
        assert_eq!(parse_translation("1 | {2s}", 1).unwrap_err(), "LINE_EMPTY:1");
    }

    #[test]
    fn tts_text_lines() {
        assert_eq!(tts_text(&[s(0, 1, " Salom "), s(1, 2, "Xayr")]), "Salom\nXayr");
    }
}
