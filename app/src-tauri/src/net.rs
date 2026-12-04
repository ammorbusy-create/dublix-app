//! Barcha xizmatlar (fal, ElevenLabs, Google, DeepSeek) uchun umumiy HTTP: qayta urinish va tushunarli xatolar.
//! Xato kodlari (interfeys tarjima qiladi): KEY_INVALID:<xizmat>, NO_CREDIT:<xizmat>, RATE_LIMIT:<s>, TEMPORARY: ...
use anyhow::{anyhow, bail, Result};
use serde_json::Value;
use std::sync::Arc;
use std::time::Duration;

pub type Log = Option<Arc<dyn Fn(&str) + Send + Sync>>;

pub fn client() -> reqwest::Client {
    reqwest::Client::builder()
        .timeout(Duration::from_secs(900))
        .connect_timeout(Duration::from_secs(20))
        .build()
        .expect("http")
}

/// Sinovda xizmat manzilini almashtirish (faqat debug build): DUBLIX_<NOM>_BASE.
pub fn base(name: &str, default: &str) -> String {
    #[cfg(debug_assertions)]
    if let Ok(b) = std::env::var(format!("DUBLIX_{}_BASE", name.to_uppercase())) {
        return b;
    }
    let _ = name;
    default.to_string()
}

/// HTTP javobidan xato: kalit noto'g'ri / pul tugagan / vaqtincha / boshqa.
pub fn status_error(provider: &str, status: u16, body: &str, retry_after: u64) -> anyhow::Error {
    let detail = serde_json::from_str::<Value>(body)
        .ok()
        .and_then(|v| find_message(&v))
        .unwrap_or_else(|| body.chars().take(300).collect());
    let low = body.to_lowercase();
    if low.contains("api_key_invalid") || low.contains("api key not valid") || low.contains("invalid_api_key")
        || low.contains("invalid api key") || low.contains("authentication fails")
    {
        return anyhow!("KEY_INVALID:{provider}");
    }
    if status == 402 || low.contains("insufficient balance") || low.contains("exhausted balance") || low.contains("quota_exceeded")
        || low.contains("insufficient_quota") || low.contains("credits") && (status == 401 || status == 403)
    {
        return anyhow!("NO_CREDIT:{provider}: {detail}");
    }
    match status {
        401 | 403 => anyhow!("KEY_INVALID:{provider}"),
        429 => anyhow!("RATE_LIMIT:{retry_after}"),
        500..=599 => anyhow!("TEMPORARY: {provider} {status}: {detail}"),
        _ => anyhow!("HTTP{status}: {provider}: {detail}"),
    }
}

fn find_message(v: &Value) -> Option<String> {
    for k in ["detail", "message", "error"] {
        match v.get(k) {
            Some(Value::String(s)) => return Some(s.clone()),
            Some(x @ (Value::Object(_) | Value::Array(_))) => {
                if let Some(s) = find_message(x) {
                    return Some(s);
                }
                return Some(x.to_string().chars().take(300).collect());
            }
            _ => {}
        }
    }
    if let Value::Array(a) = v {
        return a.iter().find_map(find_message);
    }
    None
}

/// Xato HTTP kodini qaytaradi (masalan "HTTP400: ..." -> 400).
pub fn http_code(e: &anyhow::Error) -> Option<u16> {
    e.to_string().strip_prefix("HTTP")?.split(':').next()?.parse().ok()
}

fn wait_for(err: &anyhow::Error, attempt: u32) -> Option<Duration> {
    let s = err.to_string();
    if let Some(rest) = s.strip_prefix("RATE_LIMIT:") {
        let secs: u64 = rest.trim().parse().unwrap_or(0);
        let backoff = (5u64 << attempt.min(4)).min(60);
        return Some(Duration::from_secs(secs.max(backoff).min(120)));
    }
    if s.starts_with("TEMPORARY:") {
        return Some(Duration::from_secs((3u64 << attempt.min(4)).min(60)));
    }
    None
}

const MAX_TRIES: u32 = 10;

/// So'rov yuboradi (429/5xx/tarmoq uzilishida kutib qayta urinadi) va javob baytlarini qaytaradi.
pub async fn send(log: &Log, provider: &str, make: impl Fn() -> reqwest::RequestBuilder) -> Result<(Vec<u8>, String)> {
    let mut attempt = 0;
    loop {
        let res: Result<(Vec<u8>, String)> = match make().send().await {
            Ok(r) => {
                let status = r.status();
                let ra = r.headers().get("retry-after").and_then(|v| v.to_str().ok()).and_then(|v| v.trim().parse().ok()).unwrap_or(0);
                let ctype = r.headers().get("content-type").and_then(|v| v.to_str().ok()).unwrap_or("").to_string();
                match r.bytes().await {
                    Ok(b) if status.is_success() => Ok((b.to_vec(), ctype)),
                    Ok(b) => Err(status_error(provider, status.as_u16(), &String::from_utf8_lossy(&b), ra)),
                    Err(e) => Err(anyhow!("TEMPORARY: {provider}: {e}")),
                }
            }
            Err(e) if e.is_timeout() || e.is_connect() || e.is_request() => Err(anyhow!("TEMPORARY: {provider}: {e}")),
            Err(e) => Err(e.into()),
        };
        match res {
            Err(e) if attempt + 1 < MAX_TRIES => match wait_for(&e, attempt) {
                Some(d) => {
                    if let Some(l) = log {
                        let why = if e.to_string().starts_with("RATE_LIMIT") { "429 (ko'p so'rov)" } else { "vaqtincha xato" };
                        l(&format!("{provider}: {why} — {} s kutib qayta urinamiz ({}/{MAX_TRIES})", d.as_secs(), attempt + 1));
                    }
                    tokio::time::sleep(d).await;
                    attempt += 1;
                }
                None => return Err(e),
            },
            other => return other,
        }
    }
}

pub async fn send_json(log: &Log, provider: &str, make: impl Fn() -> reqwest::RequestBuilder) -> Result<Value> {
    let (b, _) = send(log, provider, make).await?;
    serde_json::from_slice(&b).map_err(|e| anyhow!("{provider}: javob JSON emas ({e}): {}", String::from_utf8_lossy(&b).chars().take(200).collect::<String>()))
}

pub fn b64(data: &[u8]) -> String {
    const T: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(data.len().div_ceil(3) * 4);
    for c in data.chunks(3) {
        let n = (c[0] as u32) << 16 | (*c.get(1).unwrap_or(&0) as u32) << 8 | *c.get(2).unwrap_or(&0) as u32;
        out.push(T[(n >> 18) as usize & 63] as char);
        out.push(T[(n >> 12) as usize & 63] as char);
        out.push(if c.len() > 1 { T[(n >> 6) as usize & 63] as char } else { '=' });
        out.push(if c.len() > 2 { T[n as usize & 63] as char } else { '=' });
    }
    out
}

pub fn b64_decode(s: &str) -> Result<Vec<u8>> {
    const T: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut map = [255u8; 256];
    for (i, c) in T.iter().enumerate() {
        map[*c as usize] = i as u8;
    }
    map[b'-' as usize] = 62;
    map[b'_' as usize] = 63;
    let mut out = Vec::with_capacity(s.len() * 3 / 4);
    let (mut buf, mut bits) = (0u32, 0);
    for c in s.bytes() {
        if c == b'=' || c.is_ascii_whitespace() {
            continue;
        }
        let v = map[c as usize];
        if v == 255 {
            bail!("base64");
        }
        buf = buf << 6 | v as u32;
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push((buf >> bits) as u8);
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn errors_are_classified() {
        assert_eq!(status_error("google", 400, r#"{"error":{"message":"API key not valid","status":"INVALID_ARGUMENT","details":[{"reason":"API_KEY_INVALID"}]}}"#, 0).to_string(), "KEY_INVALID:google");
        assert!(status_error("deepseek", 402, r#"{"error":{"message":"Insufficient Balance"}}"#, 0).to_string().starts_with("NO_CREDIT:deepseek"));
        assert!(status_error("fal", 403, r#"{"detail":"User is locked. Reason: Exhausted balance."}"#, 0).to_string().starts_with("NO_CREDIT:fal"));
        assert_eq!(status_error("elevenlabs", 401, r#"{"detail":{"status":"invalid_api_key"}}"#, 0).to_string(), "KEY_INVALID:elevenlabs");
        assert_eq!(status_error("x", 429, "", 7).to_string(), "RATE_LIMIT:7");
        assert!(status_error("x", 503, "busy", 0).to_string().starts_with("TEMPORARY:"));
        let e = status_error("fal", 422, r#"{"detail":[{"msg":"field required"}]}"#, 0);
        assert_eq!(http_code(&e), Some(422));
        assert!(e.to_string().contains("field required"));
    }

    #[test]
    fn base64_roundtrip() {
        for s in ["", "a", "ab", "abc", "Salom dunyo!"] {
            assert_eq!(b64_decode(&b64(s.as_bytes())).unwrap(), s.as_bytes());
        }
        assert_eq!(b64(b"Salom"), "U2Fsb20=");
    }
}
