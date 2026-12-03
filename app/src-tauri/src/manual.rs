//! 2-rejim (Qo'lda): tashqi AI uchun tarjima prompti, javobni tekshirish va TTS matni.
use crate::{langs, srt::Seg};

/// Tarjima prompti (har doim o'zbekcha; dublyaj tili o'zbekcha bo'lmasa 6-qoida olinadi).
pub fn translation_prompt(target: &str, segs: &[Seg]) -> String {
    let n = segs.len();
    let lang = langs::get(target);
    let lang_name = match target {
        "uz" => "o'zbek tiliga (lotin yozuvi)".to_string(),
        _ => format!("{} tiliga", lang.map(|l| uz_lang_name(l.code)).unwrap_or_else(|| target.to_string())),
    };
    let mut rules = vec![
        "Har bir qator shunday: RAQAM | {soniya} matn".to_string(),
        format!("Javobda AYNAN {n} ta qator bo'lsin: 1 dan {n} gacha, shu tartibda, har biri bitta qatorda."),
        "RAQAM va {soniya} qismini o'zgartirma — faqat matnni tarjima qil.".to_string(),
        "Qatorlarni birlashtirma, bo'lma, tashlab ketma, yangi qator qo'shma. Gap keyingi qatorda davom etsa ham har qatorni alohida tarjima qil.".to_string(),
        "Tarjima og'zaki, tabiiy va qisqa bo'lsin — {soniya} ichida aytib ulgurilishi kerak (dublyaj). Uzun bo'lsa qisqartir, ma'noni saqla.".to_string(),
    ];
    if target == "uz" {
        rules.push("Ismlarni eshitilishicha yoz. o' va g' uchun oddiy apostrof (') ishlat.".to_string());
    } else {
        rules.push("Ismlarni eshitilishicha yoz.".to_string());
    }
    rules.push("Javobda faqat qatorlar bo'lsin: izoh, sarlavha, ``` belgilarisiz.".to_string());
    let mut out = format!("Sen professional dublyaj tarjimonisan. Quyidagi {n} ta qatorni {lang_name} tarjima qil.\n\n");
    out.push_str("QOIDALAR (juda muhim — javobing dasturga avtomatik yuklanadi):\n");
    for (i, r) in rules.iter().enumerate() {
        out.push_str(&format!("{}. {}\n", i + 1, r));
    }
    out.push_str("\nQATORLAR:\n");
    for (i, s) in segs.iter().enumerate() {
        let sec = (s.end_ms - s.start_ms) as f64 / 1000.0;
        out.push_str(&format!("{} | {{{:.1}s}} {}\n", i + 1, sec, s.text.replace('\n', " ")));
    }
    out
}

fn uz_lang_name(code: &str) -> String {
    match code {
        "uz" => "o'zbek", "kk" => "qozoq", "ky" => "qirg'iz", "tg" => "tojik", "tk" => "turkman", "kaa" => "qoraqalpoq",
        "ru" => "rus", "en" => "ingliz", "tr" => "turk", "az" => "ozarbayjon", "fa" => "fors", "ar" => "arab", "ur" => "urdu",
        "hi" => "hind", "bn" => "bengal", "zh" => "xitoy", "ja" => "yapon", "ko" => "koreys", "id" => "indonez", "ms" => "malay",
        "vi" => "vyetnam", "th" => "tay", "de" => "nemis", "fr" => "fransuz", "es" => "ispan", "it" => "italyan", "pt" => "portugal",
        "nl" => "golland", "pl" => "polyak", "uk" => "ukrain", "ro" => "rumin", "cs" => "chex", "el" => "grek", "he" => "ivrit",
        "ka" => "gruzin", "hy" => "arman", "mn" => "mo'g'ul", "ta" => "tamil", "te" => "telugu", "mr" => "marathi",
        "sv" => "shved", "fi" => "fin", "hu" => "venger",
        other => other,
    }
    .to_string()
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
        assert!(p.contains("Quyidagi 2 ta qatorni o'zbek tiliga (lotin yozuvi) tarjima qil."));
        assert!(p.contains("1 | {11.3s} A student once asked"));
        assert!(p.contains("2 | {2.9s} But when"));
        assert!(p.contains("apostrof"));
        let r = translation_prompt("ru", &[s(0, 1000, "x")]);
        assert!(r.contains("rus tiliga tarjima qil"));
        assert!(!r.contains("apostrof"));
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
