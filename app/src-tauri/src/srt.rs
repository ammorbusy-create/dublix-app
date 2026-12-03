//! SRT o'qish va yozish.
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Default)]
pub struct Seg {
    pub start_ms: i64,
    pub end_ms: i64,
    pub text: String,
    /// Gapiruvchi (scribe-v2 diarizatsiyasi), masalan "speaker_0". SRT faylida saqlanmaydi.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub speaker: Option<String>,
}

fn parse_ts(s: &str) -> Option<i64> {
    let s = s.trim().replace('.', ",");
    let (hms, ms) = s.split_once(',')?;
    let mut it = hms.split(':');
    let h: i64 = it.next()?.trim().parse().ok()?;
    let m: i64 = it.next()?.trim().parse().ok()?;
    let sec: i64 = it.next()?.trim().parse().ok()?;
    let ms: i64 = format!("{:0<3}", ms.trim()).get(..3)?.parse().ok()?;
    Some(((h * 60 + m) * 60 + sec) * 1000 + ms)
}

pub fn fmt_ts(ms: i64) -> String {
    let ms = ms.max(0);
    format!("{:02}:{:02}:{:02},{:03}", ms / 3_600_000, ms / 60_000 % 60, ms / 1000 % 60, ms % 1000)
}

pub fn parse(src: &str) -> Vec<Seg> {
    let src = src.replace("\r\n", "\n").replace('\u{feff}', "");
    let mut out = Vec::new();
    for block in src.split("\n\n") {
        let lines: Vec<&str> = block.lines().map(str::trim_end).filter(|l| !l.is_empty()).collect();
        let Some(ti) = lines.iter().position(|l| l.contains("-->")) else { continue };
        let Some((a, b)) = lines[ti].split_once("-->") else { continue };
        let (Some(start_ms), Some(end_ms)) = (parse_ts(a), parse_ts(b)) else { continue };
        let text = lines[ti + 1..].join(" ").trim().to_string();
        if text.is_empty() || end_ms <= start_ms {
            continue;
        }
        out.push(Seg { start_ms, end_ms, text, speaker: None });
    }
    out
}

pub fn format(segs: &[Seg]) -> String {
    let mut s = String::new();
    for (i, g) in segs.iter().enumerate() {
        s.push_str(&format!("{}\n{} --> {}\n{}\n\n", i + 1, fmt_ts(g.start_ms), fmt_ts(g.end_ms), g.text));
    }
    s
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn roundtrip() {
        let src = "1\n00:00:01,500 --> 00:00:03,000\nSalom dunyo\n\n2\n00:01:00,000 --> 00:01:02,250\nIkki\nqator\n";
        let v = parse(src);
        assert_eq!(v.len(), 2);
        assert_eq!(v[0].start_ms, 1500);
        assert_eq!(v[1].start_ms, 60_000);
        assert_eq!(v[1].text, "Ikki qator");
        assert_eq!(parse(&format(&v)), v);
    }

    #[test]
    fn crlf_and_bom_and_garbage() {
        let src = "\u{feff}1\r\n00:00:00,000 --> 00:00:01,000\r\nHi\r\n\r\nxxx\r\n\r\n3\r\n00:00:02,000 --> 00:00:01,000\r\nbad\r\n";
        assert_eq!(parse(src).len(), 1);
    }
}
