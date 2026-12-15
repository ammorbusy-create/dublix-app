//! Dublix akkaunti (server) va maxfiy kalitlarni saqlash.
use crate::config;
use anyhow::{anyhow, bail, Result};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::time::Duration;

const SERVICE: &str = "app.dublix.desktop";

/// Kalitlar OS xavfsiz xotirasida (Windows Credential Manager / macOS Keychain).
/// Ishlamasa, ilova papkasidagi faylga (shifrlangan ko'rinishda) yoziladi.
pub struct Secrets {
    fallback_dir: PathBuf,
}

impl Secrets {
    pub fn new(dir: &Path) -> Self {
        Self { fallback_dir: dir.to_path_buf() }
    }
    fn file(&self, name: &str) -> PathBuf {
        self.fallback_dir.join(format!(".{name}.bin"))
    }
    fn xor(data: &[u8]) -> Vec<u8> {
        const K: &[u8] = b"dublix-local-obfuscation-v1";
        data.iter().enumerate().map(|(i, b)| b ^ K[i % K.len()]).collect()
    }
    pub fn get(&self, name: &str) -> Option<String> {
        if let Ok(e) = keyring::Entry::new(SERVICE, name) {
            if let Ok(v) = e.get_password() {
                return Some(v);
            }
        }
        std::fs::read(self.file(name)).ok().and_then(|b| String::from_utf8(Self::xor(&b)).ok())
    }
    pub fn set(&self, name: &str, value: &str) {
        let ok = keyring::Entry::new(SERVICE, name).and_then(|e| e.set_password(value)).is_ok()
            && self.get_keyring(name).as_deref() == Some(value);
        if ok {
            let _ = std::fs::remove_file(self.file(name));
        } else {
            let _ = std::fs::create_dir_all(&self.fallback_dir);
            let _ = std::fs::write(self.file(name), Self::xor(value.as_bytes()));
        }
    }
    fn get_keyring(&self, name: &str) -> Option<String> {
        keyring::Entry::new(SERVICE, name).ok()?.get_password().ok()
    }
    pub fn delete(&self, name: &str) {
        if let Ok(e) = keyring::Entry::new(SERVICE, name) {
            let _ = e.delete_credential();
        }
        let _ = std::fs::remove_file(self.file(name));
    }
}

/// Kompyuterning o'zgarmas raqami (Windows: MachineGuid, macOS: IOPlatformUUID, Linux: machine-id) asosida.
/// Xom raqam serverga yuborilmaydi — faqat uning SHA-256 xeshi. Fayl nusxalab boshqa kompyuterga ko'chirib bo'lmaydi.
pub fn device_id(dir: &Path) -> String {
    use sha2::{Digest, Sha256};
    let raw = machine_uid::get().ok().filter(|s| !s.trim().is_empty()).unwrap_or_else(|| fallback_id(dir));
    let mut h = Sha256::new();
    h.update(b"dublix-device-v1:");
    h.update(raw.trim().as_bytes());
    h.finalize().iter().map(|b| format!("{b:02x}")).collect()
}

fn fallback_id(dir: &Path) -> String {
    let f = dir.join("device_id");
    if let Ok(s) = std::fs::read_to_string(&f) {
        if !s.trim().is_empty() {
            return s.trim().to_string();
        }
    }
    let id = uuid::Uuid::new_v4().to_string();
    let _ = std::fs::create_dir_all(dir);
    let _ = std::fs::write(&f, &id);
    id
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct SubStatus {
    pub ok: bool,
    pub allowed: bool,
    pub username: Option<String>,
    pub expires_at: i64,
    pub plan: Option<String>,
    pub reason: Option<String>,
    /// "basic" | "pro" | None
    pub tier: Option<String>,
    pub pro_expires_at: i64,
}

fn http() -> reqwest::Client {
    reqwest::Client::builder()
        .timeout(Duration::from_secs(15))
        .connect_timeout(Duration::from_secs(8))
        .user_agent(concat!("Dublix/", env!("CARGO_PKG_VERSION")))
        .build()
        .expect("http")
}

/// Server manzillari (vergul bilan bir nechta bo'lishi mumkin: asosiy domen, keyin zaxira).
fn bases() -> Vec<String> {
    #[cfg(debug_assertions)]
    if let Ok(b) = std::env::var("DUBLIX_API_BASE_OVERRIDE") {
        return b.split(',').map(|x| x.trim().trim_end_matches('/').to_string()).filter(|x| !x.is_empty()).collect();
    }
    config::API_BASE.split(',').map(|x| x.trim().trim_end_matches('/').to_string()).filter(|x| !x.is_empty()).collect()
}

/// Oxirgi marta ishlagan manzil — keyingi so'rovlar undan boshlanadi.
static GOOD_BASE: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

/// Provayder ba'zan bitta manzilni uzib qo'yadi — har urinishda keyingi manzilga o'tamiz,
/// 4 aylanagacha qayta urinamiz (1, 3, 6 s kutib).
async fn send_retry(path: &str, make: impl Fn(String) -> reqwest::RequestBuilder) -> Result<reqwest::Response> {
    use std::sync::atomic::Ordering;
    let list = bases();
    let n = list.len().max(1);
    let start = GOOD_BASE.load(Ordering::Relaxed) % n;
    let mut last = None;
    for (round, wait) in [0u64, 1, 3, 6].iter().enumerate() {
        if *wait > 0 {
            tokio::time::sleep(Duration::from_secs(*wait)).await;
        }
        for k in 0..n {
            let idx = (start + k) % n;
            let url = format!("{}{path}", list.get(idx).map(String::as_str).unwrap_or(""));
            match make(url).send().await {
                Ok(r) if r.status().as_u16() >= 500 && round < 3 => last = Some(anyhow!("SERVER_ERROR")),
                Ok(r) => {
                    GOOD_BASE.store(idx, Ordering::Relaxed);
                    return Ok(r);
                }
                Err(_) => last = Some(anyhow!("OFFLINE")),
            }
        }
    }
    Err(last.unwrap_or_else(|| anyhow!("OFFLINE")))
}

fn api(path: &str) -> String {
    let list = bases();
    let i = GOOD_BASE.load(std::sync::atomic::Ordering::Relaxed) % list.len().max(1);
    format!("{}{path}", list.get(i).map(String::as_str).unwrap_or(""))
}

pub async fn login(username: &str, password: &str, device: &str) -> Result<(String, SubStatus)> {
    let c = http();
    let body = json!({"username": username, "password": password, "device_id": device});
    let r = send_retry("/api/login", |u| c.post(u).json(&body)).await?;
    let code = r.status().as_u16();
    let v: Value = r.json().await.unwrap_or(Value::Null);
    match code {
        200 => {}
        401 => bail!("BAD_CREDENTIALS"),
        403 if v.get("error").and_then(Value::as_str) == Some("device_limit") => bail!("DEVICE_LIMIT"),
        403 => bail!("BANNED"),
        426 => bail!("OLD_APP"),
        429 => bail!("TOO_MANY_ATTEMPTS"),
        _ => bail!("SERVER_ERROR"),
    }
    let token = v.get("token").and_then(Value::as_str).ok_or_else(|| anyhow!("SERVER_ERROR"))?.to_string();
    let st = SubStatus {
        ok: true,
        allowed: v.get("active").and_then(Value::as_bool).unwrap_or(false),
        username: v.get("username").and_then(Value::as_str).map(String::from),
        expires_at: v.get("expires_at").and_then(Value::as_i64).unwrap_or(0),
        plan: v.get("plan").and_then(Value::as_str).map(String::from),
        reason: None,
        tier: v.get("tier").and_then(Value::as_str).map(String::from),
        pro_expires_at: v.get("pro_expires_at").and_then(Value::as_i64).unwrap_or(0),
    };
    Ok((token, st))
}

/// Dublyajni boshlashdan oldin har safar chaqiriladi. Internet bo'lmasa — ruxsat yo'q.
pub async fn check(token: &str, device: &str) -> Result<SubStatus> {
    let c = http();
    let r = send_retry("/api/check", |u| c.post(u).bearer_auth(token).header("X-Device-Id", device)).await?;
    let code = r.status().as_u16();
    let v: Value = r.json().await.unwrap_or(Value::Null);
    if code == 401 {
        bail!("SESSION_EXPIRED");
    }
    if code == 403 {
        bail!("BANNED");
    }
    if code != 200 {
        bail!("SERVER_ERROR");
    }
    Ok(SubStatus {
        ok: true,
        allowed: v.get("allowed").and_then(Value::as_bool).unwrap_or(false),
        username: v.get("username").and_then(Value::as_str).map(String::from),
        expires_at: v.get("expires_at").and_then(Value::as_i64).unwrap_or(0),
        plan: v.get("plan").and_then(Value::as_str).map(String::from),
        reason: v.get("reason").and_then(Value::as_str).map(String::from),
        tier: v.get("tier").and_then(Value::as_str).map(String::from),
        pro_expires_at: v.get("pro_expires_at").and_then(Value::as_i64).unwrap_or(0),
    })
}

/// Ochiq ma'lumot (token kerak emas): /api/plans, /api/news.
pub async fn public_get(path: &str) -> Result<Value> {
    let c = http();
    let r = send_retry(path, |u| c.get(u)).await?;
    if !r.status().is_success() {
        bail!("SERVER_ERROR");
    }
    Ok(r.json().await?)
}

/// Yordam (support) suhbati.
pub async fn support_get(token: &str, device: &str) -> Result<Value> {
    let c = http();
    let r = send_retry("/api/support", |u| c.get(u).bearer_auth(token).header("X-Device-Id", device)).await?;
    match r.status().as_u16() {
        200 => Ok(r.json().await?),
        401 => bail!("SESSION_EXPIRED"),
        _ => bail!("SERVER_ERROR"),
    }
}

pub async fn support_send(token: &str, device: &str, text: &str) -> Result<()> {
    let c = http();
    let body = json!({"text": text});
    let r = send_retry("/api/support", |u| c.post(u).bearer_auth(token).header("X-Device-Id", device).json(&body)).await?;
    match r.status().as_u16() {
        200 => Ok(()),
        401 => bail!("SESSION_EXPIRED"),
        429 => bail!("TOO_MANY_MESSAGES"),
        400 => bail!("BAD_TEXT"),
        _ => bail!("SERVER_ERROR"),
    }
}

pub async fn logout(token: &str) {
    let _ = http().post(api("/api/logout")).bearer_auth(token).send().await;
}

#[cfg(test)]
mod tests {
    #[test]
    fn device_id_is_stable_hash() {
        let d = std::env::temp_dir();
        let a = super::device_id(&d);
        assert_eq!(a.len(), 64);
        assert!(a.chars().all(|c| c.is_ascii_hexdigit()));
        assert_eq!(a, super::device_id(&d));
    }
}
