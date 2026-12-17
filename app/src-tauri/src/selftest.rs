//! `Dublix --selftest <natija.txt>`: GUI ochmasdan ilova ichidagi dasturlarni tekshiradi (CI'da, o'rnatilgan ilovada).
use crate::{media, separator::Separator};
use std::io::Write;
use std::path::{Path, PathBuf};

/// O'rnatilgan ilovadagi resources papkasi.
pub fn resources_dir() -> PathBuf {
    let exe = std::env::current_exe().unwrap_or_default();
    let dir = exe.parent().map(Path::to_path_buf).unwrap_or_default();
    let mac = dir.join("../Resources/resources");
    if mac.exists() {
        return mac;
    }
    dir.join("resources")
}

pub fn ort_lib(res: &Path) -> PathBuf {
    res.join(if cfg!(windows) { "onnxruntime.dll" } else if cfg!(target_os = "macos") { "libonnxruntime.dylib" } else { "libonnxruntime.so" })
}

pub fn run(out: &Path) -> i32 {
    let mut log = String::new();
    let mut ok = true;
    let rt = tokio::runtime::Runtime::new().expect("tokio");
    for (name, arg) in [("ffmpeg", "-version"), ("yt-dlp", "--version"), ("whisper-cli", "--version")] {
        let r = rt.block_on(async {
            let mut c = tokio::process::Command::new(media::bin(name));
            c.arg(arg);
            #[cfg(windows)]
            c.creation_flags(0x0800_0000);
            c.output().await
        });
        match r {
            Ok(o) if o.status.success() => {
                let all = format!("{}{}", String::from_utf8_lossy(&o.stdout), String::from_utf8_lossy(&o.stderr));
                let first = all.lines().find(|l| !l.trim().is_empty()).unwrap_or("").to_string();
                log.push_str(&format!("OK   {name}: {first}\n"));
            }
            Ok(o) => {
                ok = false;
                log.push_str(&format!("FAIL {name}: exit {:?}\n{}\n", o.status.code(), String::from_utf8_lossy(&o.stderr)));
            }
            Err(e) => {
                ok = false;
                log.push_str(&format!("FAIL {name}: {e}\n"));
            }
        }
    }
    let res = resources_dir();
    // Whisper VAD modeli, Dvigatel ishchisi va tezlik o'lchash namunasi
    for (what, f) in [("silero VAD", res.join(crate::whisper::VAD_FILE)), ("Dvigatel ishchisi", res.join("worker").join("dublix_worker.py")),
                      ("tezlik namunasi", res.join("worker").join("bench.wav")),
                      ("o'zbekcha matn normalizatori", res.join("worker").join("uz_normalize.py")),
                      ("Kokoro lug'ati", res.join("worker").join("kokoro_config.json"))] {
        match std::fs::metadata(&f) {
            Ok(m) if m.len() > 1_000 => log.push_str(&format!("OK   {what}: {} KB\n", m.len() / 1024)),
            _ => {
                ok = false;
                log.push_str(&format!("FAIL {what}: {} yo'q\n", f.display()));
            }
        }
    }
    let sep = Separator::new(&ort_lib(&res), &res.join("vocals.onnx")).and_then(|mut s| {
        let n = 44_100;
        let tone: Vec<f32> = (0..n).map(|i| (i as f32 * 0.05).sin() * 0.3).collect();
        s.vocals(&tone, &tone, |_| {}).map(|(v, _)| v.len())
    });
    match sep {
        Ok(len) if len == 44_100 => log.push_str("OK   vokal ajratish (ONNX Runtime + model)\n"),
        Ok(len) => {
            ok = false;
            log.push_str(&format!("FAIL vokal ajratish: uzunlik {len}\n"));
        }
        Err(e) => {
            ok = false;
            log.push_str(&format!("FAIL vokal ajratish: {e:#}\n"));
        }
    }
    log.push_str(if ok { "SELFTEST OK\n" } else { "SELFTEST FAILED\n" });
    let _ = std::fs::File::create(out).and_then(|mut f| f.write_all(log.as_bytes()));
    if ok { 0 } else { 1 }
}
