//! Gapiruvchilarni ajratish (kompyuterda): sherpa-onnx `offline-speaker-diarization`
//! (pyannote segmentation 3.0 + 3D-Speaker ERes2Net embedding). Natija — "kim qachon gapirdi" oraliqlari,
//! keyin Whisper so'zlariga speaker belgisi qo'yiladi.
use crate::{align::Word, media};
use anyhow::{bail, Context, Result};
use once_cell::sync::Lazy;
use regex::Regex;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

pub const SHERPA_VERSION: &str = "v1.13.6";

#[derive(Clone, Debug, PartialEq)]
pub struct Turn {
    pub start_ms: i64,
    pub end_ms: i64,
    pub speaker: String,
}

pub fn dir(models_dir: &Path) -> PathBuf {
    models_dir.join("diarization")
}
pub fn seg_model(models_dir: &Path) -> PathBuf {
    dir(models_dir).join("segmentation.onnx")
}
pub fn emb_model(models_dir: &Path) -> PathBuf {
    dir(models_dir).join("embedding.onnx")
}

/// Platformaga mos tayyor dastur arxivi (k2-fsa/sherpa-onnx relizlaridan).
pub fn sherpa_archive() -> Option<String> {
    let name = if cfg!(target_os = "macos") {
        "osx-universal2-shared"
    } else if cfg!(all(target_os = "windows", target_arch = "x86_64")) {
        "win-x64-shared-MT-Release"
    } else if cfg!(all(target_os = "linux", target_arch = "x86_64")) {
        "linux-x64-shared"
    } else {
        return None;
    };
    Some(format!("https://github.com/k2-fsa/sherpa-onnx/releases/download/{SHERPA_VERSION}/sherpa-onnx-{SHERPA_VERSION}-{name}.tar.bz2"))
}
pub const SEG_URL: &str = "https://github.com/k2-fsa/sherpa-onnx/releases/download/speaker-segmentation-models/sherpa-onnx-pyannote-segmentation-3-0.tar.bz2";
pub const EMB_URL: &str = "https://github.com/k2-fsa/sherpa-onnx/releases/download/speaker-recongition-models/3dspeaker_speech_eres2net_base_sv_zh-cn_3dspeaker_16k.onnx";

const EXE: &str = if cfg!(windows) { "sherpa-onnx-offline-speaker-diarization.exe" } else { "sherpa-onnx-offline-speaker-diarization" };

/// Arxivdan chiqarilgan dastur (papka nomi versiyaga qarab o'zgarmasin deb qidiriladi).
pub fn binary(models_dir: &Path) -> Option<PathBuf> {
    let root = dir(models_dir).join("sherpa");
    let mut stack = vec![root];
    while let Some(d) = stack.pop() {
        for e in std::fs::read_dir(&d).ok()?.flatten() {
            let p = e.path();
            if p.is_dir() {
                stack.push(p);
            } else if p.file_name().and_then(|n| n.to_str()) == Some(EXE) {
                return Some(p);
            }
        }
    }
    None
}

pub fn ready(models_dir: &Path) -> bool {
    let ok = |p: PathBuf| std::fs::metadata(p).map(|m| m.len() > 1_000_000).unwrap_or(false);
    binary(models_dir).is_some() && ok(seg_model(models_dir)) && ok(emb_model(models_dir))
}

/// `start -- end speaker_XX` qatorlari.
pub fn parse_output(out: &str) -> Vec<Turn> {
    static RE: Lazy<Regex> = Lazy::new(|| Regex::new(r"^\s*([0-9]+(?:\.[0-9]+)?)\s*--\s*([0-9]+(?:\.[0-9]+)?)\s+(speaker_\d+)\s*$").unwrap());
    out.lines()
        .filter_map(|l| {
            let c = RE.captures(l)?;
            let a: f64 = c[1].parse().ok()?;
            let b: f64 = c[2].parse().ok()?;
            (b > a).then(|| Turn { start_ms: (a * 1000.0).round() as i64, end_ms: (b * 1000.0).round() as i64, speaker: c[3].to_string() })
        })
        .collect()
}

/// Har bir so'zga eng ko'p ustma-ust tushgan oraliqning gapiruvchisi; tushmasa — eng yaqin oraliq.
pub fn assign(words: &mut [Word], turns: &[Turn]) {
    if turns.is_empty() {
        return;
    }
    for w in words.iter_mut() {
        let mid = (w.start_ms + w.end_ms) / 2;
        let mut best: Option<(&Turn, i64)> = None;
        for t in turns {
            let ov = w.end_ms.min(t.end_ms) - w.start_ms.max(t.start_ms);
            if ov > 0 && best.map(|(_, b)| ov > b).unwrap_or(true) {
                best = Some((t, ov));
            }
        }
        let t = match best {
            Some((t, _)) => t,
            None => turns
                .iter()
                .min_by_key(|t| if mid < t.start_ms { t.start_ms - mid } else if mid > t.end_ms { mid - t.end_ms } else { 0 })
                .unwrap(),
        };
        w.speaker = Some(t.speaker.clone());
    }
    // gap ichida speaker bir so'zga almashib qolmasin: yolg'iz qisqa "orol"ni qo'shnisiga qo'shamiz
    for i in 1..words.len().saturating_sub(1) {
        let (p, n) = (words[i - 1].speaker.clone(), words[i + 1].speaker.clone());
        if p == n && words[i].speaker != p && words[i].end_ms - words[i].start_ms < 600 {
            words[i].speaker = p;
        }
    }
}

/// Audio (istalgan format) -> gapiruvchilar oraliqlari. `speakers`: 0 = avtomatik aniqlash.
pub async fn run(models_dir: &Path, audio: &Path, speakers: u32, cancel: Option<Arc<AtomicBool>>) -> Result<Vec<Turn>> {
    let Some(bin) = binary(models_dir) else { bail!("MODEL_MISSING:diarization") };
    if !ready(models_dir) {
        bail!("MODEL_MISSING:diarization");
    }
    let work = audio.with_extension("diar");
    std::fs::create_dir_all(&work)?;
    let wav = work.join("in16k.wav");
    let (a, o) = (audio.to_string_lossy().to_string(), wav.to_string_lossy().to_string());
    media::ffmpeg(&["-i", &a, "-vn", "-ac", "1", "-ar", "16000", "-c:a", "pcm_s16le", &o]).await?;
    let threads = std::thread::available_parallelism().map(|n| n.get()).unwrap_or(4).clamp(1, 8);
    let mut cmd = tokio::process::Command::new(&bin);
    cmd.arg(format!("--segmentation.pyannote-model={}", seg_model(models_dir).display()))
        .arg(format!("--embedding.model={}", emb_model(models_dir).display()))
        .arg(format!("--segmentation.num-threads={threads}"))
        .arg(format!("--embedding.num-threads={threads}"))
        .arg("--min-duration-on=0.2")
        .arg("--min-duration-off=0.5");
    if speakers > 0 {
        cmd.arg(format!("--clustering.num-clusters={speakers}"));
    } else {
        // sinovda: 0.9 o'xshash ovozlarni birlashtirib yubordi, 0.8 — ikki kishini ham ajratdi (ba'zan bittaga ortiq topadi;
        // foydalanuvchi aniq sonini tanlasa — o'sha ishlatiladi). Kichik qiymat = ko'proq gapiruvchi.
        cmd.arg("--clustering.cluster-threshold=0.8");
    }
    cmd.arg(&o).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped()).kill_on_drop(true);
    // umumiy kutubxonalar dastur yonida yoki ../lib da
    if let Some(bdir) = bin.parent() {
        let lib = bdir.parent().map(|p| p.join("lib")).unwrap_or_default();
        #[cfg(target_os = "windows")]
        {
            let old = std::env::var("PATH").unwrap_or_default();
            cmd.env("PATH", format!("{};{};{old}", bdir.display(), lib.display()));
            use std::os::windows::process::CommandExt;
            cmd.creation_flags(0x0800_0000);
        }
        #[cfg(target_os = "macos")]
        cmd.env("DYLD_LIBRARY_PATH", &lib);
        #[cfg(target_os = "linux")]
        cmd.env("LD_LIBRARY_PATH", &lib);
        let _ = lib;
    }
    let child = cmd.spawn().context("diarizatsiya dasturi ishga tushmadi")?;
    let wait = child.wait_with_output();
    tokio::pin!(wait);
    let out = loop {
        tokio::select! {
            r = &mut wait => break r?,
            _ = tokio::time::sleep(std::time::Duration::from_millis(400)) => {
                if cancel.as_ref().map(|c| c.load(Ordering::Relaxed)).unwrap_or(false) {
                    bail!("CANCELED");
                }
            }
        }
    };
    let _ = std::fs::remove_dir_all(&work);
    let text = String::from_utf8_lossy(&out.stdout).to_string() + &String::from_utf8_lossy(&out.stderr);
    if !out.status.success() {
        bail!("diarizatsiya: {}", text.lines().rev().take(4).collect::<Vec<_>>().join(" | "));
    }
    Ok(parse_output(&text))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_sherpa_lines() {
        let out = "Duration : 56.861 s\nStarted\n0.318 -- 6.865 speaker_00\n7.017 -- 10.747 speaker_01\nbad line\n52.529 -- 54.605 speaker_00\n";
        let t = parse_output(out);
        assert_eq!(t.len(), 3);
        assert_eq!(t[0], Turn { start_ms: 318, end_ms: 6865, speaker: "speaker_00".into() });
        assert_eq!(t[1].speaker, "speaker_01");
    }

    #[test]
    fn assigns_by_overlap_and_nearest() {
        let turns = vec![
            Turn { start_ms: 0, end_ms: 2000, speaker: "speaker_00".into() },
            Turn { start_ms: 2100, end_ms: 4000, speaker: "speaker_01".into() },
        ];
        let w = |t: &str, a, b| Word { text: t.into(), start_ms: a, end_ms: b, speaker: None };
        let mut words = vec![w("a", 100, 500), w("b", 1900, 2300), w("c", 2500, 3000), w("d", 4500, 4800)];
        assign(&mut words, &turns);
        let sp: Vec<_> = words.iter().map(|w| w.speaker.clone().unwrap()).collect();
        assert_eq!(sp, ["speaker_00", "speaker_01", "speaker_01", "speaker_01"]);
    }

    #[test]
    fn single_word_island_is_smoothed() {
        let turns = vec![
            Turn { start_ms: 0, end_ms: 1000, speaker: "speaker_00".into() },
            Turn { start_ms: 1000, end_ms: 1200, speaker: "speaker_01".into() },
            Turn { start_ms: 1200, end_ms: 3000, speaker: "speaker_00".into() },
        ];
        let w = |t: &str, a, b| Word { text: t.into(), start_ms: a, end_ms: b, speaker: None };
        let mut words = vec![w("a", 100, 900), w("b", 1000, 1200), w("c", 1300, 2000)];
        assign(&mut words, &turns);
        assert!(words.iter().all(|w| w.speaker.as_deref() == Some("speaker_00")));
    }
}
