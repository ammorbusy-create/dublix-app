//! Katta fayllarni yuklab olish: uzilsa to'xtagan joyidan davom etadi (HTTP Range), bekor qilish mumkin.
use anyhow::{bail, Result};
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use tokio::io::AsyncWriteExt;

/// `url` -> `dest`. Avval `<dest>.part` ga yoziladi, tugagach nomi o'zgaradi.
/// `min_bytes` — to'liq faylning eng kichik hajmi (yarim fayl "tayyor" deb olinmasin).
/// `progress(yuklangan, jami)`.
pub async fn download(url: &str, dest: &Path, min_bytes: u64, cancel: Arc<AtomicBool>, progress: impl Fn(u64, u64)) -> Result<()> {
    // oldingi urinishda to'liq yuklangan fayl qayta yuklanmaydi
    if tokio::fs::metadata(dest).await.map(|m| m.len() >= min_bytes.max(1)).unwrap_or(false) {
        return Ok(());
    }
    if let Some(d) = dest.parent() {
        tokio::fs::create_dir_all(d).await?;
    }
    let part = dest.with_extension(format!("{}.part", dest.extension().and_then(|e| e.to_str()).unwrap_or("bin")));
    // read_timeout: aloqa uzilmasdan "qotib" qolsa (60 s ma'lumot kelmasa) — xato va qayta urinish, abadiy kutilmaydi
    let http = reqwest::Client::builder()
        .connect_timeout(std::time::Duration::from_secs(20))
        .read_timeout(std::time::Duration::from_secs(60))
        .build()?;
    let mut tries = 0;
    loop {
        let have = tokio::fs::metadata(&part).await.map(|m| m.len()).unwrap_or(0);
        let mut req = http.get(url);
        if have > 0 {
            req = req.header("Range", format!("bytes={have}-"));
        }
        let res: Result<()> = async {
            let mut r = req.send().await?;
            let status = r.status();
            if !status.is_success() {
                bail!("yuklab olish: HTTP {status} ({url})");
            }
            // server Range'ni qo'llamasa — boshidan
            let resume = status.as_u16() == 206 && have > 0;
            let total = r.content_length().map(|l| if resume { l + have } else { l }).unwrap_or(0);
            let mut f = if resume {
                tokio::fs::OpenOptions::new().append(true).open(&part).await?
            } else {
                tokio::fs::File::create(&part).await?
            };
            let mut done = if resume { have } else { 0 };
            let mut last = std::time::Instant::now();
            while let Some(c) = r.chunk().await? {
                if cancel.load(Ordering::Relaxed) {
                    f.flush().await?;
                    bail!("CANCELED");
                }
                f.write_all(&c).await?;
                done += c.len() as u64;
                if last.elapsed().as_millis() > 250 {
                    progress(done, total);
                    last = std::time::Instant::now();
                }
            }
            f.flush().await?;
            progress(done, total);
            if total > 0 && done < total {
                bail!("yuklab olish uzildi ({done}/{total})");
            }
            Ok(())
        }
        .await;
        match res {
            Ok(()) => break,
            Err(e) if e.to_string() == "CANCELED" => return Err(e),
            Err(_) if cancel.load(Ordering::Relaxed) => bail!("CANCELED"),
            Err(e) if tries < 6 => {
                tries += 1;
                tokio::time::sleep(std::time::Duration::from_secs(2 * tries)).await;
                let _ = e;
            }
            Err(e) => return Err(e),
        }
    }
    let size = tokio::fs::metadata(&part).await.map(|m| m.len()).unwrap_or(0);
    if size < min_bytes {
        let _ = tokio::fs::remove_file(&part).await;
        bail!("yuklangan fayl to'liq emas ({size} bayt)");
    }
    tokio::fs::rename(&part, dest).await?;
    Ok(())
}
