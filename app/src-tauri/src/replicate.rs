//! Replicate HTTP API (foydalanuvchining o'z kaliti bilan). Alohida kutubxona shart emas: hammasi ilova ichida.
//! Model parametrlari nomini modelning o'z sxemasidan (OpenAPI) avtomatik aniqlaymiz.
use anyhow::{anyhow, bail, Context, Result};
use serde_json::{json, Value};
use std::path::Path;
use std::time::Duration;

fn base() -> String {
    // faqat sinov uchun almashtiriladi
    #[cfg(debug_assertions)]
    if let Ok(b) = std::env::var("DUBLIX_REPLICATE_BASE") {
        return b;
    }
    "https://api.replicate.com/v1".into()
}

#[derive(Clone)]
pub struct Client {
    http: reqwest::Client,
    token: String,
    schemas: std::sync::Arc<tokio::sync::Mutex<std::collections::HashMap<String, std::sync::Arc<Schema>>>>,
    log: Option<std::sync::Arc<dyn Fn(&str) + Send + Sync>>,
}

/// Bitta prediction uchun eng ko'p kutish.
const PREDICTION_TIMEOUT: Duration = Duration::from_secs(15 * 60);

fn mmss(d: Duration) -> String {
    format!("{}:{:02}", d.as_secs() / 60, d.as_secs() % 60)
}

/// So'rov ko'p bo'lsa (429) yoki vaqtincha xato (5xx) bo'lsa kutib qayta urinish.
const MAX_TRIES: u32 = 12;

fn rate_wait(err: &anyhow::Error, attempt: u32) -> Option<Duration> {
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

pub struct Schema {
    pub props: serde_json::Map<String, Value>,
    pub required: Vec<String>,
    root: Value,
}

impl Schema {
    pub fn has(&self, k: &str) -> bool {
        self.props.contains_key(k)
    }
    /// Birinchi mavjud nomni qaytaradi.
    pub fn pick(&self, names: &[&str]) -> Option<String> {
        names.iter().find(|n| self.has(n)).map(|s| s.to_string())
    }
    /// Maydonning ruxsat etilgan qiymatlari (enum), $ref/allOf orqali ham.
    pub fn enum_values(&self, k: &str) -> Vec<String> {
        let Some(p) = self.props.get(k) else { return vec![] };
        let mut stack = vec![p.clone()];
        while let Some(v) = stack.pop() {
            if let Some(arr) = v.get("enum").and_then(Value::as_array) {
                return arr.iter().filter_map(|x| x.as_str().map(String::from)).collect();
            }
            for key in ["allOf", "anyOf", "oneOf"] {
                if let Some(a) = v.get(key).and_then(Value::as_array) {
                    stack.extend(a.iter().cloned());
                }
            }
            if let Some(r) = v.get("$ref").and_then(Value::as_str) {
                let name = r.rsplit('/').next().unwrap_or("");
                if let Some(t) = self.root.pointer(&format!("/components/schemas/{name}")) {
                    stack.push(t.clone());
                }
            }
        }
        vec![]
    }
    pub fn default_of(&self, k: &str) -> Option<Value> {
        self.props.get(k).and_then(|p| p.get("default")).cloned()
    }
}

impl Client {
    pub fn new(token: &str) -> Self {
        let http = reqwest::Client::builder()
            .timeout(Duration::from_secs(600))
            .connect_timeout(Duration::from_secs(20))
            .build()
            .expect("http");
        Self { http, token: token.trim().to_string(), schemas: Default::default(), log: None }
    }

    /// Har bir qadamni (prediction holati, 429 kutish, xato) yozib boruvchi funksiya.
    pub fn with_log(mut self, f: impl Fn(&str) + Send + Sync + 'static) -> Self {
        self.log = Some(std::sync::Arc::new(f));
        self
    }

    pub fn note(&self, msg: &str) {
        if let Some(l) = &self.log {
            l(msg);
        }
    }

    fn auth(&self, r: reqwest::RequestBuilder) -> reqwest::RequestBuilder {
        r.bearer_auth(&self.token)
    }

    /// So'rovni yuboradi; 429/5xx bo'lsa kutib, qayta yuboradi (navbat bilan — parallel emas).
    async fn send(&self, make: impl Fn() -> reqwest::RequestBuilder) -> Result<Value> {
        let mut attempt = 0;
        loop {
            let res = match make().send().await {
                Ok(r) => Self::json(r).await,
                Err(e) if e.is_timeout() || e.is_connect() => Err(anyhow!("TEMPORARY: {e}")),
                Err(e) => Err(e.into()),
            };
            match res {
                Err(e) if attempt + 1 < MAX_TRIES => match rate_wait(&e, attempt) {
                    Some(d) => {
                        let why = if e.to_string().starts_with("RATE_LIMIT") { "429 (ko'p so'rov)" } else { "vaqtincha xato" };
                        self.note(&format!("Replicate: {why} — {} s kutib qayta urinamiz ({}/{})", d.as_secs(), attempt + 1, MAX_TRIES));
                        tokio::time::sleep(d).await;
                        attempt += 1;
                    }
                    None => return Err(e),
                },
                other => return other,
            }
        }
    }

    async fn json(r: reqwest::Response) -> Result<Value> {
        let status = r.status();
        let retry_after = r
            .headers()
            .get("retry-after")
            .and_then(|v| v.to_str().ok())
            .and_then(|v| v.trim().parse::<u64>().ok())
            .unwrap_or(0);
        let text = r.text().await.unwrap_or_default();
        if !status.is_success() {
            let detail = serde_json::from_str::<Value>(&text)
                .ok()
                .and_then(|v| v.get("detail").and_then(Value::as_str).map(String::from))
                .unwrap_or_else(|| text.chars().take(300).collect());
            match status.as_u16() {
                401 => bail!("REPLICATE_KEY_INVALID"),
                402 => bail!("REPLICATE_NO_CREDIT: {detail}"),
                429 => bail!("RATE_LIMIT:{retry_after}"),
                500..=599 => bail!("TEMPORARY: Replicate {status}: {detail}"),
                _ => bail!("Replicate {status}: {detail}"),
            }
        }
        Ok(serde_json::from_str(&text)?)
    }

    /// Kalitni tekshirish.
    pub async fn account(&self) -> Result<Value> {
        self.send(|| self.auth(self.http.get(format!("{}/account", base())))).await
    }

    /// Ixtiyoriy GET so'rov (masalan modellar to'plami).
    pub async fn api_get(&self, path: &str) -> Result<Value> {
        self.send(|| self.auth(self.http.get(format!("{}/{}", base(), path.trim_start_matches('/'))))).await
    }

    /// Model sxemasi (bir marta olinadi va eslab qolinadi).
    pub async fn schema(&self, model: &str) -> Result<std::sync::Arc<Schema>> {
        let mut cache = self.schemas.lock().await;
        if let Some(s) = cache.get(model) {
            return Ok(s.clone());
        }
        let s = std::sync::Arc::new(self.fetch_schema(model).await?);
        cache.insert(model.to_string(), s.clone());
        Ok(s)
    }

    async fn fetch_schema(&self, model: &str) -> Result<Schema> {
        let v = self.send(|| self.auth(self.http.get(format!("{}/models/{model}", base())))).await?;
        let root = v.pointer("/latest_version/openapi_schema").cloned().ok_or_else(|| anyhow!("{model}: sxema yo'q"))?;
        let input = root.pointer("/components/schemas/Input").cloned().unwrap_or(Value::Null);
        let props = input.get("properties").and_then(Value::as_object).cloned().unwrap_or_default();
        let required = input
            .get("required")
            .and_then(Value::as_array)
            .map(|a| a.iter().filter_map(|x| x.as_str().map(String::from)).collect())
            .unwrap_or_default();
        Ok(Schema { props, required, root })
    }

    /// Faylni Replicate'ga yuklaydi, model kirishi uchun URL qaytaradi.
    pub async fn upload(&self, path: &Path, mime: &str) -> Result<String> {
        let bytes = tokio::fs::read(path).await.with_context(|| format!("{}", path.display()))?;
        let name = path.file_name().and_then(|s| s.to_str()).unwrap_or("file").to_string();
        let v = self
            .send(|| {
                let part = reqwest::multipart::Part::bytes(bytes.clone())
                    .file_name(name.clone())
                    .mime_str(mime)
                    .expect("mime");
                let form = reqwest::multipart::Form::new().part("content", part);
                self.auth(self.http.post(format!("{}/files", base()))).multipart(form)
            })
            .await?;
        v.pointer("/urls/get").and_then(Value::as_str).map(String::from).ok_or_else(|| anyhow!("yuklash: URL yo'q"))
    }

    /// Modelni ishga tushiradi va natijani kutadi.
    pub async fn run(&self, model: &str, input: Value) -> Result<Value> {
        let mut last_err = None;
        for attempt in 0..3 {
            if attempt > 0 {
                tokio::time::sleep(Duration::from_secs(3 * attempt)).await;
            }
            match self.run_once(model, input.clone()).await {
                Ok(v) => return Ok(v),
                Err(e) => {
                    let s = e.to_string();
                    if s.contains("REPLICATE_KEY_INVALID") || s.contains("REPLICATE_NO_CREDIT") || s.contains("422")
                        || s.contains("RATE_LIMIT") || s.starts_with("TIMEOUT")
                    {
                        return Err(e);
                    }
                    self.note(&format!("{model}: xato, qayta urinamiz ({}/3): {}", attempt + 1, s.chars().take(200).collect::<String>()));
                    last_err = Some(e);
                }
            }
        }
        Err(last_err.unwrap())
    }

    async fn run_once(&self, model: &str, input: Value) -> Result<Value> {
        let body = json!({ "input": input });
        let mut p = self
            .send(|| {
                self.auth(self.http.post(format!("{}/models/{model}/predictions", base())))
                    .header("Prefer", "wait=60")
                    .json(&body)
            })
            .await?;
        let started = std::time::Instant::now();
        let id = p.get("id").and_then(Value::as_str).unwrap_or("?").to_string();
        let mut last_status = String::new();
        loop {
            let status = p.get("status").and_then(Value::as_str).unwrap_or("").to_string();
            if status != last_status {
                self.note(&format!("{model} [{id}]: {status} · {}", mmss(started.elapsed())));
                last_status = status.clone();
            }
            match status.as_str() {
                "succeeded" => return Ok(p.get("output").cloned().unwrap_or(Value::Null)),
                "failed" | "canceled" | "aborted" => {
                    bail!("{model}: {}", p.get("error").map(|e| e.to_string()).unwrap_or_else(|| "xato".into()))
                }
                _ => {}
            }
            if started.elapsed() > PREDICTION_TIMEOUT {
                // pul ketmasligi uchun bekor qilamiz
                let _ = self.auth(self.http.post(format!("{}/predictions/{id}/cancel", base()))).send().await;
                self.note(&format!("{model} [{id}]: {} da javob bermadi — bekor qilindi (holat: {status})", mmss(started.elapsed())));
                bail!("TIMEOUT: {model} ({status})");
            }
            // tekshirish oralig'i asta-sekin uzayadi (429 bo'lmasligi uchun)
            let el = started.elapsed().as_secs();
            let wait = if el < 30 { 1500 } else if el < 120 { 3000 } else { 5000 };
            tokio::time::sleep(Duration::from_millis(wait)).await;
            if el >= 30 && el % 30 < 5 {
                self.note(&format!("{model} [{id}]: {status} · {}", mmss(started.elapsed())));
            }
            let url = p
                .pointer("/urls/get")
                .and_then(Value::as_str)
                .map(String::from)
                .unwrap_or_else(|| format!("{}/predictions/{id}", base()));
            p = self.send(|| self.auth(self.http.get(&url))).await?;
        }
    }

    /// Natijadagi URL'dan fayl yuklab olish (Replicate fayllari kalit bilan ochiladi).
    pub async fn download(&self, url: &str, dest: &Path) -> Result<()> {
        if let Some(b64) = url.strip_prefix("data:").and_then(|s| s.split_once(";base64,")).map(|x| x.1) {
            let bytes = base64_decode(b64)?;
            tokio::fs::write(dest, bytes).await?;
            return Ok(());
        }
        let mut req = self.http.get(url);
        if url.contains("replicate.") {
            req = self.auth(req);
        }
        let r = req.send().await?;
        if !r.status().is_success() {
            bail!("yuklab olish {}: {}", r.status(), url);
        }
        tokio::fs::write(dest, r.bytes().await?).await?;
        Ok(())
    }
}

/// Natijadan birinchi URL'ni topadi (string, ro'yxat yoki obyekt ichida).
pub fn first_url(v: &Value) -> Option<String> {
    match v {
        Value::String(s) if s.starts_with("http") || s.starts_with("data:") => Some(s.clone()),
        Value::Array(a) => a.iter().find_map(first_url),
        Value::Object(o) => {
            for k in ["audio", "audio_out", "output", "url", "file", "wav", "mp3"] {
                if let Some(u) = o.get(k).and_then(first_url) {
                    return Some(u);
                }
            }
            o.values().find_map(first_url)
        }
        _ => None,
    }
}

/// Matn natijasi: string yoki tokenlar ro'yxati (stream) bo'lishi mumkin.
pub fn output_text(v: &Value) -> String {
    match v {
        Value::String(s) => s.clone(),
        Value::Array(a) => a.iter().map(output_text).collect::<Vec<_>>().join(""),
        Value::Object(o) => ["text", "output", "content", "response"]
            .iter()
            .find_map(|k| o.get(*k).map(output_text))
            .unwrap_or_default(),
        _ => String::new(),
    }
}

fn base64_decode(s: &str) -> Result<Vec<u8>> {
    const T: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut map = [255u8; 256];
    for (i, c) in T.iter().enumerate() {
        map[*c as usize] = i as u8;
    }
    let mut out = Vec::with_capacity(s.len() * 3 / 4);
    let mut buf = 0u32;
    let mut bits = 0;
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
    fn output_parsing() {
        assert_eq!(output_text(&json!(["Sal", "om"])), "Salom");
        assert_eq!(first_url(&json!({"meta": 1, "audio": "https://x/a.wav"})).unwrap(), "https://x/a.wav");
        assert_eq!(first_url(&json!(["https://x/b.mp3"])).unwrap(), "https://x/b.mp3");
        assert_eq!(base64_decode("U2Fsb20=").unwrap(), b"Salom");
    }
}

#[cfg(test)]
mod rate_tests {
    use super::*;

    #[test]
    fn waits_on_rate_limit_only() {
        assert_eq!(rate_wait(&anyhow!("RATE_LIMIT:30"), 0), Some(Duration::from_secs(30)));
        assert_eq!(rate_wait(&anyhow!("RATE_LIMIT:0"), 0), Some(Duration::from_secs(5)));
        assert_eq!(rate_wait(&anyhow!("RATE_LIMIT:0"), 9), Some(Duration::from_secs(60)));
        assert!(rate_wait(&anyhow!("TEMPORARY: 503"), 1).is_some());
        assert!(rate_wait(&anyhow!("REPLICATE_KEY_INVALID"), 0).is_none());
    }
}
