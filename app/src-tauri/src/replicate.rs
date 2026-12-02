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
        Self { http, token: token.trim().to_string() }
    }

    fn auth(&self, r: reqwest::RequestBuilder) -> reqwest::RequestBuilder {
        r.bearer_auth(&self.token)
    }

    async fn json(r: reqwest::Response) -> Result<Value> {
        let status = r.status();
        let text = r.text().await.unwrap_or_default();
        if !status.is_success() {
            let detail = serde_json::from_str::<Value>(&text)
                .ok()
                .and_then(|v| v.get("detail").and_then(Value::as_str).map(String::from))
                .unwrap_or_else(|| text.chars().take(300).collect());
            match status.as_u16() {
                401 => bail!("REPLICATE_KEY_INVALID"),
                402 => bail!("REPLICATE_NO_CREDIT: {detail}"),
                _ => bail!("Replicate {status}: {detail}"),
            }
        }
        Ok(serde_json::from_str(&text)?)
    }

    /// Kalitni tekshirish.
    pub async fn account(&self) -> Result<Value> {
        Self::json(self.auth(self.http.get(format!("{}/account", base()))).send().await?).await
    }

    pub async fn schema(&self, model: &str) -> Result<Schema> {
        let v = Self::json(self.auth(self.http.get(format!("{}/models/{model}", base()))).send().await?).await?;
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
        let part = reqwest::multipart::Part::bytes(bytes).file_name(name).mime_str(mime)?;
        let form = reqwest::multipart::Form::new().part("content", part);
        let v = Self::json(self.auth(self.http.post(format!("{}/files", base()))).multipart(form).send().await?).await?;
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
                    if s.contains("REPLICATE_KEY_INVALID") || s.contains("REPLICATE_NO_CREDIT") || s.contains("422") {
                        return Err(e);
                    }
                    last_err = Some(e);
                }
            }
        }
        Err(last_err.unwrap())
    }

    async fn run_once(&self, model: &str, input: Value) -> Result<Value> {
        let resp = self
            .auth(self.http.post(format!("{}/models/{model}/predictions", base())))
            .header("Prefer", "wait=60")
            .json(&json!({ "input": input }))
            .send()
            .await?;
        let mut p = Self::json(resp).await?;
        let started = std::time::Instant::now();
        loop {
            match p.get("status").and_then(Value::as_str).unwrap_or("") {
                "succeeded" => return Ok(p.get("output").cloned().unwrap_or(Value::Null)),
                "failed" | "canceled" | "aborted" => {
                    bail!("{model}: {}", p.get("error").map(|e| e.to_string()).unwrap_or_else(|| "xato".into()))
                }
                _ => {}
            }
            if started.elapsed() > Duration::from_secs(1800) {
                bail!("{model}: vaqt tugadi");
            }
            tokio::time::sleep(Duration::from_millis(1500)).await;
            let url = p
                .pointer("/urls/get")
                .and_then(Value::as_str)
                .map(String::from)
                .or_else(|| p.get("id").and_then(Value::as_str).map(|id| format!("{}/predictions/{id}", base())))
                .ok_or_else(|| anyhow!("prediction id yo'q"))?;
            p = Self::json(self.auth(self.http.get(url)).send().await?).await?;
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
