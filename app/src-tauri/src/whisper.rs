//! Kompyuterda bepul SRT: Whisper large-v3 (whisper.cpp, ilova ichidagi `whisper-cli`).
//! Model (~1.1 GB, large-v3 q5_0 — OpenAI large-v3 vaznlarining siqilgan nusxasi) birinchi ishlatilganda bir marta yuklanadi.
//! So'z vaqtlari: `-ml 1 -sow` (har bir segment — bitta so'z). Asl videoda VAD (jimlik/musiqa) yoqiladi — "xayoliy" matn kamayadi.
use crate::{align::Word, media, models::Transcript, net::Log};
use anyhow::{anyhow, bail, Context, Result};
use serde_json::Value;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use tokio::io::{AsyncBufReadExt, AsyncReadExt, BufReader};

/// SRT modelining 3 varianti (bir xil large-v3, faqat aniqlik/hajm farqi). Ilova o'rnatilganlarning eng kuchlisini ishlatadi.
pub struct Variant {
    pub id: &'static str,
    pub file: &'static str,
    pub url: &'static str,
    /// to'liq yuklangan faylning eng kichik hajmi
    pub min_bytes: u64,
}
pub const VARIANTS: &[Variant] = &[
    // eng kuchlisi birinchi
    Variant { id: "whisper-f16", file: "ggml-large-v3.bin", url: "https://huggingface.co/ggerganov/whisper.cpp/resolve/main/ggml-large-v3.bin", min_bytes: 3_000_000_000 },
    Variant { id: "whisper-q8", file: "ggml-large-v3-q8_0.bin", url: "https://github.com/ammorbusy-create/dublix-releases/releases/download/models-v1/ggml-large-v3-q8_0.bin", min_bytes: 1_500_000_000 },
    Variant { id: "whisper", file: "ggml-large-v3-q5_0.bin", url: "https://huggingface.co/ggerganov/whisper.cpp/resolve/main/ggml-large-v3-q5_0.bin", min_bytes: 1_000_000_000 },
];
pub const MODEL_FILE: &str = "ggml-large-v3-q5_0.bin";
pub const VAD_FILE: &str = "silero-vad.bin";

pub fn variant(id: &str) -> Option<&'static Variant> {
    VARIANTS.iter().find(|v| v.id == id)
}

fn variant_ready(models_dir: &Path, v: &Variant) -> bool {
    let p = models_dir.join(v.file);
    #[allow(unused_mut)]
    let mut min = v.min_bytes;
    #[cfg(debug_assertions)]
    if std::env::var("DUBLIX_WHISPER_TEST_MODEL").is_ok() {
        min = 1; // sinov: kichik test modeli
    }
    std::fs::metadata(&p).map(|m| m.len() >= min).unwrap_or(false) && has_magic(&p)
}

/// Shu variant o'rnatilganmi.
pub fn installed(models_dir: &Path, id: &str) -> bool {
    variant(id).map(|v| variant_ready(models_dir, v)).unwrap_or(false)
}

/// Ishlatiladigan model: o'rnatilganlarning eng kuchlisi (hech biri bo'lmasa — yengil variant yo'li).
pub fn model_path(models_dir: &Path) -> PathBuf {
    VARIANTS.iter().find(|v| variant_ready(models_dir, v)).map(|v| models_dir.join(v.file)).unwrap_or_else(|| models_dir.join(MODEL_FILE))
}

/// Kamida bitta variant o'rnatilganmi.
pub fn model_ready(models_dir: &Path) -> bool {
    VARIANTS.iter().any(|v| variant_ready(models_dir, v))
}

pub fn remove(models_dir: &Path, id: &str) {
    if let Some(v) = variant(id) {
        let _ = std::fs::remove_file(models_dir.join(v.file));
        let _ = std::fs::remove_file(models_dir.join(format!("{}.part", v.file)));
    }
}

fn has_magic(p: &Path) -> bool {
    use std::io::Read;
    let mut b = [0u8; 4];
    std::fs::File::open(p).and_then(|mut f| f.read_exact(&mut b)).is_ok() && (u32::from_le_bytes(b) == 0x6767_6d6c || &b == b"lmgg" || &b == b"ggml")
}

/// Modelni yuklab oladi (uzilsa davom ettiradi). `progress(yuklangan, jami)`.
pub async fn download_model(models_dir: &Path, id: &str, cancel: Arc<AtomicBool>, progress: impl Fn(u64, u64)) -> Result<()> {
    let v = variant(id).ok_or_else(|| anyhow!("BAD_MODEL"))?;
    if variant_ready(models_dir, v) {
        return Ok(());
    }
    std::fs::create_dir_all(models_dir)?;
    let part = models_dir.join(format!("{}.part", v.file));
    let url = crate::net::base(if v.id == "whisper" { "whisper_model" } else { v.id }, v.url);
    let http = reqwest::Client::builder()
        .connect_timeout(std::time::Duration::from_secs(20))
        .read_timeout(std::time::Duration::from_secs(60))
        .build()?;
    let mut tries = 0;
    loop {
        let have = std::fs::metadata(&part).map(|m| m.len()).unwrap_or(0);
        let mut req = http.get(&url);
        if have > 0 {
            req = req.header("Range", format!("bytes={have}-"));
        }
        let res = async {
            let mut r = req.send().await?;
            let status = r.status();
            if !(status.is_success()) {
                bail!("model yuklash: HTTP {status}");
            }
            let resumed = status.as_u16() == 206;
            let total = r.content_length().map(|l| l + if resumed { have } else { 0 }).unwrap_or(0);
            let mut f = if resumed {
                std::fs::OpenOptions::new().append(true).open(&part)?
            } else {
                std::fs::File::create(&part)?
            };
            let mut done = if resumed { have } else { 0 };
            use std::io::Write;
            let mut last = 0u64;
            while let Some(chunk) = r.chunk().await? {
                if cancel.load(Ordering::Relaxed) {
                    bail!("CANCELED");
                }
                f.write_all(&chunk)?;
                done += chunk.len() as u64;
                if done - last > 4 << 20 {
                    progress(done, total);
                    last = done;
                }
            }
            f.flush()?;
            progress(done, total.max(done));
            Ok(())
        }
        .await;
        match res {
            Ok(()) => break,
            Err(e) if e.to_string() == "CANCELED" => return Err(e),
            Err(_) if cancel.load(Ordering::Relaxed) => bail!("CANCELED"),
            Err(e) if tries < 5 => {
                tries += 1;
                tokio::time::sleep(std::time::Duration::from_secs(3 * tries)).await;
                let _ = e;
            }
            Err(e) => return Err(e),
        }
    }
    let len = std::fs::metadata(&part)?.len();
    if len < v.min_bytes || !has_magic(&part) {
        let _ = std::fs::remove_file(&part);
        bail!("model fayli buzilgan ({len} bayt) — qayta yuklang");
    }
    std::fs::rename(&part, models_dir.join(v.file))?;
    Ok(())
}

/// Whisper tillari (bizning kod -> whisper kodi). Whisperda yo'q tillar yaqin tilga beriladi.
pub fn whisper_lang(code: &str) -> &str {
    match code {
        "ky" | "kaa" => "kk",
        c => c,
    }
}

/// So'zlar orasida bo'sh joy yo'q tillar: whisper.cpp `-sow` ularda butun gapni bitta "so'z" qiladi.
pub fn no_spaces(lang: &str) -> bool {
    matches!(lang, "zh" | "ja" | "th" | "lo" | "my" | "km" | "yue" | "bo")
}

/// Audio -> so'zlar. `vad`: jimlik/musiqani o'tkazib yuborish (asl video uchun).
/// Xitoy/yapon/tay kabi tillarda token bo'yicha bo'linadi (aks holda kesish va subtitr ishlamaydi).
#[allow(clippy::too_many_arguments)]
pub async fn transcribe(
    models_dir: &Path,
    res_dir: &Path,
    audio: &Path,
    lang: Option<&str>,
    vad: bool,
    cancel: Option<Arc<AtomicBool>>,
    progress: &(dyn Fn(f32) + Send + Sync),
    log: &Log,
) -> Result<Transcript> {
    if let Some(l) = lang.filter(|l| no_spaces(whisper_lang(l))) {
        return run(models_dir, res_dir, audio, Some(l), vad, cancel, progress, log, false).await;
    }
    let t = run(models_dir, res_dir, audio, lang, vad, cancel.clone(), progress, log, true).await?;
    match (&t.language, lang) {
        (Some(detected), None) if no_spaces(detected) => {
            if let Some(l) = log {
                l(&format!("Til: {detected} — so'zlar orasida bo'sh joy yo'q, token bo'yicha qayta SRT"));
            }
            let d = detected.clone();
            let mut t2 = run(models_dir, res_dir, audio, Some(&d), vad, cancel, progress, log, false).await?;
            t2.language = Some(d);
            Ok(t2)
        }
        _ => Ok(t),
    }
}

#[allow(clippy::too_many_arguments)]
async fn run(
    models_dir: &Path,
    res_dir: &Path,
    audio: &Path,
    lang: Option<&str>,
    vad: bool,
    cancel: Option<Arc<AtomicBool>>,
    progress: &(dyn Fn(f32) + Send + Sync),
    log: &Log,
    sow: bool,
) -> Result<Transcript> {
    if !model_ready(models_dir) {
        bail!("WHISPER_MODEL_MISSING");
    }
    let note = |m: &str| {
        if let Some(l) = log {
            l(m);
        }
    };
    let work = audio.with_extension("w16");
    std::fs::create_dir_all(&work)?;
    let wav = work.join("in.wav");
    let (a, o) = (audio.to_string_lossy().to_string(), wav.to_string_lossy().to_string());
    media::ffmpeg(&["-i", &a, "-vn", "-ac", "1", "-ar", "16000", "-c:a", "pcm_s16le", &o]).await?;
    let out_base = work.join("out");
    let threads = std::thread::available_parallelism().map(|n| n.get()).unwrap_or(4).clamp(2, 8);
    let mut args: Vec<String> = vec![
        "-m".into(), model_path(models_dir).to_string_lossy().into(),
        "-f".into(), o.clone(),
        "-l".into(), lang.map(whisper_lang).unwrap_or("auto").into(),
        "-ml".into(), "1".into(),
        // oldingi matnni keyingi oynaga "maslahat" qilib bermaslik: uzun videoda bitta gapni qayta-qayta yozish (takror halqa) shundan
        "-mc".into(), "0".into(),
        "-oj".into(), "-of".into(), out_base.to_string_lossy().into(),
        "-t".into(), threads.to_string(),
        "-pp".into(), "-sns".into(),
    ];
    if sow {
        args.push("-sow".into());
    }
    let vad_model = res_dir.join(VAD_FILE);
    if vad && vad_model.exists() && std::fs::metadata(&vad_model).map(|m| m.len() > 10_000).unwrap_or(false) {
        args.extend(["--vad".into(), "-vm".into(), vad_model.to_string_lossy().into()]);
    }
    note(&format!("Whisper large-v3 (kompyuterda): til {}, {threads} oqim", lang.unwrap_or("avto")));
    let mut cmd = tokio::process::Command::new(media::bin("whisper-cli"));
    cmd.args(&args).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped()).kill_on_drop(true);
    #[cfg(windows)]
    {
        cmd.creation_flags(0x0800_0000);
    }
    let mut child = cmd.spawn().context("whisper-cli ishga tushmadi")?;
    let stderr = child.stderr.take().unwrap();
    let mut stdout = child.stdout.take().unwrap();
    let out_task = tokio::spawn(async move {
        let mut s = String::new();
        let _ = stdout.read_to_string(&mut s).await;
        s
    });
    let mut lines = BufReader::new(stderr).lines();
    let mut tail: Vec<String> = vec![];
    let re = regex::Regex::new(r"progress\s*=\s*(\d+)%").unwrap();
    loop {
        tokio::select! {
            l = lines.next_line() => match l? {
                Some(line) => {
                    if let Some(c) = re.captures(&line) {
                        progress((c[1].parse::<f32>().unwrap_or(0.0) / 100.0).clamp(0.0, 1.0));
                    } else if !line.trim().is_empty() {
                        tail.push(line);
                        if tail.len() > 12 { tail.remove(0); }
                    }
                }
                None => break,
            },
            _ = tokio::time::sleep(std::time::Duration::from_millis(300)) => {
                if cancel.as_ref().map(|c| c.load(Ordering::Relaxed)).unwrap_or(false) {
                    let _ = child.kill().await;
                    bail!("CANCELED");
                }
            }
        }
    }
    let status = child.wait().await?;
    let _ = out_task.await;
    if !status.success() {
        bail!("whisper: {}", tail.join(" | ").chars().take(500).collect::<String>());
    }
    let json_path = out_base.with_extension("json");
    let raw = std::fs::read(&json_path).with_context(|| "whisper natijasi yo'q")?;
    // whisper.cpp ba'zan noto'g'ri UTF-8 baytlar chiqaradi
    let text = String::from_utf8_lossy(&raw);
    let v: Value = serde_json::from_str(&text).map_err(|e| anyhow!("whisper JSON: {e}"))?;
    let (words, dropped) = drop_repeats(parse(&v));
    if dropped > 0 {
        note(&format!("SRT: takrorlangan {dropped} so'z olib tashlandi (Whisper halqasi)"));
    }
    let language = v.pointer("/result/language").and_then(Value::as_str).map(String::from);
    let _ = std::fs::remove_dir_all(&work);
    note(&format!("SRT (Whisper): {} so'z, til: {}", words.len(), language.as_deref().unwrap_or("?")));
    if words.is_empty() {
        bail!("SRT: so'zlar topilmadi");
    }
    Ok(Transcript { words, language })
}

fn norm_word(t: &str) -> String {
    t.chars().filter(|c| c.is_alphanumeric()).flat_map(char::to_lowercase).collect()
}

/// Whisper halqasi: bir xil gap (3–40 so'z) ketma-ket 3 va undan ko'p marta kelsa — faqat birinchisi qoladi.
/// Odam ikki marta takrorlashi tabiiy, shuning uchun 2 marta takror tegmaydi. Qaytaradi: (so'zlar, olib tashlanganlar soni).
pub fn drop_repeats(words: Vec<Word>) -> (Vec<Word>, usize) {
    let keys: Vec<String> = words.iter().map(|w| norm_word(&w.text)).collect();
    let n = words.len();
    let mut keep = vec![true; n];
    let mut i = 0;
    while i < n {
        let mut jumped = false;
        for k in 3..=40usize {
            if i + 3 * k > n {
                break;
            }
            let same = |a: usize, b: usize| (0..k).all(|j| !keys[a + j].is_empty() && keys[a + j] == keys[b + j]);
            if same(i, i + k) && same(i, i + 2 * k) {
                let mut end = i + 3 * k;
                while end + k <= n && same(i, end) {
                    end += k;
                }
                for x in keep.iter_mut().take(end).skip(i + k) {
                    *x = false;
                }
                i = end;
                jumped = true;
                break;
            }
        }
        if !jumped {
            i += 1;
        }
    }
    let dropped = keep.iter().filter(|k| !**k).count();
    (words.into_iter().zip(keep).filter(|(_, k)| *k).map(|(w, _)| w).collect(), dropped)
}

/// whisper.cpp JSON (`-ml 1 -sow`): har bir element — bitta so'z. Tinish belgisi alohida kelsa oldingi so'zga qo'shiladi,
/// [Music] / (musiqa) kabi izohlar tashlanadi.
pub fn parse(v: &Value) -> Vec<Word> {
    let mut out: Vec<Word> = vec![];
    for it in v.get("transcription").and_then(Value::as_array).into_iter().flatten() {
        let text = it.get("text").and_then(Value::as_str).unwrap_or("");
        let (Some(a), Some(b)) = (it.pointer("/offsets/from").and_then(Value::as_i64), it.pointer("/offsets/to").and_then(Value::as_i64)) else { continue };
        let t = text.trim();
        if t.is_empty() {
            continue;
        }
        let starts_new = text.starts_with(' ') || out.is_empty();
        let has_letters = t.chars().any(|c| c.is_alphanumeric());
        if !has_letters || !starts_new {
            if let Some(last) = out.last_mut() {
                last.text.push_str(t);
                last.end_ms = last.end_ms.max(b);
                continue;
            }
            if !has_letters {
                continue;
            }
        }
        out.push(Word { text: t.to_string(), start_ms: a, end_ms: b.max(a), speaker: None });
    }
    // izohlar: [Music], (applause), *laughs*, ♪
    let mut cleaned: Vec<Word> = vec![];
    let mut in_note: Option<char> = None;
    for w in out {
        let t = w.text.as_str();
        if let Some(close) = in_note {
            if t.contains(close) {
                in_note = None;
            }
            continue;
        }
        if t.contains('♪') {
            continue;
        }
        if let Some(first) = t.chars().next() {
            let close = match first {
                '[' => Some(']'),
                '(' => Some(')'),
                '*' => Some('*'),
                _ => None,
            };
            if let Some(c) = close {
                if !t[first.len_utf8()..].contains(c) {
                    in_note = Some(c);
                }
                continue;
            }
        }
        cleaned.push(w);
    }
    cleaned
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ws(t: &str) -> Vec<Word> {
        t.split_whitespace().enumerate().map(|(i, x)| Word { text: x.into(), start_ms: i as i64 * 300, end_ms: i as i64 * 300 + 250, speaker: None }).collect()
    }
    fn txt(w: &[Word]) -> String {
        w.iter().map(|x| x.text.as_str()).collect::<Vec<_>>().join(" ")
    }

    #[test]
    fn whisper_loop_is_collapsed() {
        let (w, d) = drop_repeats(ws("Salom. Thank you for watching. Thank you for watching. thank you for watching! Thank you for watching. Keyin real gap."));
        assert_eq!(txt(&w), "Salom. Thank you for watching. Keyin real gap.");
        assert_eq!(d, 12);
        // ikki marta takror — tabiiy nutq, tegilmaydi
        let (w, d) = drop_repeats(ws("I said no no no. I really mean it. I really mean it. Okay."));
        assert_eq!(d, 0, "{}", txt(&w));
        let (_, d) = drop_repeats(ws("a b c d e f g"));
        assert_eq!(d, 0);
    }
    use serde_json::json;

    fn item(t: &str, a: i64, b: i64) -> Value {
        json!({"timestamps": {"from": "", "to": ""}, "offsets": {"from": a, "to": b}, "text": t})
    }

    #[test]
    fn parses_word_segments() {
        let v = json!({"result": {"language": "uz"}, "transcription": [
            item(" Salom", 0, 400), item(",", 400, 420), item(" dunyo", 450, 900), item(".", 900, 910),
            item(" [Music]", 1000, 3000), item(" Qalay", 3100, 3500), item("siz", 3500, 3700), item("?", 3700, 3710),
            item(" (applause", 3800, 3900), item(" continues)", 3900, 4000), item(" ♪", 4000, 4100), item(" Yaxshi", 4200, 4600)
        ]});
        let w = parse(&v);
        let t: Vec<&str> = w.iter().map(|x| x.text.as_str()).collect();
        assert_eq!(t, vec!["Salom,", "dunyo.", "Qalaysiz?", "Yaxshi"]);
        assert_eq!(w[0].end_ms, 420);
        assert_eq!(w[2].start_ms, 3100);
        assert_eq!(w[2].end_ms, 3710);
    }

    #[test]
    fn whisper_language_codes() {
        assert_eq!(whisper_lang("uz"), "uz");
        assert_eq!(whisper_lang("ky"), "kk");
        assert_eq!(whisper_lang("kaa"), "kk");
    }

    #[test]
    fn model_check_requires_size_and_magic() {
        let dir = std::env::temp_dir().join(format!("dublix_wm_{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(model_path(&dir), b"lmggxxxx").unwrap();
        assert!(!model_ready(&dir)); // kichik
        let _ = std::fs::remove_dir_all(dir);
    }

    /// Haqiqiy whisper-cli bilan (test modeli): DUBLIX_WHISPER_TEST_MODEL=<model papkasi> cargo test -- --ignored whisper_cli
    #[tokio::test]
    #[ignore]
    async fn whisper_cli_runs() {
        let dir = PathBuf::from(std::env::var("DUBLIX_WHISPER_TEST_MODEL").unwrap());
        let tmp = std::env::temp_dir().join(format!("dublix_w_{}", std::process::id()));
        std::fs::create_dir_all(&tmp).unwrap();
        let a = tmp.join("a.wav");
        media::ffmpeg(&["-f", "lavfi", "-i", "sine=frequency=300:duration=3", a.to_str().unwrap()]).await.unwrap();
        let seen = Arc::new(std::sync::Mutex::new(vec![]));
        let s2 = seen.clone();
        let r = transcribe(&dir, &dir, &a, Some("uz"), true, None, &move |x| s2.lock().unwrap().push(x), &None).await;
        // test modeli so'z chiqarmasligi mumkin — muhim: jarayon ishladi va JSON o'qildi
        match r {
            Ok(t) => assert!(!t.words.is_empty()),
            Err(e) => assert!(e.to_string().contains("so'zlar topilmadi"), "{e:#}"),
        }
        assert!(seen.lock().unwrap().iter().all(|x| (0.0..=1.0).contains(x)));
        let _ = std::fs::remove_dir_all(&tmp);
    }
}
