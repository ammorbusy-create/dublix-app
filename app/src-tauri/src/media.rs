//! FFmpeg va yt-dlp bilan ishlash (ilova ichidagi dasturlar, foydalanuvchi kompyuterida).
use anyhow::{anyhow, bail, Context, Result};
use once_cell::sync::Lazy;
use regex::Regex;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use tokio::io::{AsyncBufReadExt, BufReader};
use tokio::process::Command;

pub fn bin(name: &str) -> PathBuf {
    let exe = if cfg!(windows) { format!("{name}.exe") } else { name.to_string() };
    let dir = std::env::current_exe().ok().and_then(|p| p.parent().map(Path::to_path_buf)).unwrap_or_default();
    let p = dir.join(&exe);
    if p.exists() {
        return p;
    }
    PathBuf::from(exe) // dev rejimida PATH'dan
}

fn cmd(name: &str) -> Command {
    let mut c = Command::new(bin(name));
    c.stdin(Stdio::null()).kill_on_drop(true);
    #[cfg(windows)]
    {
        c.creation_flags(0x0800_0000); // CREATE_NO_WINDOW: qora oyna chiqmasin
    }
    c
}

pub async fn ffmpeg(args: &[&str]) -> Result<()> {
    let out = cmd("ffmpeg")
        .args(["-hide_banner", "-nostdin", "-loglevel", "error", "-y"])
        .args(args)
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .output()
        .await
        .context("ffmpeg ishga tushmadi")?;
    if !out.status.success() {
        let err = String::from_utf8_lossy(&out.stderr);
        bail!("ffmpeg: {}", err.lines().rev().take(4).collect::<Vec<_>>().join(" | "));
    }
    Ok(())
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct Probe {
    pub duration_ms: i64,
    pub fps: f64,
    pub has_video: bool,
    pub has_audio: bool,
    pub width: u32,
    pub height: u32,
}

static RE_DUR: Lazy<Regex> = Lazy::new(|| Regex::new(r"Duration: (\d+):(\d+):(\d+(?:\.\d+)?)").unwrap());
static RE_FPS: Lazy<Regex> = Lazy::new(|| Regex::new(r"(\d+(?:\.\d+)?) fps").unwrap());
static RE_RES: Lazy<Regex> = Lazy::new(|| Regex::new(r"Video:.*?, (\d{2,5})x(\d{2,5})").unwrap());

pub fn parse_probe(stderr: &str) -> Option<Probe> {
    let d = RE_DUR.captures(stderr)?;
    let secs = d[1].parse::<f64>().ok()? * 3600.0 + d[2].parse::<f64>().ok()? * 60.0 + d[3].parse::<f64>().ok()?;
    let video_line = stderr.lines().find(|l| l.contains("Video:") && !l.contains("attached pic"));
    let has_video = video_line.is_some();
    let fps = video_line
        .and_then(|l| RE_FPS.captures(l))
        .and_then(|c| c[1].parse::<f64>().ok())
        .filter(|f| *f >= 10.0 && *f <= 60.0)
        .unwrap_or(30.0);
    let (width, height) = video_line
        .and_then(|l| RE_RES.captures(l))
        .map(|c| (c[1].parse().unwrap_or(0), c[2].parse().unwrap_or(0)))
        .unwrap_or((0, 0));
    Some(Probe { duration_ms: (secs * 1000.0) as i64, fps, has_video, has_audio: stderr.contains("Audio:"), width, height })
}

pub async fn probe(path: &Path) -> Result<Probe> {
    let out = cmd("ffmpeg")
        .args(["-hide_banner", "-nostdin", "-i"])
        .arg(path)
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .output()
        .await?;
    let s = String::from_utf8_lossy(&out.stderr);
    parse_probe(&s).ok_or_else(|| anyhow!("faylni o'qib bo'lmadi (video/audio emas)"))
}

fn p(path: &Path) -> &str {
    path.to_str().unwrap_or_default()
}

fn secs(ms: i64) -> String {
    format!("{:.3}", ms.max(0) as f64 / 1000.0)
}

/// Audio: SRT uchun (mono mp3, kichik hajm).
pub async fn audio_for_stt(input: &Path, out: &Path, start_ms: Option<i64>, len_ms: Option<i64>) -> Result<()> {
    let mut a: Vec<String> = vec![];
    if let Some(s) = start_ms {
        a.extend(["-ss".into(), secs(s)]);
    }
    if let Some(l) = len_ms {
        a.extend(["-t".into(), secs(l)]);
    }
    a.extend(["-i".into(), p(input).into(), "-vn".into(), "-ac".into(), "1".into(), "-ar".into(), "22050".into(),
              "-c:a".into(), "libmp3lame".into(), "-b:a".into(), "64k".into(), p(out).into()]);
    ffmpeg(&a.iter().map(String::as_str).collect::<Vec<_>>()).await
}

/// SRT uchun (toza vokal): balandligi `gain_db` ga ko'tariladi, oxirida cheklagich (kesilish bo'lmaydi).
pub async fn audio_for_stt_gain(input: &Path, out: &Path, gain_db: f32) -> Result<()> {
    let af = format!("volume={gain_db:.1}dB,alimiter=limit=0.95:level=false");
    ffmpeg(&["-i", p(input), "-vn", "-af", &af, "-ac", "1", "-ar", "22050", "-c:a", "libmp3lame", "-b:a", "64k", p(out)]).await
}

/// Bo'lak audiosi: stereo 44.1 kHz WAV (vokal ajratish uchun).
pub async fn audio_wav(input: &Path, out: &Path, start_ms: i64, len_ms: i64, channels: u8) -> Result<()> {
    let ch = channels.to_string();
    ffmpeg(&["-ss", &secs(start_ms), "-t", &secs(len_ms), "-i", p(input), "-vn", "-ac", &ch, "-ar", "44100",
             "-c:a", "pcm_f32le", p(out)]).await
}

/// Istalgan audio faylni mono 44.1 kHz WAV ga.
pub async fn to_mono_wav(input: &Path, out: &Path) -> Result<()> {
    ffmpeg(&["-i", p(input), "-vn", "-ac", "1", "-ar", "44100", "-c:a", "pcm_f32le", p(out)]).await
}

/// Yo'qotishsiz FLAC (Scribe uchun: vaqtlar asl WAV bilan namunagacha bir xil).
pub async fn wav_to_flac(input: &Path, out: &Path) -> Result<()> {
    ffmpeg(&["-i", p(input), "-ac", "1", "-ar", "44100", "-sample_fmt", "s16", "-c:a", "flac", p(out)]).await
}

pub async fn wav_to_mp3(input: &Path, out: &Path) -> Result<()> {
    ffmpeg(&["-i", p(input), "-ac", "1", "-ar", "22050", "-c:a", "libmp3lame", "-b:a", "64k", p(out)]).await
}

/// atempo zanjiri (har biri 0.5..2.0 oralig'ida — eng sifatli).
pub fn atempo_chain(mut t: f64) -> String {
    let mut parts = vec![];
    while t > 2.0 {
        parts.push("atempo=2.0".to_string());
        t /= 2.0;
    }
    while t < 0.5 {
        parts.push("atempo=0.5".to_string());
        t /= 0.5;
    }
    parts.push(format!("atempo={t:.6}"));
    parts.join(",")
}

/// WAV tezligini o'zgartiradi (ovoz balandligi o'zgarmaydi).
pub async fn tempo_wav(input: &Path, out: &Path, tempo: f64) -> Result<()> {
    let t = tempo.clamp(0.5, 2.0);
    ffmpeg(&["-i", p(input), "-af", &atempo_chain(t), "-ar", "44100", "-c:a", "pcm_f32le", p(out)]).await
}

/// ffmpeg ko'rsatgan yaxlitlangan kadr tezligi (23.98, 29.97 ...) -> aniq standart qiymat ("24000/1001", raqam).
/// Yaxlitlangan qiymat bilan qayta kodlansa vaqti-vaqti bilan kadr takrorlanadi yoki tushib qoladi.
pub fn exact_fps(fps: f64) -> (String, f64) {
    const STD: &[(&str, f64)] = &[("24000/1001", 24000.0 / 1001.0), ("24", 24.0), ("25", 25.0), ("30000/1001", 30000.0 / 1001.0),
                                  ("30", 30.0), ("50", 50.0), ("60000/1001", 60000.0 / 1001.0), ("60", 60.0)];
    STD.iter()
        .find(|(_, v)| (v - fps).abs() < 0.02)
        .map(|(s, v)| (s.to_string(), *v))
        .unwrap_or_else(|| (format!("{fps:.3}"), (fps * 1000.0).round() / 1000.0))
}

/// Videoning [start, start+src_len) qismini tezlik bilan `frames` kadrga keltiradi (ovozsiz).
pub async fn video_piece(input: &Path, out: &Path, start_ms: i64, src_len_ms: i64, out_ms: i64, fps: f64, frames: u64) -> Result<()> {
    let k = out_ms as f64 / src_len_ms.max(1) as f64;
    let (rate, _) = exact_fps(fps);
    let vf = format!(
        "setpts=(PTS-STARTPTS)*{k:.6},fps={rate},tpad=stop_mode=clone:stop_duration=2,scale=trunc(iw/2)*2:trunc(ih/2)*2,format=yuv420p"
    );
    let fr = frames.max(1).to_string();
    ffmpeg(&["-ss", &secs(start_ms), "-i", p(input), "-t", &secs(out_ms + 500), "-an", "-sn", "-dn",
             "-vf", &vf, "-frames:v", &fr, "-r", &rate,
             "-c:v", "libx264", "-preset", "veryfast", "-crf", "20", "-video_track_timescale", "90000", p(out)]).await
}

/// Faqat audio bo'lgan manba uchun: qora fon video.
pub async fn black_piece(out: &Path, out_ms: i64, fps: f64, frames: u64) -> Result<()> {
    let (rate, _) = exact_fps(fps);
    let src = format!("color=c=black:s=1280x720:r={rate}:d={}", secs(out_ms + 1000));
    ffmpeg(&["-f", "lavfi", "-i", &src, "-frames:v", &frames.max(1).to_string(), "-c:v", "libx264", "-preset", "veryfast",
             "-crf", "28", "-pix_fmt", "yuv420p", "-video_track_timescale", "90000", p(out)]).await
}

fn concat_list(files: &[PathBuf], list: &Path) -> Result<()> {
    let body: String = files
        .iter()
        .map(|f| format!("file '{}'\n", p(f).replace('\\', "/").replace('\'', "'\\''")))
        .collect();
    std::fs::write(list, body)?;
    Ok(())
}

/// Video bo'laklarini ulaydi va audio bilan birlashtiradi.
pub async fn assemble(pieces: &[PathBuf], audio: &Path, out: &Path, work: &Path) -> Result<()> {
    let list = work.join("pieces.txt");
    concat_list(pieces, &list)?;
    let video = work.join("video_only.mp4");
    ffmpeg(&["-f", "concat", "-safe", "0", "-i", p(&list), "-c", "copy", p(&video)]).await?;
    ffmpeg(&["-i", p(&video), "-i", p(audio), "-map", "0:v:0", "-map", "1:a:0", "-c:v", "copy", "-c:a", "aac",
             "-b:a", "192k", "-ar", "44100", "-shortest", "-movflags", "+faststart", p(out)]).await
}

/// Tayyor partlarni bitta videoga ulaydi.
pub async fn concat_parts(parts: &[PathBuf], out: &Path, work: &Path) -> Result<()> {
    let list = work.join("parts.txt");
    concat_list(parts, &list)?;
    ffmpeg(&["-f", "concat", "-safe", "0", "-i", p(&list), "-c", "copy", "-movflags", "+faststart", p(out)]).await
}

static RE_PCT: Lazy<Regex> = Lazy::new(|| Regex::new(r"\[download\]\s+(\d+(?:\.\d+)?)%").unwrap());

/// Partlarning videosini (kodlamasdan) ulaydi va bitta uzluksiz audio bilan birlashtiradi.
pub async fn concat_parts_with_audio(parts: &[PathBuf], audio: &Path, out: &Path, work: &Path) -> Result<()> {
    let list = work.join("parts.txt");
    concat_list(parts, &list)?;
    let video = work.join("final_video_only.mp4");
    ffmpeg(&["-f", "concat", "-safe", "0", "-i", p(&list), "-map", "0:v:0", "-c", "copy", p(&video)]).await?;
    ffmpeg(&["-i", p(&video), "-i", p(audio), "-map", "0:v:0", "-map", "1:a:0", "-c:v", "copy", "-c:a", "aac",
             "-b:a", "192k", "-ar", "44100", "-shortest", "-movflags", "+faststart", p(out)]).await?;
    let _ = std::fs::remove_file(video);
    Ok(())
}

/// Link orqali videoni yuklab oladi (yt-dlp). `progress` 0..1.
pub async fn download_url(url: &str, dir: &Path, cancel: std::sync::Arc<std::sync::atomic::AtomicBool>, mut progress: impl FnMut(f32)) -> Result<PathBuf> {
    use std::sync::atomic::Ordering;
    use tokio::io::AsyncReadExt;
    let tmpl = dir.join("source.%(ext)s");
    let mut child = cmd("yt-dlp")
        .args(["--no-playlist", "--newline", "--no-part", "--no-mtime", "--no-warnings", "--socket-timeout", "30", "--retries", "5", "-f",
               "bv*[height<=1080][ext=mp4]+ba[ext=m4a]/bv*[height<=1080]+ba/b[height<=1080]/b",
               "--merge-output-format", "mp4", "--ffmpeg-location"])
        .arg(bin("ffmpeg"))
        .arg("-o")
        .arg(&tmpl)
        .arg(url)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true)
        .spawn()
        .context("yt-dlp ishga tushmadi")?;
    // stderr parallel o'qiladi: aks holda u to'lib qolsa yt-dlp to'xtab, ilova abadiy kutib qolardi
    let mut stderr = child.stderr.take().unwrap();
    let err_task = tokio::spawn(async move {
        let mut buf = Vec::new();
        let _ = stderr.read_to_end(&mut buf).await;
        String::from_utf8_lossy(&buf).to_string()
    });
    let stdout = child.stdout.take().unwrap();
    let mut lines = BufReader::new(stdout).lines();
    loop {
        tokio::select! {
            l = lines.next_line() => match l? {
                Some(line) => {
                    if let Some(c) = RE_PCT.captures(&line) {
                        progress(c[1].parse::<f32>().unwrap_or(0.0) / 100.0);
                    }
                }
                None => break,
            },
            _ = tokio::time::sleep(std::time::Duration::from_millis(300)) => {
                if cancel.load(Ordering::Relaxed) {
                    let _ = child.kill().await;
                    bail!("CANCELED");
                }
            }
        }
    }
    let status = child.wait().await?;
    let e = err_task.await.unwrap_or_default();
    if !status.success() {
        bail!("Yuklab bo'lmadi: {}", e.lines().filter(|l| l.contains("ERROR")).last().unwrap_or(e.lines().last().unwrap_or("")));
    }
    for ext in ["mp4", "mkv", "webm", "mov", "m4a", "mp3"] {
        let f = dir.join(format!("source.{ext}"));
        if f.exists() {
            return Ok(f);
        }
    }
    bail!("Yuklangan fayl topilmadi")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn probe_parsing() {
        let s = "Input #0, mov,mp4\n  Duration: 00:12:03.52, start: 0.000000, bitrate: 1000 kb/s\n  Stream #0:0: Video: h264 (High), yuv420p, 1920x1080 [SAR 1:1 DAR 16:9], 29.97 fps, 30 tbr\n  Stream #0:1: Audio: aac, 44100 Hz, stereo";
        let p = parse_probe(s).unwrap();
        assert_eq!(p.duration_ms, 723_520);
        assert!((p.fps - 29.97).abs() < 1e-9);
        assert_eq!(exact_fps(29.97).0, "30000/1001");
        assert_eq!(exact_fps(23.98).0, "24000/1001");
        assert_eq!(exact_fps(25.0).0, "25");
        assert_eq!(exact_fps(59.94).0, "60000/1001");
        assert_eq!(exact_fps(14.5).0, "14.500");
        assert_eq!((p.width, p.height), (1920, 1080));
        assert!(p.has_video && p.has_audio);
    }

    /// yt-dlp stderr'ga ko'p yozsa ham (pipe to'lib qolishi) yuklash osilib qolmasligi kerak.
    #[cfg(unix)]
    #[tokio::test]
    async fn download_does_not_hang_on_noisy_stderr() {
        use std::os::unix::fs::PermissionsExt;
        let d = std::env::temp_dir().join(format!("dublix_dl_{}", std::process::id()));
        let bin = d.join("bin");
        std::fs::create_dir_all(&bin).unwrap();
        let fake = bin.join("yt-dlp");
        // 300 KB ogohlantirish (pipe buferi ~64 KB), keyin progress va fayl
        std::fs::write(&fake, "#!/bin/sh\nfor i in $(seq 1 3000); do echo 'WARNING: juda uzun ogohlantirish qatori ............................................................' >&2; done\necho '[download]  50.0% of 1MiB'\nfor a in \"$@\"; do last=\"$a\"; prev2=\"$prev\"; prev=\"$a\"; done\nout=$(echo \"$*\" | sed 's/.* -o \\([^ ]*\\) .*/\\1/')\necho video > \"$(dirname \"$out\")/source.mp4\"\necho '[download] 100.0% of 1MiB'\n").unwrap();
        std::fs::set_permissions(&fake, std::fs::Permissions::from_mode(0o755)).unwrap();
        let path = format!("{}:{}", bin.display(), std::env::var("PATH").unwrap_or_default());
        std::env::set_var("PATH", path);
        let seen = std::sync::Arc::new(std::sync::Mutex::new(vec![]));
        let s2 = seen.clone();
        let cancel = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
        let r = tokio::time::timeout(std::time::Duration::from_secs(20), download_url("https://x.test/v", &d, cancel, move |x| s2.lock().unwrap().push(x))).await;
        let f = r.expect("osilib qoldi").expect("yuklash xatosi");
        assert!(f.ends_with("source.mp4"));
        assert_eq!(*seen.lock().unwrap(), vec![0.5, 1.0]);
        std::fs::remove_dir_all(&d).ok();
    }

    #[test]
    fn tempo_chain() {
        assert_eq!(atempo_chain(1.25), "atempo=1.250000");
        assert_eq!(atempo_chain(3.0), "atempo=2.0,atempo=1.500000");
        assert_eq!(atempo_chain(0.2), "atempo=0.5,atempo=0.5,atempo=0.800000");
    }
}
