//! Xizmatlar va modellar: har bir bosqich (SRT, tarjima, TTS) uchun foydalanuvchi o'zi tanlaydi.
//!   SRT:     kompyuterda Whisper large-v3 (bepul) · ElevenLabs Scribe · fal.ai Scribe · Replicate Scribe
//!   Tarjima: top modellar (Gemini, Claude, GPT, DeepSeek, Grok, Qwen) — Google AI Studio / DeepSeek / fal.ai / Replicate orqali
//!   TTS:     Gemini TTS (Google / Replicate) · ElevenLabs v4 (ElevenLabs / fal.ai / Replicate)
//! Model nomlari ishlash paytida xizmatning o'z ro'yxatidan topiladi (eng yangi versiya) — nom o'zgarsa ham ishlayveradi.
use crate::{
    align::Word,
    langs,
    models::{self, Transcript},
    net::{self, Log},
    replicate,
    whisper,
};
use anyhow::{anyhow, bail, Result};
use once_cell::sync::Lazy;
use regex::Regex;
use serde::Serialize;
use serde_json::{json, Map, Value};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

pub const PROVIDERS: &[&str] = &["replicate", "fal", "elevenlabs", "google", "deepseek"];

// ================================================================ katalog
pub struct Family {
    pub id: &'static str,
    pub label: &'static str,
    owner: &'static str,
    /// muqobil talablar: biror guruhdagi hamma so'zlar id ichida bo'lishi kerak
    any_of: &'static [&'static [&'static str]],
    exclude: &'static [&'static str],
    /// taxminiy narx, $ / 1M token (kirish, chiqish)
    pub price: (f64, f64),
    /// o'ylaydigan (reasoning) model — chiqish tokenlari ko'proq
    pub thinking: bool,
    pub providers: &'static [&'static str],
}

const EX_COMMON: &[&str] = &["tts", "image", "vision", "embed", "live", "audio", "realtime", "search", "transcribe", "computer", "learnlm"];

pub static FAMILIES: &[Family] = &[
    Family { id: "gemini-pro", label: "Gemini 3.1 Pro", owner: "google", any_of: &[&["gemini", "pro"]],
             exclude: &["flash", "exp", "customtools"], price: (2.0, 12.0), thinking: true, providers: &["google", "replicate", "fal"] },
    Family { id: "claude-sonnet", label: "Claude Sonnet", owner: "anthropic", any_of: &[&["claude", "sonnet"]],
             exclude: &[], price: (3.0, 15.0), thinking: false, providers: &["replicate", "fal"] },
    Family { id: "gpt", label: "GPT-5", owner: "openai", any_of: &[&["gpt-"]],
             exclude: &["mini", "nano", "codex", "oss", "instruct", "chat", "pro", "4o", "turbo"], price: (1.25, 10.0), thinking: true, providers: &["replicate", "fal"] },
    Family { id: "claude-opus", label: "Claude Opus", owner: "anthropic", any_of: &[&["claude", "opus"]],
             exclude: &[], price: (5.0, 25.0), thinking: false, providers: &["replicate", "fal"] },
    Family { id: "gemini-flash", label: "Gemini 3 Flash", owner: "google", any_of: &[&["gemini", "flash"]],
             exclude: &["lite", "thinking", "exp"], price: (0.5, 3.0), thinking: true, providers: &["google", "replicate", "fal"] },
    Family { id: "deepseek-pro", label: "DeepSeek V4 Pro", owner: "deepseek", any_of: &[&["deepseek", "pro"], &["deepseek-chat"]],
             exclude: &["distill", "prover", "coder", "ocr", "math", "vl", "r1", "flash"], price: (0.5, 1.0), thinking: true, providers: &["deepseek", "fal", "replicate"] },
    Family { id: "gpt-4o", label: "GPT-4o", owner: "openai", any_of: &[&["gpt-4o"]],
             exclude: &["mini"], price: (2.5, 10.0), thinking: false, providers: &["replicate", "fal"] },
    Family { id: "gpt-mini", label: "GPT-5 mini", owner: "openai", any_of: &[&["gpt-", "mini"]],
             exclude: &["nano", "codex", "4o", "4.1"], price: (0.25, 2.0), thinking: true, providers: &["replicate", "fal"] },
    Family { id: "deepseek-flash", label: "DeepSeek V4 Flash", owner: "deepseek", any_of: &[&["deepseek", "flash"], &["deepseek-chat"]],
             exclude: &["distill", "prover", "coder", "ocr", "math", "vl", "r1"], price: (0.15, 0.6), thinking: false, providers: &["deepseek", "fal"] },
    Family { id: "grok", label: "Grok 4", owner: "x-ai", any_of: &[&["grok"]],
             exclude: &["mini", "fast", "code", "beta"], price: (3.0, 15.0), thinking: true, providers: &["fal"] },
    Family { id: "qwen-max", label: "Qwen Max", owner: "qwen", any_of: &[&["qwen", "max"]],
             exclude: &["vl", "coder", "thinking"], price: (1.2, 6.0), thinking: false, providers: &["fal"] },
];

pub fn family(id: &str) -> Option<&'static Family> {
    FAMILIES.iter().find(|f| f.id == id)
}

/// 1 soatlik video uchun taxminiy token soni (haqiqiy chekdan: ~20 daqiqa = 12k kirish, 64k chiqish "yuqori" fikrlashda).
pub const TOKENS_IN_PER_HOUR: f64 = 36_000.0;
pub fn tokens_out_per_hour(thinking: bool) -> f64 {
    if thinking { 120_000.0 } else { 45_000.0 }
}

pub struct TtsEngine {
    pub id: &'static str,
    pub label: &'static str,
    pub provider: &'static str,
}
pub static TTS_ENGINES: &[TtsEngine] = &[
    TtsEngine { id: "google:gemini", label: "Gemini TTS · Google AI Studio", provider: "google" },
    TtsEngine { id: "elevenlabs:v4", label: "ElevenLabs v4 · ElevenLabs (dialog)", provider: "elevenlabs" },
    TtsEngine { id: "fal:eleven", label: "ElevenLabs v4 · fal.ai", provider: "fal" },
    TtsEngine { id: "replicate:eleven", label: "ElevenLabs v3 · Replicate", provider: "replicate" },
    TtsEngine { id: "replicate:gemini", label: "Gemini TTS · Replicate", provider: "replicate" },
];

pub struct SttEngine {
    pub id: &'static str,
    pub label: &'static str,
    pub provider: Option<&'static str>,
    pub diarize: bool,
}
pub static STT_ENGINES: &[SttEngine] = &[
    SttEngine { id: "local", label: "Whisper large-v3 · kompyuterda (bepul)", provider: None, diarize: false },
    SttEngine { id: "elevenlabs", label: "Scribe v3 · ElevenLabs", provider: Some("elevenlabs"), diarize: true },
    SttEngine { id: "fal", label: "Scribe · fal.ai", provider: Some("fal"), diarize: true },
    SttEngine { id: "replicate", label: "Scribe v2 · Replicate", provider: Some("replicate"), diarize: true },
];

/// Xizmat til kodini rad etdimi ("uz" qo'llanmasa) — shunda tilsiz qayta yuboramiz.
fn lang_rejected(e: &anyhow::Error) -> bool {
    let s = e.to_string().to_lowercase();
    matches!(net::http_code(e), Some(400) | Some(422)) && (s.contains("language") || s.contains("not supported") || s.contains("unsupported"))
}

pub fn provider_of(engine: &str) -> Option<&str> {
    if engine == "local" || engine == "manual" || engine.is_empty() {
        return None;
    }
    Some(engine.split(':').next().unwrap_or(engine))
}

// ================================================================ model nomini topish
static VERSION_RE: Lazy<Regex> = Lazy::new(|| Regex::new(r"(\d+)(?:\.(\d+))?").unwrap());

/// Id ichidagi birinchi versiya raqami: "claude-sonnet-4.6" -> (4,6), "gpt-4o" -> (4,0), "qwen3-max" -> (3,0).
pub fn version_of(id: &str) -> (u32, u32) {
    let name = id.rsplit('/').next().unwrap_or(id);
    for c in VERSION_RE.captures_iter(name) {
        let major: u32 = c[1].parse().unwrap_or(0);
        if major >= 100 {
            continue; // sana, masalan 20250514
        }
        let minor: u32 = c.get(2).and_then(|m| m.as_str().parse().ok()).unwrap_or(0);
        return (major, minor);
    }
    (0, 0)
}

/// Ro'yxatdan oila uchun eng yangi modelni tanlaydi.
pub fn pick_model(ids: &[String], f: &Family) -> Option<String> {
    for group in f.any_of {
        let mut cands: Vec<&String> = ids
            .iter()
            .filter(|id| {
                let low = id.to_lowercase();
                if low.contains('/') && !low.starts_with(&format!("{}/", f.owner)) && !(f.owner == "deepseek" && low.starts_with("deepseek-ai/")) {
                    return false;
                }
                let name = low.rsplit('/').next().unwrap_or(&low).to_string();
                group.iter().all(|t| name.contains(t))
                    && !f.exclude.iter().any(|x| name.contains(x))
                    && !EX_COMMON.iter().any(|x| name.contains(x))
                    && !name.contains(':')
            })
            .collect();
        if cands.is_empty() {
            continue;
        }
        cands.sort_by(|a, b| {
            let pa = a.contains("preview") || a.contains("-exp");
            let pb = b.contains("preview") || b.contains("-exp");
            version_of(b).cmp(&version_of(a)).then(pa.cmp(&pb)).then(a.len().cmp(&b.len()))
        });
        return Some(cands[0].clone());
    }
    None
}

// ================================================================ ovozlar
#[derive(Clone, Debug, Serialize)]
pub struct VoiceInfo {
    pub id: String,
    pub name: String,
    pub gender: Option<char>,
    pub style: Option<String>,
}

/// ElevenLabs'ning standart ovozlari (fal.ai ham nomi bilan qabul qiladi).
const ELEVEN_PREMADE: &[(&str, &str, char, &str)] = &[
    ("21m00Tcm4TlvDq8ikWAM", "Rachel", 'f', "calm"), ("9BWtsMINqrJLrRacOk9x", "Aria", 'f', "expressive"),
    ("CwhRBWXzGAHq8TQ4Fs17", "Roger", 'm', "confident"), ("EXAVITQu4vr4xnSDxMaL", "Sarah", 'f', "soft"),
    ("FGY2WhTYpPnrIDTdsKH5", "Laura", 'f', "upbeat"), ("IKne3meq5aSn9XLyUdCD", "Charlie", 'm', "natural"),
    ("JBFqnCBsd6RMkjVDRZzb", "George", 'm', "warm"), ("N2lVS1w4EtoT3dr4eOWO", "Callum", 'm', "intense"),
    ("SAz9YHcvj6GT2YYXdXww", "River", 'f', "confident"), ("TX3LPaxmHKxFdv7VOQHJ", "Liam", 'm', "articulate"),
    ("XB0fDUnXU5powFXDhCwa", "Charlotte", 'f', "smooth"), ("Xb7hH8MSUJpSbSDYk0k2", "Alice", 'f', "confident"),
    ("XrExE9yKIg1WjnnlVkGX", "Matilda", 'f', "friendly"), ("bIHbv24MWmeRgasZH58o", "Will", 'm', "friendly"),
    ("cgSgspJ2msm6clMCkdW9", "Jessica", 'f', "expressive"), ("cjVigY5qzO86Huf0OWal", "Eric", 'm', "friendly"),
    ("iP95p4xoKVk53GoZ742B", "Chris", 'm', "casual"), ("nPczCjzI2devNBz1zQrb", "Brian", 'm', "deep"),
    ("onwK4e9ZLuTAKqWW03F9", "Daniel", 'm', "authoritative"), ("pFZP5JQG7iQjIQuC4Bku", "Lily", 'f', "warm"),
    ("pqHfZKP75CvOlQylNhV4", "Bill", 'm', "trustworthy"),
];

fn gemini_voices(names: Vec<String>) -> Vec<VoiceInfo> {
    let names: Vec<String> = if names.is_empty() { langs::VOICES.iter().map(|v| v.0.to_string()).collect() } else { names };
    names
        .into_iter()
        .map(|n| {
            let meta = langs::VOICES.iter().find(|v| v.0.eq_ignore_ascii_case(&n));
            VoiceInfo { id: n.clone(), gender: meta.map(|m| m.1), style: meta.map(|m| m.2.to_string()), name: n }
        })
        .collect()
}

fn eleven_premade(by_name: bool) -> Vec<VoiceInfo> {
    ELEVEN_PREMADE
        .iter()
        .map(|(id, n, g, s)| VoiceInfo { id: if by_name { n.to_string() } else { id.to_string() }, name: n.to_string(), gender: Some(*g), style: Some(s.to_string()) })
        .collect()
}

// ================================================================ Engines
#[derive(Clone)]
pub struct Engines {
    keys: HashMap<String, String>,
    http: reqwest::Client,
    replicate: Option<replicate::Client>,
    log: Log,
    cancel: Option<Arc<AtomicBool>>,
    cache: Arc<Mutex<HashMap<String, (Instant, Value)>>>,
    /// Whisper modeli turadigan papka va ilova resurslari
    pub models_dir: PathBuf,
    pub res_dir: PathBuf,
}

impl Engines {
    pub fn new(keys: HashMap<String, String>, models_dir: PathBuf, res_dir: PathBuf) -> Self {
        let replicate = keys.get("replicate").filter(|k| !k.is_empty()).map(|k| replicate::Client::new(k));
        // model ro'yxatlari ilova bo'yicha umumiy keshda (har safar qayta so'ralmaydi); kalit o'zgarsa kesh kaliti ham o'zgaradi
        static SHARED: std::sync::OnceLock<Arc<Mutex<HashMap<String, (Instant, Value)>>>> = std::sync::OnceLock::new();
        let cache = SHARED.get_or_init(Default::default).clone();
        Self { keys, http: net::client(), replicate, log: None, cancel: None, cache, models_dir, res_dir }
    }

    pub fn with_log(mut self, f: impl Fn(&str) + Send + Sync + 'static) -> Self {
        let f: Arc<dyn Fn(&str) + Send + Sync> = Arc::new(f);
        let g = f.clone();
        self.replicate = self.replicate.map(|c| c.with_log(move |m| g(m)));
        self.log = Some(f);
        self
    }

    pub fn with_cancel(mut self, c: Arc<AtomicBool>) -> Self {
        self.cancel = Some(c);
        self
    }

    pub fn note(&self, msg: &str) {
        if let Some(l) = &self.log {
            l(msg);
        }
    }

    fn check(&self) -> Result<()> {
        if self.cancel.as_ref().map(|c| c.load(Ordering::Relaxed)).unwrap_or(false) {
            bail!("CANCELED");
        }
        Ok(())
    }

    pub fn has_key(&self, provider: &str) -> bool {
        self.keys.get(provider).map(|k| !k.is_empty()).unwrap_or(false)
    }

    fn key(&self, provider: &str) -> Result<&str> {
        self.keys.get(provider).map(String::as_str).filter(|k| !k.is_empty()).ok_or_else(|| anyhow!("NO_KEY:{provider}"))
    }

    fn rep(&self) -> Result<&replicate::Client> {
        self.replicate.as_ref().ok_or_else(|| anyhow!("NO_KEY:replicate"))
    }

    /// Bosqich uchun kerakli kalit bormi (yo'q bo'lsa "NO_KEY:<xizmat>").
    pub fn require(&self, engine: &str) -> Result<()> {
        if let Some(p) = provider_of(engine) {
            self.key(p)?;
        }
        Ok(())
    }

    async fn cached<F, Fut>(&self, key: &str, ttl: Duration, f: F) -> Result<Value>
    where
        F: FnOnce() -> Fut,
        Fut: std::future::Future<Output = Result<Value>>,
    {
        use std::hash::{Hash, Hasher};
        let mut h = std::collections::hash_map::DefaultHasher::new();
        let mut ks: Vec<_> = self.keys.iter().collect();
        ks.sort();
        ks.hash(&mut h);
        let key = format!("{key}#{:x}", h.finish());
        if let Some((t, v)) = self.cache.lock().unwrap().get(&key) {
            if t.elapsed() < ttl {
                return Ok(v.clone());
            }
        }
        let v = f().await?;
        self.cache.lock().unwrap().insert(key, (Instant::now(), v.clone()));
        Ok(v)
    }

    // ------------------------------------------------------------ bazalar
    fn google_base() -> String {
        net::base("google", "https://generativelanguage.googleapis.com/v1beta")
    }
    fn deepseek_base() -> String {
        net::base("deepseek", "https://api.deepseek.com")
    }
    fn eleven_base() -> String {
        net::base("elevenlabs", "https://api.elevenlabs.io")
    }
    fn fal_queue() -> String {
        net::base("fal", "https://queue.fal.run")
    }
    fn fal_rest() -> String {
        net::base("fal_rest", "https://rest.alpha.fal.ai")
    }
    fn openrouter_models_url() -> String {
        net::base("openrouter", "https://openrouter.ai/api/v1") + "/models"
    }

    // ------------------------------------------------------------ model ro'yxatlari
    async fn provider_models(&self, provider: &str) -> Result<Vec<String>> {
        let v = self
            .cached(&format!("models:{provider}"), Duration::from_secs(3600), || async {
                let ids: Vec<String> = match provider {
                    "google" => {
                        let key = self.key("google")?.to_string();
                        let mut out = vec![];
                        let mut token = String::new();
                        for _ in 0..10 {
                            let url = format!("{}/models?pageSize=1000{}", Self::google_base(), if token.is_empty() { String::new() } else { format!("&pageToken={token}") });
                            let v = net::send_json(&self.log, "google", || self.http.get(&url).header("x-goog-api-key", &key)).await?;
                            for m in v.get("models").and_then(Value::as_array).into_iter().flatten() {
                                if let Some(n) = m.get("name").and_then(Value::as_str) {
                                    out.push(n.trim_start_matches("models/").to_string());
                                }
                            }
                            token = v.get("nextPageToken").and_then(Value::as_str).unwrap_or("").to_string();
                            if token.is_empty() {
                                break;
                            }
                        }
                        out
                    }
                    "deepseek" => {
                        let key = self.key("deepseek")?.to_string();
                        let v = net::send_json(&self.log, "deepseek", || self.http.get(format!("{}/models", Self::deepseek_base())).bearer_auth(&key)).await?;
                        v.get("data").and_then(Value::as_array).into_iter().flatten().filter_map(|m| m.get("id").and_then(Value::as_str).map(String::from)).collect()
                    }
                    "fal" => self.openrouter_list().await?.iter().filter_map(|m| m.get("id").and_then(Value::as_str).map(String::from)).collect(),
                    "replicate" => {
                        let c = self.rep()?;
                        let mut out = vec![];
                        for col in ["language-models", "official"] {
                            if let Ok(v) = c.api_get(&format!("collections/{col}")).await {
                                for m in v.get("models").and_then(Value::as_array).into_iter().flatten() {
                                    if let (Some(o), Some(n)) = (m.get("owner").and_then(Value::as_str), m.get("name").and_then(Value::as_str)) {
                                        out.push(format!("{o}/{n}"));
                                    }
                                }
                            }
                        }
                        out.sort();
                        out.dedup();
                        out
                    }
                    _ => vec![],
                };
                Ok(json!(ids))
            })
            .await?;
        Ok(v.as_array().into_iter().flatten().filter_map(|x| x.as_str().map(String::from)).collect())
    }

    async fn openrouter_list(&self) -> Result<Vec<Value>> {
        let v = self
            .cached("openrouter", Duration::from_secs(3600), || async {
                net::send_json(&self.log, "openrouter", || self.http.get(Self::openrouter_models_url())).await
            })
            .await?;
        Ok(v.get("data").and_then(Value::as_array).cloned().unwrap_or_default())
    }

    /// Tarjimon id ("<xizmat>:<oila>") -> haqiqiy model nomi.
    pub async fn resolve_translator(&self, translator: &str) -> Result<String> {
        let (provider, fam) = translator.split_once(':').ok_or_else(|| anyhow!("BAD_TRANSLATOR"))?;
        let f = family(fam).ok_or_else(|| anyhow!("BAD_TRANSLATOR"))?;
        let ids = self.provider_models(provider).await.unwrap_or_default();
        if let Some(m) = pick_model(&ids, f) {
            return Ok(m);
        }
        // ro'yxat olinmasa — ma'lum nomlar
        let fallback = match (provider, fam) {
            ("google", "gemini-pro") => "gemini-3.1-pro-preview",
            ("google", "gemini-flash") => "gemini-3-flash-preview",
            ("deepseek", "deepseek-pro") => "deepseek-v4-pro",
            ("deepseek", "deepseek-flash") => "deepseek-v4-flash",
            ("replicate", "gemini-pro") => "google/gemini-3.1-pro",
            ("replicate", "gemini-flash") => "google/gemini-3-flash",
            ("replicate", "claude-sonnet") => "anthropic/claude-4.5-sonnet",
            ("replicate", "gpt") => "openai/gpt-5",
            ("replicate", "gpt-mini") => "openai/gpt-5-mini",
            ("replicate", "gpt-4o") => "openai/gpt-4o",
            ("fal", "gemini-pro") => "google/gemini-3.1-pro-preview",
            ("fal", "gemini-flash") => "google/gemini-3-flash-preview",
            ("fal", "claude-sonnet") => "anthropic/claude-sonnet-4.6",
            ("fal", "claude-opus") => "anthropic/claude-opus-4.6",
            ("fal", "gpt") => "openai/gpt-5.2",
            ("fal", "gpt-mini") => "openai/gpt-5-mini",
            ("fal", "gpt-4o") => "openai/gpt-4o",
            ("fal", "deepseek-pro") => "deepseek/deepseek-v4-pro",
            ("fal", "deepseek-flash") => "deepseek/deepseek-v4-flash",
            ("fal", "grok") => "x-ai/grok-4",
            ("fal", "qwen-max") => "qwen/qwen3-max",
            _ => bail!("MODEL_NOT_FOUND:{translator}"),
        };
        Ok(fallback.to_string())
    }

    /// Interfeys uchun katalog: har bir bosqich variantlari (kalit bor-yo'qligi va narx bilan).
    pub async fn catalog(&self) -> Value {
        let mut tr = vec![];
        let or_prices: HashMap<String, (f64, f64)> = if self.has_key("fal") {
            self.openrouter_list()
                .await
                .unwrap_or_default()
                .iter()
                .filter_map(|m| {
                    let id = m.get("id")?.as_str()?.to_string();
                    let p = m.get("pricing")?;
                    let f = |k: &str| p.get(k).and_then(|x| x.as_str().and_then(|s| s.parse::<f64>().ok()).or_else(|| x.as_f64()));
                    Some((id, (f("prompt")? * 1e6, f("completion")? * 1e6)))
                })
                .collect()
        } else {
            HashMap::new()
        };
        for f in FAMILIES {
            for p in f.providers {
                let has = self.has_key(p);
                let mut model = None;
                let mut price = f.price;
                if has {
                    if let Ok(m) = self.resolve_translator(&format!("{p}:{}", f.id)).await {
                        if *p == "fal" {
                            if let Some(pp) = or_prices.get(&m) {
                                if pp.0 > 0.0 {
                                    price = *pp;
                                }
                            }
                        }
                        model = Some(m);
                    }
                }
                let cost = (TOKENS_IN_PER_HOUR * price.0 + tokens_out_per_hour(f.thinking) * price.1) / 1e6;
                tr.push(json!({"id": format!("{p}:{}", f.id), "family": f.id, "label": f.label, "provider": p,
                               "available": has, "model": model, "usd_per_hour": (cost * 100.0).round() / 100.0}));
            }
        }
        json!({
            "providers": PROVIDERS.iter().map(|p| json!({"id": p, "has_key": self.has_key(p)})).collect::<Vec<_>>(),
            "stt": STT_ENGINES.iter().map(|e| json!({"id": e.id, "label": e.label, "provider": e.provider,
                    "diarize": e.diarize, "available": e.provider.map(|p| self.has_key(p)).unwrap_or(true)})).collect::<Vec<_>>(),
            "translators": tr,
            "tts": TTS_ENGINES.iter().map(|e| json!({"id": e.id, "label": e.label, "provider": e.provider, "available": self.has_key(e.provider)})).collect::<Vec<_>>(),
        })
    }

    // ================================================================ tarjima (LLM)
    /// Bitta so'rov: tizim ko'rsatmasi + matn -> javob matni. Fikrlash darajasi: o'rtacha.
    pub async fn llm(&self, translator: &str, system: &str, prompt: &str) -> Result<String> {
        self.check()?;
        let (provider, _) = translator.split_once(':').ok_or_else(|| anyhow!("BAD_TRANSLATOR"))?;
        let model = self.resolve_translator(translator).await?;
        self.note(&format!("tarjima: {provider} · {model}"));
        match provider {
            "google" => self.google_llm(&model, system, prompt).await,
            "deepseek" => self.deepseek_llm(&model, system, prompt).await,
            "fal" => {
                let out = self.fal_run("openrouter/router", json!({"model": model, "system_prompt": system, "prompt": prompt})).await?;
                Ok(replicate::output_text(&out))
            }
            "replicate" => self.replicate_llm(&model, system, prompt).await,
            _ => bail!("BAD_TRANSLATOR"),
        }
    }

    async fn google_llm(&self, model: &str, system: &str, prompt: &str) -> Result<String> {
        let key = self.key("google")?.to_string();
        let url = format!("{}/models/{model}:generateContent", Self::google_base());
        let mut body = json!({
            "systemInstruction": {"parts": [{"text": system}]},
            "contents": [{"role": "user", "parts": [{"text": prompt}]}],
            "generationConfig": {"maxOutputTokens": 32768, "thinkingConfig": {"thinkingLevel": "medium"}},
        });
        let v = match net::send_json(&self.log, "google", || self.http.post(&url).header("x-goog-api-key", &key).json(&body)).await {
            Err(e) if net::http_code(&e) == Some(400) && e.to_string().to_lowercase().contains("think") => {
                body["generationConfig"].as_object_mut().unwrap().remove("thinkingConfig");
                net::send_json(&self.log, "google", || self.http.post(&url).header("x-goog-api-key", &key).json(&body)).await?
            }
            r => r?,
        };
        let text: String = v
            .pointer("/candidates/0/content/parts")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .filter(|p| !p.get("thought").and_then(Value::as_bool).unwrap_or(false))
            .filter_map(|p| p.get("text").and_then(Value::as_str))
            .collect();
        if text.is_empty() {
            bail!("google: bo'sh javob ({})", v.pointer("/candidates/0/finishReason").map(|x| x.to_string()).unwrap_or_default());
        }
        Ok(text)
    }

    async fn deepseek_llm(&self, model: &str, system: &str, prompt: &str) -> Result<String> {
        let key = self.key("deepseek")?.to_string();
        let url = format!("{}/chat/completions", Self::deepseek_base());
        let body = json!({"model": model, "messages": [{"role": "system", "content": system}, {"role": "user", "content": prompt}],
                          "max_tokens": 32768, "stream": false});
        let v = net::send_json(&self.log, "deepseek", || self.http.post(&url).bearer_auth(&key).json(&body)).await?;
        v.pointer("/choices/0/message/content").and_then(Value::as_str).map(String::from).ok_or_else(|| anyhow!("deepseek: bo'sh javob"))
    }

    async fn replicate_llm(&self, model: &str, system: &str, prompt: &str) -> Result<String> {
        let c = self.rep()?;
        let schema = c.schema(model).await?;
        let mut input = Map::new();
        let pk = schema.pick(&["prompt", "text", "input"]).unwrap_or_else(|| "prompt".into());
        if let Some(sk) = schema.pick(&["system_instruction", "system_prompt", "system"]) {
            input.insert(sk, json!(system));
            input.insert(pk, json!(prompt));
        } else {
            input.insert(pk, json!(format!("{system}\n\n{prompt}")));
        }
        if let Some(k) = schema.pick(&["max_output_tokens", "max_tokens", "max_completion_tokens"]) {
            input.insert(k, json!(32768));
        }
        for k in ["thinking_level", "reasoning_effort", "thinking_effort"] {
            if schema.has(k) {
                let opts = schema.enum_values(k);
                if opts.is_empty() || opts.iter().any(|o| o == "medium") {
                    input.insert(k.into(), json!("medium"));
                }
            }
        }
        Ok(replicate::output_text(&c.run(model, Value::Object(input)).await?))
    }

    // ================================================================ fal.ai
    async fn fal_run(&self, endpoint: &str, input: Value) -> Result<Value> {
        let key = format!("Key {}", self.key("fal")?);
        let submit = format!("{}/{endpoint}", Self::fal_queue());
        let sub = net::send_json(&self.log, "fal", || self.http.post(&submit).header("Authorization", &key).json(&input)).await?;
        let id = sub.get("request_id").and_then(Value::as_str).unwrap_or("?").to_string();
        let status_url = sub.get("status_url").and_then(Value::as_str).map(String::from)
            .unwrap_or_else(|| format!("{}/{endpoint}/requests/{id}/status", Self::fal_queue()));
        let response_url = sub.get("response_url").and_then(Value::as_str).map(String::from)
            .unwrap_or_else(|| format!("{}/{endpoint}/requests/{id}", Self::fal_queue()));
        let started = Instant::now();
        let mut last = String::new();
        loop {
            self.check().inspect_err(|_| {
                let url = sub.get("cancel_url").and_then(Value::as_str).map(String::from);
                if let Some(u) = url {
                    let (h, k) = (self.http.clone(), key.clone());
                    tokio::spawn(async move {
                        let _ = h.put(u).header("Authorization", k).send().await;
                    });
                }
            })?;
            let st = net::send_json(&self.log, "fal", || self.http.get(&status_url).header("Authorization", &key)).await?;
            let s = st.get("status").and_then(Value::as_str).unwrap_or("").to_string();
            if s != last {
                self.note(&format!("fal {endpoint} [{id}]: {s} · {}s", started.elapsed().as_secs()));
                last = s.clone();
            }
            match s.as_str() {
                "COMPLETED" => break,
                "IN_QUEUE" | "IN_PROGRESS" | "" => {}
                other => bail!("fal {endpoint}: {other} {}", st.get("error").map(|e| e.to_string()).unwrap_or_default()),
            }
            if started.elapsed() > Duration::from_secs(20 * 60) {
                bail!("TIMEOUT: fal {endpoint}");
            }
            let el = started.elapsed().as_secs();
            tokio::time::sleep(Duration::from_millis(if el < 30 { 1000 } else if el < 120 { 2500 } else { 5000 })).await;
        }
        let out = net::send_json(&self.log, "fal", || self.http.get(&response_url).header("Authorization", &key)).await?;
        Ok(out.get("response").filter(|r| r.is_object()).cloned().unwrap_or(out))
    }

    /// Faylni fal.ai saqlash joyiga yuklaydi; bo'lmasa data URI qaytaradi.
    async fn fal_upload(&self, path: &Path, mime: &str) -> Result<String> {
        let bytes = tokio::fs::read(path).await?;
        let key = format!("Key {}", self.key("fal")?);
        let name = path.file_name().and_then(|s| s.to_str()).unwrap_or("audio").to_string();
        let init_url = format!("{}/storage/upload/initiate?storage_type=fal-cdn-v3", Self::fal_rest());
        let init = net::send_json(&self.log, "fal", || {
            self.http.post(&init_url).header("Authorization", &key).json(&json!({"content_type": mime, "file_name": name}))
        })
        .await;
        match init {
            Ok(v) => {
                let up = v.get("upload_url").and_then(Value::as_str).ok_or_else(|| anyhow!("fal: upload_url yo'q"))?.to_string();
                let file_url = v.get("file_url").and_then(Value::as_str).ok_or_else(|| anyhow!("fal: file_url yo'q"))?.to_string();
                net::send(&self.log, "fal", || self.http.put(&up).header("Content-Type", mime).body(bytes.clone())).await?;
                Ok(file_url)
            }
            Err(e) if e.to_string().starts_with("KEY_INVALID") || e.to_string().starts_with("NO_CREDIT") => Err(e),
            Err(e) => {
                if bytes.len() > 40 << 20 {
                    return Err(e);
                }
                self.note(&format!("fal: fayl yuklash ishlamadi ({e}) — data URI bilan yuboriladi"));
                Ok(format!("data:{mime};base64,{}", net::b64(&bytes)))
            }
        }
    }

    async fn download(&self, url: &str, dest: &Path) -> Result<()> {
        if let Some(b64) = url.strip_prefix("data:").and_then(|s| s.split_once(";base64,")).map(|x| x.1) {
            tokio::fs::write(dest, net::b64_decode(b64)?).await?;
            return Ok(());
        }
        let (b, _) = net::send(&self.log, "download", || self.http.get(url)).await?;
        tokio::fs::write(dest, b).await?;
        Ok(())
    }

    // ================================================================ SRT
    /// Nutqni so'zlarga (vaqtlari bilan). `lang` — ma'lum bo'lsa (qayta SRT'da dublyaj tili).
    pub async fn transcribe(&self, engine: &str, audio: &Path, lang: Option<&str>, diarize: bool, progress: impl Fn(f32) + Send + Sync) -> Result<Transcript> {
        self.check()?;
        let mime = match audio.extension().and_then(|e| e.to_str()).unwrap_or("") {
            "flac" => "audio/flac",
            "wav" => "audio/wav",
            _ => "audio/mpeg",
        };
        let t = match engine {
            "local" => {
                whisper::transcribe(&self.models_dir, &self.res_dir, audio, lang, lang.is_none(), self.cancel.clone(), &progress, &self.log).await?
            }
            "replicate" => models::transcribe(self.rep()?, audio, lang, diarize).await?,
            "elevenlabs" => self.eleven_stt(audio, mime, lang, diarize).await?,
            "fal" => {
                let url = self.fal_upload(audio, mime).await?;
                let mut input = json!({"audio_url": url, "diarize": diarize, "tag_audio_events": false});
                if let Some(l) = lang {
                    input["language_code"] = json!(l);
                }
                let mut last = None;
                let mut out = None;
                for ep in ["fal-ai/elevenlabs/speech-to-text/scribe-v3", "fal-ai/elevenlabs/speech-to-text/scribe-v2", "fal-ai/elevenlabs/speech-to-text"] {
                    let mut r = self.fal_run(ep, input.clone()).await;
                    if matches!(&r, Err(e) if input.get("language_code").is_some() && lang_rejected(e)) {
                        self.note("fal Scribe: til kodi qabul qilinmadi, tilsiz qayta yuborilmoqda");
                        input.as_object_mut().unwrap().remove("language_code");
                        r = self.fal_run(ep, input.clone()).await;
                    }
                    match r {
                        Ok(v) => {
                            out = Some(v);
                            break;
                        }
                        Err(e) if matches!(net::http_code(&e), Some(404) | Some(405)) => last = Some(e),
                        Err(e) => return Err(e),
                    }
                }
                let v = out.ok_or_else(|| last.unwrap_or_else(|| anyhow!("fal: SRT modeli topilmadi")))?;
                words_result(&v, |m| self.note(m))?
            }
            _ => bail!("BAD_STT"),
        };
        Ok(t)
    }

    async fn eleven_stt(&self, audio: &Path, mime: &str, lang: Option<&str>, diarize: bool) -> Result<Transcript> {
        let key = self.key("elevenlabs")?.to_string();
        let bytes = tokio::fs::read(audio).await?;
        let name = audio.file_name().and_then(|s| s.to_str()).unwrap_or("audio").to_string();
        let url = format!("{}/v1/speech-to-text", Self::eleven_base());
        let mut last = None;
        for model in ["scribe_v3", "scribe_v2"] {
            let mut use_lang = lang;
            loop {
                let r = net::send_json(&self.log, "elevenlabs", || {
                    let part = reqwest::multipart::Part::bytes(bytes.clone()).file_name(name.clone()).mime_str(mime).expect("mime");
                    let mut form = reqwest::multipart::Form::new()
                        .text("model_id", model)
                        .text("timestamps_granularity", "word")
                        .text("diarize", if diarize { "true" } else { "false" })
                        .text("tag_audio_events", "false")
                        .part("file", part);
                    if let Some(l) = use_lang {
                        form = form.text("language_code", l.to_string());
                    }
                    self.http.post(&url).header("xi-api-key", &key).multipart(form)
                })
                .await;
                match r {
                    Ok(v) => return words_result(&v, |m| self.note(m)),
                    // til qabul qilinmasa — tilsiz (Scribe o'zi aniqlaydi)
                    Err(e) if use_lang.is_some() && lang_rejected(&e) => {
                        self.note(&format!("Scribe {model}: til kodi qabul qilinmadi, tilsiz qayta yuborilmoqda"));
                        use_lang = None;
                    }
                    Err(e) if matches!(net::http_code(&e), Some(400) | Some(404) | Some(422)) && e.to_string().to_lowercase().contains("model") => {
                        last = Some(e);
                        break;
                    }
                    Err(e) => return Err(e),
                }
            }
        }
        Err(last.unwrap())
    }

    // ================================================================ TTS
    pub async fn voices(&self, engine: &str) -> Result<Vec<VoiceInfo>> {
        match engine {
            "google:gemini" => Ok(gemini_voices(vec![])),
            "replicate:gemini" => {
                let c = self.rep()?;
                let s = c.schema(crate::config::MODEL_TTS).await?;
                Ok(gemini_voices(s.pick(&["voice", "voice_name", "speaker"]).map(|k| s.enum_values(&k)).unwrap_or_default()))
            }
            "fal:eleven" => Ok(eleven_premade(true)),
            "replicate:eleven" => {
                let model = self.replicate_eleven().await?;
                let s = self.rep()?.schema(&model).await?;
                let names = s.pick(&["voice", "voice_id", "voice_name"]).map(|k| s.enum_values(&k)).unwrap_or_default();
                if names.is_empty() {
                    return Ok(eleven_premade(true));
                }
                Ok(names
                    .into_iter()
                    .map(|n| {
                        let short = n.split([' ', '-', '(']).next().unwrap_or(&n).to_string();
                        let meta = ELEVEN_PREMADE.iter().find(|v| v.1.eq_ignore_ascii_case(&short));
                        VoiceInfo { id: n.clone(), name: n, gender: meta.map(|m| m.2), style: meta.map(|m| m.3.to_string()) }
                    })
                    .collect())
            }
            "elevenlabs:v4" => {
                let key = self.key("elevenlabs")?.to_string();
                let url = format!("{}/v1/voices", Self::eleven_base());
                let v = net::send_json(&self.log, "elevenlabs", || self.http.get(&url).header("xi-api-key", &key)).await?;
                let mut out: Vec<VoiceInfo> = v
                    .get("voices")
                    .and_then(Value::as_array)
                    .into_iter()
                    .flatten()
                    .filter_map(|x| {
                        let id = x.get("voice_id")?.as_str()?.to_string();
                        let name = x.get("name")?.as_str()?.to_string();
                        let labels = x.get("labels");
                        let gender = labels.and_then(|l| l.get("gender")).and_then(Value::as_str).and_then(|g| match g {
                            "female" => Some('f'),
                            "male" => Some('m'),
                            _ => None,
                        });
                        let style = labels.and_then(|l| l.get("descriptive").or_else(|| l.get("description")).or_else(|| l.get("use_case"))).and_then(Value::as_str).map(String::from);
                        Some(VoiceInfo { id, name: name.split(" - ").next().unwrap_or(&name).to_string(), gender, style })
                    })
                    .collect();
                if out.is_empty() {
                    out = eleven_premade(false);
                }
                Ok(out)
            }
            _ => bail!("BAD_TTS"),
        }
    }

    async fn replicate_eleven(&self) -> Result<String> {
        let c = self.rep()?;
        for m in ["elevenlabs/v4", "elevenlabs/eleven-v4", "elevenlabs/v3"] {
            if c.schema(m).await.is_ok() {
                return Ok(m.to_string());
            }
        }
        bail!("MODEL_NOT_FOUND:replicate:elevenlabs")
    }

    /// Matnni ovozga aylantiradi, natija faylini `dest` ga yozadi (format: xizmat bergan; keyin ffmpeg o'qiydi).
    pub async fn tts(&self, engine: &str, text: &str, voice: &str, lang: &str, dest: &Path) -> Result<()> {
        self.check()?;
        match engine {
            "replicate:gemini" => models::tts(self.rep()?, crate::config::MODEL_TTS, text, voice, lang, dest).await,
            "replicate:eleven" => {
                let m = self.replicate_eleven().await?;
                models::tts(self.rep()?, &m, text, voice, lang, dest).await
            }
            "google:gemini" => self.google_tts(text, voice, lang, dest).await,
            "elevenlabs:v4" => self.eleven_tts(text, voice, lang, dest).await,
            "fal:eleven" => {
                // til kodi yuborilmaydi: ElevenLabs tilni matndan aniqlaydi ("uz" rad etilishi mumkin)
                let _ = lang;
                let input = json!({"text": text, "voice": voice});
                let mut last = None;
                let mut out = None;
                for ep in ["fal-ai/elevenlabs/tts/eleven-v4", "fal-ai/elevenlabs/tts/eleven-v3"] {
                    match self.fal_run(ep, input.clone()).await {
                        Ok(v) => {
                            out = Some(v);
                            break;
                        }
                        Err(e) if matches!(net::http_code(&e), Some(404) | Some(405)) => last = Some(e),
                        Err(e) => return Err(e),
                    }
                }
                let out = out.ok_or_else(|| last.unwrap_or_else(|| anyhow!("fal: TTS modeli topilmadi")))?;
                let url = replicate::first_url(&out).ok_or_else(|| anyhow!("fal TTS: audio URL yo'q: {}", out.to_string().chars().take(200).collect::<String>()))?;
                self.note(&format!("TTS fal ({voice}): {} belgi → audio", text.chars().count()));
                self.download(&url, dest).await
            }
            _ => bail!("BAD_TTS"),
        }
    }

    async fn google_tts(&self, text: &str, voice: &str, lang: &str, dest: &Path) -> Result<()> {
        let key = self.key("google")?.to_string();
        let ids = self.provider_models("google").await.unwrap_or_default();
        let model = pick_tts_model(&ids).unwrap_or_else(|| "gemini-2.5-flash-preview-tts".into());
        let url = format!("{}/models/{model}:generateContent", Self::google_base());
        let mut body = json!({
            "contents": [{"parts": [{"text": text}]}],
            "generationConfig": {"responseModalities": ["AUDIO"], "speechConfig": {
                "voiceConfig": {"prebuiltVoiceConfig": {"voiceName": voice}},
                "languageCode": langs::get(lang).map(|l| l.bcp47).unwrap_or(lang)}},
        });
        let v = match net::send_json(&self.log, "google", || self.http.post(&url).header("x-goog-api-key", &key).json(&body)).await {
            Err(e) if net::http_code(&e) == Some(400) && e.to_string().to_lowercase().contains("language") => {
                body["generationConfig"]["speechConfig"].as_object_mut().unwrap().remove("languageCode");
                net::send_json(&self.log, "google", || self.http.post(&url).header("x-goog-api-key", &key).json(&body)).await?
            }
            r => r?,
        };
        let part = v
            .pointer("/candidates/0/content/parts")
            .and_then(Value::as_array)
            .and_then(|a| a.iter().find(|p| p.get("inlineData").is_some()))
            .and_then(|p| p.get("inlineData"))
            .ok_or_else(|| anyhow!("google TTS: audio yo'q ({})", v.pointer("/candidates/0/finishReason").map(|x| x.to_string()).unwrap_or_default()))?;
        let data = net::b64_decode(part.get("data").and_then(Value::as_str).unwrap_or(""))?;
        let mime = part.get("mimeType").and_then(Value::as_str).unwrap_or("audio/L16;rate=24000");
        self.note(&format!("TTS google {model} ({voice}): {} belgi → audio", text.chars().count()));
        if mime.contains("L16") || mime.contains("pcm") {
            let rate: u32 = Regex::new(r"rate=(\d+)").unwrap().captures(mime).and_then(|c| c[1].parse().ok()).unwrap_or(24000);
            write_pcm16_wav(dest, &data, rate)?;
        } else {
            std::fs::write(dest, data)?;
        }
        Ok(())
    }

    async fn eleven_tts(&self, text: &str, voice: &str, _lang: &str, dest: &Path) -> Result<()> {
        let url = format!("{}/v1/text-to-speech/{voice}?output_format=mp3_44100_128", Self::eleven_base());
        self.eleven_post(&url, |model| json!({"text": text, "model_id": model}), dest, &format!("TTS elevenlabs ({voice}): {} belgi", text.chars().count())).await
    }

    /// Dialog TTS: har bir gap o'z ovozida, tartib saqlanadi, bitta audio (ElevenLabs text-to-dialogue).
    pub async fn tts_dialogue(&self, lines: &[(String, String)], dest: &Path) -> Result<()> {
        self.check()?;
        let url = format!("{}/v1/text-to-dialogue?output_format=mp3_44100_128", Self::eleven_base());
        let inputs: Vec<Value> = lines.iter().map(|(t, v)| json!({"text": t, "voice_id": v})).collect();
        let chars: usize = lines.iter().map(|(t, _)| t.chars().count()).sum();
        self.eleven_post(&url, |model| json!({"model_id": model, "inputs": inputs}), dest, &format!("Dialog elevenlabs: {} gap, {chars} belgi", lines.len())).await
    }

    /// ElevenLabs'ga audio so'rov: til kodi YUBORILMAYDI (model o'zi aniqlaydi); eleven_v4 bo'lmasa eleven_v3.
    async fn eleven_post(&self, url: &str, body: impl Fn(&str) -> Value, dest: &Path, what: &str) -> Result<()> {
        let key = self.key("elevenlabs")?.to_string();
        let models = ["eleven_v4", "eleven_v3"];
        for (i, model) in models.iter().enumerate() {
            let b = body(model);
            match net::send(&self.log, "elevenlabs", || self.http.post(url).header("xi-api-key", &key).header("Accept", "audio/mpeg").json(&b)).await {
                Ok((bytes, _)) => {
                    self.note(&format!("{what} → audio ({model})"));
                    std::fs::write(dest, bytes)?;
                    return Ok(());
                }
                Err(e) if i + 1 < models.len() && matches!(net::http_code(&e), Some(400) | Some(404) | Some(422)) && e.to_string().to_lowercase().contains("model") => {
                    self.note(&format!("{model} mavjud emas, {} bilan qayta urinilmoqda", models[i + 1]));
                }
                Err(e) => return Err(e),
            }
        }
        unreachable!()
    }

    // ================================================================ kalitni tekshirish
    pub async fn verify_key(provider: &str, key: &str) -> Result<()> {
        let http = net::client();
        let log: Log = None;
        let k = key.to_string();
        match provider {
            "replicate" => {
                replicate::Client::new(key).account().await?;
            }
            "google" => {
                let url = format!("{}/models?pageSize=1", Self::google_base());
                net::send_json(&log, "google", || http.get(&url).header("x-goog-api-key", &k)).await?;
            }
            "deepseek" => {
                let url = format!("{}/models", Self::deepseek_base());
                net::send_json(&log, "deepseek", || http.get(&url).bearer_auth(&k)).await?;
            }
            "elevenlabs" => {
                let url = format!("{}/v1/user", Self::eleven_base());
                match net::send_json(&log, "elevenlabs", || http.get(&url).header("xi-api-key", &k)).await {
                    // cheklangan kalitda /user ruxsati bo'lmasligi mumkin — ovozlar ro'yxati bilan tekshiramiz
                    Err(e) if e.to_string().starts_with("KEY_INVALID") => {
                        let url2 = format!("{}/v1/voices", Self::eleven_base());
                        net::send_json(&log, "elevenlabs", || http.get(&url2).header("xi-api-key", &k)).await?;
                    }
                    r => {
                        r?;
                    }
                }
            }
            "fal" => {
                if !key.contains(':') || key.len() < 20 {
                    bail!("KEY_INVALID:fal");
                }
            }
            _ => bail!("BAD_PROVIDER"),
        }
        Ok(())
    }
}

/// Google ro'yxatidan TTS modeli: "flash" va "tts", "lite" emas, eng yangi versiya.
pub fn pick_tts_model(ids: &[String]) -> Option<String> {
    let mut c: Vec<&String> = ids.iter().filter(|i| i.contains("tts") && i.contains("flash") && !i.contains("lite")).collect();
    c.sort_by(|a, b| version_of(b).cmp(&version_of(a)).then(a.len().cmp(&b.len())));
    c.first().map(|s| s.to_string())
}

/// SRT javobidan so'zlar (ElevenLabs/Scribe formati yoki segmentlar).
fn words_result(v: &Value, note: impl Fn(&str)) -> Result<Transcript> {
    let words: Vec<Word> = models::parse_words(v);
    if words.is_empty() {
        note(&format!("SRT: so'z topilmadi. Javob boshi: {}", v.to_string().chars().take(300).collect::<String>()));
        bail!("SRT: so'zlar topilmadi");
    }
    let language = ["language_code", "language", "detected_language"].iter().find_map(|k| v.get(*k).and_then(Value::as_str).map(String::from));
    let speakers: std::collections::BTreeSet<_> = words.iter().filter_map(|w| w.speaker.clone()).collect();
    note(&format!("SRT: {} so'z, til: {}, gapiruvchilar: {}", words.len(), language.as_deref().unwrap_or("?"), speakers.len().max(1)));
    Ok(Transcript { words, language })
}

/// 16-bit PCM (little endian, mono) -> WAV.
pub fn write_pcm16_wav(dest: &Path, pcm: &[u8], rate: u32) -> Result<()> {
    let spec = hound::WavSpec { channels: 1, sample_rate: rate, bits_per_sample: 16, sample_format: hound::SampleFormat::Int };
    let mut w = hound::WavWriter::create(dest, spec)?;
    for c in pcm.chunks_exact(2) {
        w.write_sample(i16::from_le_bytes([c[0], c[1]]))?;
    }
    w.finalize()?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ids(v: &[&str]) -> Vec<String> {
        v.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn versions() {
        assert_eq!(version_of("anthropic/claude-sonnet-4.6"), (4, 6));
        assert_eq!(version_of("anthropic/claude-3.5-sonnet"), (3, 5));
        assert_eq!(version_of("gemini-3.1-pro-preview"), (3, 1));
        assert_eq!(version_of("openai/gpt-4o"), (4, 0));
        assert_eq!(version_of("claude-sonnet-4-20250514"), (4, 0));
        assert_eq!(version_of("qwen/qwen3-max"), (3, 0));
    }

    #[test]
    fn picks_newest_matching_model() {
        let or = ids(&[
            "google/gemini-2.5-pro", "google/gemini-3.1-pro-preview", "google/gemini-3-pro-image-preview", "google/gemini-3-flash-preview",
            "google/gemini-3.1-flash-lite-preview", "anthropic/claude-sonnet-4.5", "anthropic/claude-sonnet-5.5", "anthropic/claude-3.7-sonnet:thinking",
            "anthropic/claude-opus-4.6", "openai/gpt-5.2", "openai/gpt-5.2-pro", "openai/gpt-5-mini", "openai/gpt-4o", "openai/gpt-4o-mini",
            "openai/gpt-4o-audio-preview", "openai/gpt-5.2-codex", "deepseek/deepseek-v4-pro", "deepseek/deepseek-v4-flash", "deepseek/deepseek-r1",
            "x-ai/grok-4", "x-ai/grok-4-fast", "qwen/qwen3-max", "qwen/qwen3-vl-max", "meta/gemini-pro-fake",
        ]);
        let get = |id: &str| pick_model(&or, family(id).unwrap());
        assert_eq!(get("gemini-pro").unwrap(), "google/gemini-3.1-pro-preview");
        assert_eq!(get("gemini-flash").unwrap(), "google/gemini-3-flash-preview");
        assert_eq!(get("claude-sonnet").unwrap(), "anthropic/claude-sonnet-5.5");
        assert_eq!(get("claude-opus").unwrap(), "anthropic/claude-opus-4.6");
        assert_eq!(get("gpt").unwrap(), "openai/gpt-5.2");
        assert_eq!(get("gpt-mini").unwrap(), "openai/gpt-5-mini");
        assert_eq!(get("gpt-4o").unwrap(), "openai/gpt-4o");
        assert_eq!(get("deepseek-pro").unwrap(), "deepseek/deepseek-v4-pro");
        assert_eq!(get("deepseek-flash").unwrap(), "deepseek/deepseek-v4-flash");
        assert_eq!(get("grok").unwrap(), "x-ai/grok-4");
        assert_eq!(get("qwen-max").unwrap(), "qwen/qwen3-max");
        // Google o'z nomlari (egasi yo'q)
        let g = ids(&["gemini-2.5-pro", "gemini-3.1-pro-preview", "gemini-3-pro-preview", "gemini-3-flash-preview", "gemini-3.8-flash-tts", "gemini-3.8-flash-lite-tts", "gemini-2.5-flash-preview-tts"]);
        assert_eq!(pick_model(&g, family("gemini-pro").unwrap()).unwrap(), "gemini-3.1-pro-preview");
        assert_eq!(pick_tts_model(&g).unwrap(), "gemini-3.8-flash-tts");
        // DeepSeek: eski nomlar
        let d = ids(&["deepseek-chat", "deepseek-reasoner"]);
        assert_eq!(pick_model(&d, family("deepseek-pro").unwrap()).unwrap(), "deepseek-chat");
        // Replicate
        let r = ids(&["google/gemini-3.1-pro", "anthropic/claude-4.5-sonnet", "openai/gpt-5", "deepseek-ai/deepseek-v3.1"]);
        assert_eq!(pick_model(&r, family("claude-sonnet").unwrap()).unwrap(), "anthropic/claude-4.5-sonnet");
        assert_eq!(pick_model(&r, family("gemini-pro").unwrap()).unwrap(), "google/gemini-3.1-pro");
        assert!(pick_model(&r, family("grok").unwrap()).is_none());
    }

    #[test]
    fn cost_estimate_is_sane() {
        let f = family("gemini-pro").unwrap();
        let cost = (TOKENS_IN_PER_HOUR * f.price.0 + tokens_out_per_hour(f.thinking) * f.price.1) / 1e6;
        assert!(cost > 1.0 && cost < 2.5, "{cost}");
        let d = family("deepseek-flash").unwrap();
        assert!((TOKENS_IN_PER_HOUR * d.price.0 + tokens_out_per_hour(d.thinking) * d.price.1) / 1e6 < 0.1);
    }

    #[test]
    fn pcm_wav() {
        let dir = std::env::temp_dir().join(format!("dublix_pcm_{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let f = dir.join("a.wav");
        write_pcm16_wav(&f, &[0, 0, 255, 127, 0, 128], 24000).unwrap();
        let r = hound::WavReader::open(&f).unwrap();
        assert_eq!(r.spec().sample_rate, 24000);
        assert_eq!(r.len(), 3);
        let _ = std::fs::remove_dir_all(dir);
    }
}
