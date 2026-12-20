//! "Modellar" bo'limi: kompyuterga o'rnatiladigan modellar ro'yxati, holati, yuklab olish/o'chirish va tezlik o'lchash.
//! Hamma model foydalanuvchining o'z kompyuterida ishlaydi (API kaliti kerak emas).
use crate::{diarize, dl, whisper, worker};
use anyhow::{anyhow, bail, Context, Result};
use serde::Serialize;
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use tokio::io::{AsyncBufReadExt, BufReader};

pub const UV_VERSION: &str = "0.11.32";
pub const TORCH: &str = "2.6.0";
pub const CHATTERBOX: &str = "0.1.7";

#[derive(Clone, Debug, Serialize)]
pub struct ModelInfo {
    pub id: &'static str,
    /// "stt" | "diar" | "engine" | "tts" | "vc"
    pub kind: &'static str,
    /// yuklab olinadigan hajm (MB, taxminan)
    pub size_mb: u32,
    /// Dvigatel (PyTorch) kerakmi
    pub needs_engine: bool,
    /// ishlash uchun internet kerakmi (Edge TTS)
    pub online: bool,
    /// yuklab olish kerak emas (ilova ichida yoki internet orqali)
    pub builtin: bool,
    /// taxminiy tezlik: ishlash vaqti / audio uzunligi (RTF). CPU va GPU uchun.
    pub rtf_cpu: f32,
    pub rtf_gpu: f32,
    /// ishlayotganda kerak bo'ladigan operativ xotira (GB, taxminan)
    pub ram_gb: f32,
    pub recommended: bool,
}

pub const MODELS: &[ModelInfo] = &[
    // SRT: 3 variant (yengil / o'rta / maksimal). Kamida bittasi kerak; o'rnatilganlarning eng kuchlisi ishlatiladi.
    ModelInfo { id: "whisper", kind: "stt", size_mb: 1080, needs_engine: false, online: false, builtin: false, rtf_cpu: 0.5, rtf_gpu: 0.15, ram_gb: 2.0, recommended: true },
    ModelInfo { id: "whisper-q8", kind: "stt", size_mb: 1660, needs_engine: false, online: false, builtin: false, rtf_cpu: 0.65, rtf_gpu: 0.17, ram_gb: 3.0, recommended: false },
    ModelInfo { id: "whisper-f16", kind: "stt", size_mb: 3100, needs_engine: false, online: false, builtin: false, rtf_cpu: 1.0, rtf_gpu: 0.2, ram_gb: 5.0, recommended: false },
    ModelInfo { id: "diarization", kind: "diar", size_mb: 90, needs_engine: false, online: false, builtin: false, rtf_cpu: 0.1, rtf_gpu: 0.1, ram_gb: 1.0, recommended: true },
    ModelInfo { id: "edge", kind: "tts", size_mb: 0, needs_engine: false, online: true, builtin: true, rtf_cpu: 0.1, rtf_gpu: 0.1, ram_gb: 0.0, recommended: true },
    ModelInfo { id: "engine", kind: "engine", size_mb: 1700, needs_engine: false, online: false, builtin: false, rtf_cpu: 0.0, rtf_gpu: 0.0, ram_gb: 0.0, recommended: false },
    ModelInfo { id: "chatterbox-multi", kind: "tts", size_mb: 3200, needs_engine: true, online: false, builtin: false, rtf_cpu: 6.0, rtf_gpu: 0.4, ram_gb: 4.0, recommended: false },
    // Gapiring v2 (ONNX, MIT + CC BY 4.0): o'zbekcha, internetsiz, CPU'da real vaqtdan tez
    ModelInfo { id: "gapiring", kind: "tts", size_mb: 350, needs_engine: true, online: false, builtin: false, rtf_cpu: 0.35, rtf_gpu: 0.35, ram_gb: 1.0, recommended: true },
    // Kokoro-82M (ONNX, Apache 2.0): ingliz, ispan, fransuz, hind, italyan, portugal
    ModelInfo { id: "kokoro", kind: "tts", size_mb: 125, needs_engine: true, online: false, builtin: false, rtf_cpu: 0.7, rtf_gpu: 0.3, ram_gb: 1.0, recommended: false },
    // Seed-VC v1 (whisper-small, 22 kHz): istalgan til, uzunlikni aynan saqlaydi
    ModelInfo { id: "seed-vc", kind: "vc", size_mb: 1850, needs_engine: true, online: false, builtin: false, rtf_cpu: 2.0, rtf_gpu: 0.15, ram_gb: 2.5, recommended: false },
];

pub fn info(id: &str) -> Option<&'static ModelInfo> {
    MODELS.iter().find(|m| m.id == id)
}

/// Seed-VC kodi (GPL-3.0) — scripts/models/seedvc_pack.sh yasaydi, public repodagi models-v1 relizda turadi
pub const SEEDVC_CODE_URL: &str = "https://github.com/ammorbusy-create/dublix-releases/releases/download/models-v1/seedvc-code-51383ef.zip";
pub const KOKORO_URL: &str = "https://github.com/thewh1teagle/kokoro-onnx/releases/download/model-files-v1.0";
pub const KOKORO_FILES: &[(&str, u64)] = &[("kokoro-v1.0.int8.onnx", 80_000_000), ("voices-v1.0.bin", 25_000_000)];

/// Model fayllari papkasi (Kokoro, Seed-VC kodi)
pub fn model_dir(models_dir: &Path, id: &str) -> PathBuf {
    models_dir.join(id)
}
pub fn seedvc_code(models_dir: &Path) -> PathBuf {
    model_dir(models_dir, "seed-vc").join("code")
}
fn files_ok(dir: &Path, files: &[(&str, u64)]) -> bool {
    files.iter().all(|(f, min)| std::fs::metadata(dir.join(f)).map(|m| m.len() >= *min).unwrap_or(false))
}

/// Olib tashlangan modellar fayllarini bo'shatadi: o'zbekcha klon (v0.4.0–0.4.3, ~2 GB), Silero va Chatterbox VC (v0.4.4 gacha).
pub fn cleanup_removed(models_dir: &Path) {
    for id in ["chatterbox-uz", "silero"] {
        let d = models_dir.join(id);
        if d.exists() {
            let _ = std::fs::remove_dir_all(&d);
        }
        let _ = std::fs::remove_file(marker(models_dir, id));
    }
    let vc = marker(models_dir, "chatterbox-vc");
    if vc.exists() {
        let _ = std::fs::remove_file(&vc);
        // Chatterbox VC va Multilingual bitta omborda — Multilingual o'rnatilmagan bo'lsa fayllar ham o'chadi
        if !marker(models_dir, "chatterbox-multi").exists() {
            let _ = std::fs::remove_dir_all(hf_repo(models_dir, "ResembleAI/chatterbox"));
        }
    }
}

fn hf_repo(models_dir: &Path, repo: &str) -> PathBuf {
    engine_dir(models_dir).join("hf").join("hub").join(format!("models--{}", repo.replace('/', "--")))
}
/// Seed-VC yuklab oladigan Hugging Face omborlari (o'chirishda tozalanadi)
const SEEDVC_REPOS: &[&str] = &["Plachta/Seed-VC", "funasr/campplus", "nvidia/bigvgan_v2_22khz_80band_256x", "openai/whisper-small"];

pub fn engine_dir(models_dir: &Path) -> PathBuf {
    models_dir.join("engine")
}
fn marker(models_dir: &Path, id: &str) -> PathBuf {
    engine_dir(models_dir).join("ok").join(id)
}

pub fn installed(models_dir: &Path, id: &str) -> bool {
    match id {
        "whisper" | "whisper-q8" | "whisper-f16" => whisper::installed(models_dir, id),
        "diarization" => diarize::ready(models_dir),
        "edge" => true,
        "engine" => marker(models_dir, "engine").exists() && worker::python(&engine_dir(models_dir)).exists(),
        "chatterbox-multi" | "gapiring" => installed(models_dir, "engine") && marker(models_dir, id).exists(),
        "seed-vc" => installed(models_dir, "engine") && marker(models_dir, id).exists() && seedvc_code(models_dir).join("modules").join("commons.py").exists(),
        "kokoro" => installed(models_dir, "engine") && marker(models_dir, id).exists() && files_ok(&model_dir(models_dir, id), KOKORO_FILES),
        _ => false,
    }
}

/// Dvigatel qaysi qurilmada ishlaydi ("cuda" | "mps" | "cpu"), o'rnatishda yozib qo'yiladi.
pub fn engine_device(models_dir: &Path) -> Option<String> {
    let v: Value = serde_json::from_slice(&std::fs::read(marker(models_dir, "engine")).ok()?).ok()?;
    v.get("device").and_then(Value::as_str).map(String::from)
}

fn bench_file(models_dir: &Path) -> PathBuf {
    models_dir.join("benchmark.json")
}
pub fn bench_results(models_dir: &Path) -> Value {
    std::fs::read(bench_file(models_dir)).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_else(|| json!({}))
}

pub fn status(models_dir: &Path) -> Value {
    let bench = bench_results(models_dir);
    json!({
        "models": MODELS.iter().map(|m| {
            let mut v = serde_json::to_value(m).unwrap();
            if m.id == "engine" && gpu_hint() == "nvidia" {
                v["size_mb"] = json!(4500); // CUDA'li PyTorch kattaroq
            }
            v["installed"] = json!(installed(models_dir, m.id));
            v["bench"] = bench.get(m.id).cloned().unwrap_or(Value::Null);
            v
        }).collect::<Vec<_>>(),
        "device": engine_device(models_dir),
        "gpu": gpu_hint(),
        "bench": bench,
    })
}

/// Kompyuterda NVIDIA GPU bormi (nvidia-smi) yoki Apple Silicon.
pub fn gpu_hint() -> &'static str {
    if cfg!(all(target_os = "macos", target_arch = "aarch64")) {
        return "apple";
    }
    static NV: once_cell::sync::Lazy<bool> = once_cell::sync::Lazy::new(|| {
        let mut c = std::process::Command::new("nvidia-smi");
        c.arg("-L").stdout(Stdio::null()).stderr(Stdio::null());
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            c.creation_flags(0x0800_0000);
        }
        c.status().map(|s| s.success()).unwrap_or(false)
    });
    if *NV { "nvidia" } else { "none" }
}

/// Yuklash jarayoni haqida xabar: (qadam matni, yuklangan bayt, jami bayt)
pub type Progress = Arc<dyn Fn(&str, u64, u64) + Send + Sync>;

pub async fn install(models_dir: &Path, res_dir: &Path, id: &str, cancel: Arc<AtomicBool>, p: Progress) -> Result<()> {
    std::fs::create_dir_all(models_dir)?;
    match id {
        "whisper" | "whisper-q8" | "whisper-f16" => {
            let pp = p.clone();
            whisper::download_model(models_dir, id, cancel, move |d, t| pp("download", d, t)).await
        }
        "diarization" => install_diarization(models_dir, cancel, p).await,
        "engine" => install_engine(models_dir, cancel, p).await,
        "chatterbox-multi" => {
            if !installed(models_dir, "engine") {
                install_engine(models_dir, cancel.clone(), p.clone()).await?;
            }
            let w = worker::Worker::new(engine_dir(models_dir), res_dir.join("worker").join("dublix_worker.py"));
            // yuklanayotgan hajm (baytlarda) — interfeysda "N / M MB" ko'rinadi
            let total = info(id).map(|m| m.size_mb as u64 * 1_048_576).unwrap_or(1);
            p("fetch", 0, total);
            let pp = p.clone();
            let r = w
                .call(json!({"cmd": "fetch", "model": id, "expected_bytes": total}), Some(cancel), move |x, _| pp("fetch", (x as f64 * total as f64) as u64, total))
                .await;
            w.stop().await;
            r?;
            std::fs::create_dir_all(marker(models_dir, id).parent().unwrap())?;
            std::fs::write(marker(models_dir, id), b"ok")?;
            Ok(())
        }
        "seed-vc" => install_seedvc(models_dir, res_dir, cancel, p).await,
        "kokoro" => {
            if !installed(models_dir, "engine") {
                install_engine(models_dir, cancel.clone(), p.clone()).await?;
            }
            let dir = model_dir(models_dir, id);
            std::fs::create_dir_all(&dir)?;
            for (f, min) in KOKORO_FILES {
                let pp = p.clone();
                dl::download(&format!("{KOKORO_URL}/{f}"), &dir.join(f), *min, cancel.clone(), move |a, b| pp("download", a, b)).await?;
            }
            // kokoro-onnx paketi numpy>=2 talab qiladi (Chatterbox numpy<2) — shuning uchun faqat uning bog'liqliklari
            p("packages", 0, 0);
            let d = engine_dir(models_dir);
            let py = worker::python(&d).to_string_lossy().to_string();
            run_uv(&d, &["pip", "install", "--python", &py, "numpy<2", "onnxruntime>=1.20.1", "phonemizer-fork>=3.3.2", "espeakng-loader>=0.2.4"], &cancel, &p, "packages").await?;
            let _ = std::fs::remove_dir_all(d.join("cache"));
            std::fs::create_dir_all(marker(models_dir, id).parent().unwrap())?;
            std::fs::write(marker(models_dir, id), b"ok")?;
            Ok(())
        }
        "gapiring" => {
            if !installed(models_dir, "engine") {
                install_engine(models_dir, cancel.clone(), p.clone()).await?;
            }
            // Chatterbox numpy<2 talab qiladi — saqlab qolinadi
            p("packages", 0, 0);
            let d = engine_dir(models_dir);
            let py = worker::python(&d).to_string_lossy().to_string();
            run_uv(&d, &["pip", "install", "--python", &py, "numpy<2", "gapiring", "onnxruntime>=1.23"], &cancel, &p, "packages").await?;
            let _ = std::fs::remove_dir_all(d.join("cache"));
            let w = worker::Worker::new(d, res_dir.join("worker").join("dublix_worker.py"));
            let total = info(id).map(|m| m.size_mb as u64 * 1_048_576).unwrap_or(1);
            p("fetch", 0, total);
            let pp = p.clone();
            let r = w
                .call(json!({"cmd": "fetch", "model": id, "expected_bytes": total}), Some(cancel), move |x, _| pp("fetch", (x as f64 * total as f64) as u64, total))
                .await;
            w.stop().await;
            r?;
            std::fs::create_dir_all(marker(models_dir, id).parent().unwrap())?;
            std::fs::write(marker(models_dir, id), b"ok")?;
            Ok(())
        }
        "edge" => Ok(()),
        _ => bail!("BAD_MODEL"),
    }
}

pub fn remove(models_dir: &Path, id: &str) -> Result<()> {
    match id {
        "whisper" | "whisper-q8" | "whisper-f16" => whisper::remove(models_dir, id),
        "diarization" => {
            let _ = std::fs::remove_dir_all(diarize::dir(models_dir));
        }
        "engine" => {
            // Dvigatelsiz Chatterbox ishlamaydi — hammasi birga o'chadi
            std::fs::remove_dir_all(engine_dir(models_dir)).or_else(|e| if e.kind() == std::io::ErrorKind::NotFound { Ok(()) } else { Err(e) })?;
        }
        "chatterbox-multi" => {
            let _ = std::fs::remove_file(marker(models_dir, id));
            let _ = std::fs::remove_dir_all(hf_repo(models_dir, "ResembleAI/chatterbox"));
        }
        "seed-vc" => {
            let _ = std::fs::remove_file(marker(models_dir, id));
            let _ = std::fs::remove_dir_all(model_dir(models_dir, id));
            for r in SEEDVC_REPOS {
                let _ = std::fs::remove_dir_all(hf_repo(models_dir, r));
            }
        }
        "kokoro" => {
            let _ = std::fs::remove_file(marker(models_dir, id));
            let _ = std::fs::remove_dir_all(model_dir(models_dir, id));
        }
        "gapiring" => {
            let _ = std::fs::remove_file(marker(models_dir, id));
            let _ = std::fs::remove_dir_all(hf_repo(models_dir, "islomov/gapi-uz-gapiring-v2"));
        }
        _ => bail!("BAD_MODEL"),
    }
    let mut b = bench_results(models_dir);
    if let Some(o) = b.as_object_mut() {
        o.remove(id);
        let _ = std::fs::write(bench_file(models_dir), serde_json::to_vec(&b)?);
    }
    Ok(())
}

// ------------------------------------------------------------------ Seed-VC
async fn install_seedvc(models_dir: &Path, res_dir: &Path, cancel: Arc<AtomicBool>, p: Progress) -> Result<()> {
    if !installed(models_dir, "engine") {
        install_engine(models_dir, cancel.clone(), p.clone()).await?;
    }
    let dir = model_dir(models_dir, "seed-vc");
    std::fs::create_dir_all(&dir)?;
    // 1) kod (kichik zip)
    let zip = dir.join("code.zip");
    let pp = p.clone();
    dl::download(SEEDVC_CODE_URL, &zip, 100_000, cancel.clone(), move |a, b| pp("download", a, b)).await?;
    p("extract", 0, 0);
    let (z2, out) = (zip.clone(), seedvc_code(models_dir));
    tokio::task::spawn_blocking(move || extract_zip(&z2, &out)).await??;
    let _ = std::fs::remove_file(&zip);
    // 2) qo'shimcha kutubxonalar (Chatterbox numpy<2 talab qiladi — saqlab qolinadi)
    p("packages", 0, 0);
    let d = engine_dir(models_dir);
    let py = worker::python(&d).to_string_lossy().to_string();
    run_uv(&d, &["pip", "install", "--python", &py, "numpy<2", "munch>=4.0.0", "einops>=0.8.0", "matplotlib>=3.8,<3.11"], &cancel, &p, "packages").await?;
    let _ = std::fs::remove_dir_all(d.join("cache"));
    // 3) og'irliklar (Hugging Face) — worker yuklab, ochib tekshiradi
    let w = worker::Worker::new(d.clone(), res_dir.join("worker").join("dublix_worker.py"));
    let total = info("seed-vc").map(|m| m.size_mb as u64 * 1_048_576).unwrap_or(1);
    p("fetch", 0, total);
    let pp = p.clone();
    let r = w
        .call(json!({"cmd": "fetch", "model": "seed-vc", "code_dir": seedvc_code(models_dir), "expected_bytes": total}), Some(cancel), move |x, _| {
            pp("fetch", (x as f64 * total as f64) as u64, total)
        })
        .await;
    w.stop().await;
    r?;
    std::fs::create_dir_all(marker(models_dir, "seed-vc").parent().unwrap())?;
    std::fs::write(marker(models_dir, "seed-vc"), b"ok")?;
    Ok(())
}

/// .zip ni `out` papkaga ochadi (eskisi o'chiriladi). Arxivdan tashqariga chiquvchi yo'llar o'tkazib yuboriladi.
pub fn extract_zip(arch: &Path, out: &Path) -> Result<()> {
    let _ = std::fs::remove_dir_all(out);
    std::fs::create_dir_all(out)?;
    let mut z = zip::ZipArchive::new(std::fs::File::open(arch)?)?;
    for i in 0..z.len() {
        let mut e = z.by_index(i)?;
        let Some(rel) = e.enclosed_name() else { continue };
        let dest = out.join(rel);
        if e.is_dir() {
            std::fs::create_dir_all(&dest)?;
        } else {
            if let Some(par) = dest.parent() {
                std::fs::create_dir_all(par)?;
            }
            std::io::copy(&mut e, &mut std::fs::File::create(&dest)?)?;
        }
    }
    Ok(())
}

// ------------------------------------------------------------------ diarizatsiya
async fn install_diarization(models_dir: &Path, cancel: Arc<AtomicBool>, p: Progress) -> Result<()> {
    let d = diarize::dir(models_dir);
    std::fs::create_dir_all(&d)?;
    let url = diarize::sherpa_archive().ok_or_else(|| anyhow!("Bu kompyuter turi uchun diarizatsiya dasturi yo'q"))?;
    if diarize::binary(models_dir).is_none() {
        let arch = d.join("sherpa.tar.bz2");
        let pp = p.clone();
        dl::download(&url, &arch, 5_000_000, cancel.clone(), move |a, b| pp("download", a, b)).await?;
        p("extract", 0, 0);
        let (a2, out) = (arch.clone(), d.join("sherpa"));
        tokio::task::spawn_blocking(move || extract_tar_bz2(&a2, &out, None)).await??;
        let _ = std::fs::remove_file(&arch);
        #[cfg(unix)]
        if let Some(b) = diarize::binary(models_dir) {
            use std::os::unix::fs::PermissionsExt;
            let _ = std::fs::set_permissions(&b, std::fs::Permissions::from_mode(0o755));
        }
    }
    if !diarize::seg_model(models_dir).exists() {
        let arch = d.join("seg.tar.bz2");
        let pp = p.clone();
        dl::download(diarize::SEG_URL, &arch, 1_000_000, cancel.clone(), move |a, b| pp("download", a, b)).await?;
        let (a2, dest) = (arch.clone(), diarize::seg_model(models_dir));
        tokio::task::spawn_blocking(move || extract_tar_bz2(&a2, dest.parent().unwrap(), Some(("model.onnx", dest.clone())))).await??;
        let _ = std::fs::remove_file(&arch);
    }
    if !diarize::emb_model(models_dir).exists() {
        let pp = p.clone();
        dl::download(diarize::EMB_URL, &diarize::emb_model(models_dir), 10_000_000, cancel, move |a, b| pp("download", a, b)).await?;
    }
    if !diarize::ready(models_dir) {
        bail!("diarizatsiya fayllari to'liq emas");
    }
    Ok(())
}

/// .tar.bz2 ni ochadi. `only = Some((fayl_nomi, joy))` bo'lsa — faqat shu nomdagi faylni `joy` ga yozadi.
pub fn extract_tar_bz2(arch: &Path, out: &Path, only: Option<(&str, PathBuf)>) -> Result<()> {
    let f = std::fs::File::open(arch)?;
    let mut t = tar::Archive::new(bzip2::read::BzDecoder::new(f));
    std::fs::create_dir_all(out)?;
    match only {
        None => t.unpack(out)?,
        Some((name, dest)) => {
            for e in t.entries()? {
                let mut e = e?;
                let path = e.path()?.to_path_buf();
                if path.file_name().and_then(|n| n.to_str()) == Some(name) {
                    e.unpack(&dest)?;
                    return Ok(());
                }
            }
            bail!("arxivda {name} yo'q");
        }
    }
    Ok(())
}

// ------------------------------------------------------------------ Dvigatel (Python + PyTorch)
fn uv_asset() -> Option<&'static str> {
    if cfg!(all(target_os = "macos", target_arch = "aarch64")) {
        Some("uv-aarch64-apple-darwin.tar.gz")
    } else if cfg!(all(target_os = "macos", target_arch = "x86_64")) {
        Some("uv-x86_64-apple-darwin.tar.gz")
    } else if cfg!(all(target_os = "windows", target_arch = "x86_64")) {
        Some("uv-x86_64-pc-windows-msvc.zip")
    } else if cfg!(all(target_os = "linux", target_arch = "x86_64")) {
        Some("uv-x86_64-unknown-linux-gnu.tar.gz")
    } else {
        None
    }
}

fn uv_bin(dir: &Path) -> PathBuf {
    dir.join(if cfg!(windows) { "uv.exe" } else { "uv" })
}

/// PyTorch qaysi manbadan: NVIDIA bo'lsa CUDA, Mac'da oddiy (MPS ichida), qolganlarida CPU (yengil).
pub fn torch_index() -> Option<&'static str> {
    match gpu_hint() {
        "nvidia" => Some("https://download.pytorch.org/whl/cu124"),
        "apple" => None,
        _ if cfg!(target_os = "macos") => None,
        _ => Some("https://download.pytorch.org/whl/cpu"),
    }
}

async fn install_engine(models_dir: &Path, cancel: Arc<AtomicBool>, p: Progress) -> Result<()> {
    let d = engine_dir(models_dir);
    std::fs::create_dir_all(&d)?;
    let uv = uv_bin(&d);
    if !uv.exists() {
        let asset = uv_asset().ok_or_else(|| anyhow!("Bu kompyuter turi uchun Dvigatel yo'q"))?;
        let url = format!("https://github.com/astral-sh/uv/releases/download/{UV_VERSION}/{asset}");
        let arch = d.join(asset);
        let pp = p.clone();
        dl::download(&url, &arch, 5_000_000, cancel.clone(), move |a, b| pp("download", a, b)).await?;
        let (a2, dest) = (arch.clone(), uv.clone());
        tokio::task::spawn_blocking(move || extract_uv(&a2, &dest)).await??;
        let _ = std::fs::remove_file(&arch);
    }
    let venv = d.join("venv");
    if !worker::python(&d).exists() {
        p("python", 0, 0);
        let v = venv.to_string_lossy().to_string();
        run_uv(&d, &["venv", "--python", "3.11", "--seed", &v], &cancel, &p, "python").await?;
    }
    let py = worker::python(&d).to_string_lossy().to_string();
    p("torch", 0, 0);
    let mut args: Vec<String> = vec!["pip".into(), "install".into(), "--python".into(), py.clone()];
    if let Some(ix) = torch_index() {
        args.extend(["--index-url".into(), ix.into(), "--extra-index-url".into(), "https://pypi.org/simple".into(), "--index-strategy".into(), "unsafe-best-match".into()]);
    }
    args.extend([format!("torch=={TORCH}"), format!("torchaudio=={TORCH}")]);
    let a: Vec<&str> = args.iter().map(String::as_str).collect();
    run_uv(&d, &a, &cancel, &p, "torch").await?;
    p("packages", 0, 0);
    let mut args2: Vec<String> = vec!["pip".into(), "install".into(), "--python".into(), py.clone()];
    if let Some(ix) = torch_index() {
        // torch qayta (boshqa versiyaga) almashib ketmasin
        args2.extend(["--extra-index-url".into(), ix.into(), "--index-strategy".into(), "unsafe-best-match".into()]);
    }
    args2.extend([format!("chatterbox-tts=={CHATTERBOX}"), "setuptools<81".into(), "edge-tts".into(), "soundfile".into(),
                  format!("torch=={TORCH}"), format!("torchaudio=={TORCH}")]);
    let a2: Vec<&str> = args2.iter().map(String::as_str).collect();
    run_uv(&d, &a2, &cancel, &p, "packages").await?;
    // ishchini tekshiramiz: torch yuklanadimi, qaysi qurilma
    p("check", 0, 0);
    let out = tokio::process::Command::new(&py)
        .args(["-c", "import torch,sys; d='cuda' if torch.cuda.is_available() else ('mps' if getattr(torch.backends,'mps',None) and torch.backends.mps.is_available() else 'cpu'); print(d)"])
        .output()
        .await
        .context("Dvigatel tekshiruvi")?;
    if !out.status.success() {
        bail!("Dvigatel tekshiruvdan o'tmadi: {}", String::from_utf8_lossy(&out.stderr).lines().last().unwrap_or(""));
    }
    let device = String::from_utf8_lossy(&out.stdout).trim().to_string();
    std::fs::create_dir_all(marker(models_dir, "engine").parent().unwrap())?;
    std::fs::write(marker(models_dir, "engine"), serde_json::to_vec(&json!({"device": device, "torch": TORCH}))?)?;
    // yuklab olingan paketlar nusxasi (1–3 GB) endi kerak emas
    let _ = std::fs::remove_dir_all(d.join("cache"));
    Ok(())
}

fn extract_uv(arch: &Path, dest: &Path) -> Result<()> {
    let want = dest.file_name().and_then(|n| n.to_str()).unwrap_or("uv").to_string();
    let name = arch.to_string_lossy().to_string();
    if name.ends_with(".zip") {
        let mut z = zip::ZipArchive::new(std::fs::File::open(arch)?)?;
        for i in 0..z.len() {
            let mut f = z.by_index(i)?;
            if f.name().rsplit('/').next() == Some(want.as_str()) {
                let mut out = std::fs::File::create(dest)?;
                std::io::copy(&mut f, &mut out)?;
                return Ok(());
            }
        }
    } else {
        let mut t = tar::Archive::new(flate2::read::GzDecoder::new(std::fs::File::open(arch)?));
        for e in t.entries()? {
            let mut e = e?;
            if e.path()?.file_name().and_then(|n| n.to_str()) == Some(want.as_str()) {
                e.unpack(dest)?;
                #[cfg(unix)]
                {
                    use std::os::unix::fs::PermissionsExt;
                    std::fs::set_permissions(dest, std::fs::Permissions::from_mode(0o755))?;
                }
                return Ok(());
            }
        }
    }
    bail!("arxivda {want} yo'q")
}

/// `uv` buyrug'i: chiqishidan oxirgi qatorlar xato matniga olinadi.
async fn run_uv(dir: &Path, args: &[&str], cancel: &Arc<AtomicBool>, p: &Progress, step: &str) -> Result<()> {
    let mut cmd = tokio::process::Command::new(uv_bin(dir));
    cmd.args(args)
        .env("UV_PYTHON_INSTALL_DIR", dir.join("python"))
        .env("UV_CACHE_DIR", dir.join("cache"))
        // kompyuterdagi boshqa Python'larga bog'lanmasin — doim o'zining toza nusxasi
        .env("UV_PYTHON_PREFERENCE", "only-managed")
        .env("UV_NO_PROGRESS", "1")
        .env("UV_LINK_MODE", "copy")
        // kompyuterdagi sertifikatlar (korporativ proksi/antivirus bo'lsa ham ishlasin)
        .env("UV_NATIVE_TLS", "1")
        .stdin(Stdio::null())
        // stdout o'qilmaydi — to'lib qolib uv to'xtab qolmasin (holat stderr'dan olinadi)
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .kill_on_drop(true);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000);
    }
    let mut child = cmd.spawn().context("uv ishga tushmadi")?;
    let mut err = BufReader::new(child.stderr.take().unwrap()).lines();
    let mut tail: Vec<String> = vec![];
    let mut n = 0u64;
    loop {
        tokio::select! {
            l = err.next_line() => match l? {
                Some(line) => {
                    n += 1;
                    p(step, n, 0);
                    tail.push(line);
                    if tail.len() > 8 { tail.remove(0); }
                }
                None => break,
            },
            _ = tokio::time::sleep(std::time::Duration::from_millis(500)) => {
                if cancel.load(Ordering::Relaxed) {
                    let _ = child.kill().await;
                    bail!("CANCELED");
                }
            }
        }
    }
    let st = child.wait().await?;
    if !st.success() {
        bail!("o'rnatish xatosi ({step}): {}", tail.join(" | ").chars().take(500).collect::<String>());
    }
    Ok(())
}

// ------------------------------------------------------------------ tezlik o'lchash
/// Bitta model natijasini saqlaydi.
pub fn save_bench(models_dir: &Path, id: &str, rtf: f64, device: &str) {
    let mut b = bench_results(models_dir);
    if !b.is_object() {
        b = json!({});
    }
    b[id] = json!({"rtf": rtf, "device": device, "at": std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)});
    let _ = std::fs::write(bench_file(models_dir), serde_json::to_vec(&b).unwrap_or_default());
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn catalog_is_consistent() {
        for m in MODELS {
            assert!(info(m.id).is_some());
            if m.needs_engine {
                assert!(m.kind == "tts" || m.kind == "vc");
            }
        }
        let dir = std::env::temp_dir().join(format!("dublix_lm_{}", std::process::id()));
        assert!(installed(&dir, "edge"));
        assert!(!installed(&dir, "seed-vc"));
        assert!(!installed(&dir, "silero") && info("silero").is_none() && info("chatterbox-vc").is_none());
        assert!(!installed(&dir, "engine"));
        let s = status(&dir);
        assert_eq!(s["models"].as_array().unwrap().len(), MODELS.len());
    }

    #[test]
    fn cleanup_removes_old_models_and_zip_extracts_safely() {
        let dir = std::env::temp_dir().join(format!("dublix_cl_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("silero")).unwrap();
        std::fs::write(dir.join("silero").join("x.pt"), b"1").unwrap();
        std::fs::create_dir_all(marker(&dir, "x").parent().unwrap()).unwrap();
        std::fs::write(marker(&dir, "chatterbox-vc"), b"ok").unwrap();
        std::fs::write(marker(&dir, "chatterbox-multi"), b"ok").unwrap();
        std::fs::create_dir_all(hf_repo(&dir, "ResembleAI/chatterbox")).unwrap();
        cleanup_removed(&dir);
        assert!(!dir.join("silero").exists() && !marker(&dir, "chatterbox-vc").exists());
        assert!(hf_repo(&dir, "ResembleAI/chatterbox").exists(), "Multilingual fayllari qolishi kerak");
        // zip
        let zp = dir.join("a.zip");
        {
            let mut w = zip::ZipWriter::new(std::fs::File::create(&zp).unwrap());
            let o = zip::write::SimpleFileOptions::default();
            w.start_file("modules/commons.py", o).unwrap();
            std::io::Write::write_all(&mut w, b"x=1").unwrap();
            w.start_file("../evil.txt", o).unwrap();
            std::io::Write::write_all(&mut w, b"no").unwrap();
            w.finish().unwrap();
        }
        extract_zip(&zp, &dir.join("code")).unwrap();
        assert_eq!(std::fs::read(dir.join("code/modules/commons.py")).unwrap(), b"x=1");
        assert!(!dir.join("evil.txt").exists());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn extracts_single_file_from_tar_bz2() {
        let dir = std::env::temp_dir().join(format!("dublix_tar_{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let arch = dir.join("a.tar.bz2");
        {
            let f = std::fs::File::create(&arch).unwrap();
            let mut b = tar::Builder::new(bzip2::write::BzEncoder::new(f, bzip2::Compression::fast()));
            let data = b"onnx-bytes";
            let mut h = tar::Header::new_gnu();
            h.set_size(data.len() as u64);
            h.set_mode(0o644);
            h.set_cksum();
            b.append_data(&mut h, "pkg/model.onnx", &data[..]).unwrap();
            b.into_inner().unwrap().finish().unwrap();
        }
        let dest = dir.join("segmentation.onnx");
        extract_tar_bz2(&arch, &dir, Some(("model.onnx", dest.clone()))).unwrap();
        assert_eq!(std::fs::read(&dest).unwrap(), b"onnx-bytes");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
