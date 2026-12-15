//! "Dvigatel" (Python + PyTorch) ishchisi bilan aloqa: bitta jarayon, JSON qatorlar (stdin/stdout).
use anyhow::{anyhow, bail, Context, Result};
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Arc;
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader, Lines};
use tokio::process::{Child, ChildStdin, ChildStdout};
use tokio::sync::Mutex;

pub struct Proc {
    child: Child,
    stdin: ChildStdin,
    lines: Lines<BufReader<ChildStdout>>,
}

/// Ishchi kerak bo'lganda ishga tushadi va keyingi so'rovlar uchun ochiq qoladi (model qayta yuklanmasin).
#[derive(Clone)]
pub struct Worker {
    engine_dir: PathBuf,
    script: PathBuf,
    proc: Arc<Mutex<Option<Proc>>>,
    seq: Arc<AtomicU64>,
}

pub fn python(engine_dir: &Path) -> PathBuf {
    if cfg!(windows) {
        engine_dir.join("venv").join("Scripts").join("python.exe")
    } else {
        engine_dir.join("venv").join("bin").join("python")
    }
}

impl Worker {
    pub fn new(engine_dir: PathBuf, script: PathBuf) -> Self {
        Self { engine_dir, script, proc: Arc::new(Mutex::new(None)), seq: Arc::new(AtomicU64::new(1)) }
    }

    async fn start(&self) -> Result<Proc> {
        let py = python(&self.engine_dir);
        if !py.exists() {
            bail!("MODEL_MISSING:engine");
        }
        let mut cmd = tokio::process::Command::new(&py);
        cmd.arg("-u").arg(&self.script);
        env_for(&mut cmd, &self.engine_dir);
        let log = std::fs::OpenOptions::new().create(true).append(true).open(self.engine_dir.join("worker.log"))?;
        cmd.stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::from(log)).kill_on_drop(true);
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            cmd.creation_flags(0x0800_0000);
        }
        let mut child = cmd.spawn().context("Dvigatel ishga tushmadi")?;
        let stdin = child.stdin.take().unwrap();
        let mut lines = BufReader::new(child.stdout.take().unwrap()).lines();
        // {"ready": true} kutiladi (torch yuklanishi bir necha soniya)
        let first = tokio::time::timeout(std::time::Duration::from_secs(180), lines.next_line())
            .await
            .map_err(|_| anyhow!("Dvigatel javob bermadi"))??;
        if !first.map(|l| l.contains("ready")).unwrap_or(false) {
            bail!("Dvigatel ishga tushmadi (worker.log ga qarang)");
        }
        Ok(Proc { child, stdin, lines })
    }

    /// So'rov yuboradi; oraliq holatlar `progress(0..1, xabar)` ga beriladi.
    pub async fn call(&self, mut req: Value, cancel: Option<Arc<AtomicBool>>, progress: impl Fn(f32, &str)) -> Result<Value> {
        let mut guard = self.proc.lock().await;
        let id = self.seq.fetch_add(1, Ordering::Relaxed);
        req["id"] = json!(id);
        let line = format!("{req}\n");
        // jarayon o'lib qolgan bo'lsa (masalan, xotira yetmay tizim to'xtatgan) — bir marta qayta ishga tushiramiz
        for attempt in 0..2 {
            if guard.is_none() {
                *guard = Some(self.start().await?);
            }
            let p = guard.as_mut().unwrap();
            let sent = async {
                p.stdin.write_all(line.as_bytes()).await?;
                p.stdin.flush().await
            }
            .await;
            match sent {
                Ok(()) => break,
                Err(e) if attempt == 0 => {
                    let _ = e;
                    *guard = None;
                }
                Err(e) => bail!("Dvigatel bilan aloqa uzildi: {e}"),
            }
        }
        let p = guard.as_mut().unwrap();
        loop {
            let line = tokio::select! {
                l = p.lines.next_line() => l?,
                _ = tokio::time::sleep(std::time::Duration::from_millis(500)) => {
                    if cancel.as_ref().map(|c| c.load(Ordering::Relaxed)).unwrap_or(false) {
                        // jarayonni to'xtatamiz — keyingi so'rovda qayta ishga tushadi
                        let _ = p.child.kill().await;
                        *guard = None;
                        bail!("CANCELED");
                    }
                    continue;
                }
            };
            let Some(line) = line else {
                *guard = None;
                bail!("Dvigatel to'xtab qoldi (worker.log ga qarang)");
            };
            let Ok(v) = serde_json::from_str::<Value>(&line) else { continue };
            if v.get("id").and_then(Value::as_u64) != Some(id) {
                continue;
            }
            if let Some(x) = v.get("progress").and_then(Value::as_f64) {
                progress(x as f32, v.get("msg").and_then(Value::as_str).unwrap_or(""));
                continue;
            }
            if v.get("ok").and_then(Value::as_bool) == Some(true) {
                return Ok(v);
            }
            let err = v.get("error").and_then(Value::as_str).unwrap_or("Dvigatel xatosi").to_string();
            bail!("{err}");
        }
    }

    pub async fn stop(&self) {
        if let Some(mut p) = self.proc.lock().await.take() {
            let _ = p.stdin.write_all(b"{\"cmd\":\"quit\"}\n").await;
            let _ = tokio::time::timeout(std::time::Duration::from_secs(3), p.child.wait()).await;
            let _ = p.child.kill().await;
        }
    }
}

/// Dvigatel jarayonlari uchun muhit: modellar keshi shu papkada (foydalanuvchi papkasini to'ldirmasin).
pub fn env_for(cmd: &mut tokio::process::Command, engine_dir: &Path) {
    cmd.env("HF_HOME", engine_dir.join("hf"))
        .env("TORCH_HOME", engine_dir.join("torch"))
        .env("HF_HUB_DISABLE_PROGRESS_BARS", "1")
        .env("HF_HUB_DISABLE_TELEMETRY", "1")
        .env("TQDM_DISABLE", "1")
        .env("PYTHONIOENCODING", "utf-8")
        .env("PYTORCH_ENABLE_MPS_FALLBACK", "1");
}
