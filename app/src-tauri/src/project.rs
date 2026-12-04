//! Loyiha ma'lumotlari (diskda project.json).
use anyhow::Result;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "snake_case")]
pub enum Status {
    Draft,
    Queued,
    Running,
    Done,
    Error,
    Canceled,
    /// Foydalanuvchidan nimadir kutilmoqda (qo'lda tarjima/audio yoki speaker ovozlari)
    Waiting,
}

/// Nima kutilyapti: "voices" (Pro: speakerlarga ovoz), "translation" yoki "audio" (Qo'lda rejim).
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Waiting {
    pub kind: String,
    pub part: Option<usize>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Speaker {
    pub id: String,
    /// Asl videodan bitta gapi (tinglash uchun)
    pub sample: Option<String>,
    pub lines: usize,
    pub seconds: f32,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Part {
    pub index: usize,
    pub start_ms: i64,
    pub end_ms: i64,
    pub status: Status,
    pub output: Option<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Project {
    pub id: String,
    pub name: String,
    pub created_at: i64,
    pub source_kind: String, // "file" | "url"
    pub source: String,
    pub media_path: Option<String>,
    pub target_lang: String,
    pub voice: String,
    /// Fon ovozi (musiqa, effektlar) saqlansinmi. Yo'q bo'lsa — faqat dublyaj ovozi, vokal ajratish o'tkazib yuboriladi.
    #[serde(default = "yes")]
    pub keep_background: bool,
    /// "auto" | "manual" | "pro"
    #[serde(default = "auto_mode")]
    pub mode: String,
    /// Pro: speaker -> ovoz
    #[serde(default)]
    pub voices: std::collections::BTreeMap<String, String>,
    #[serde(default)]
    pub speakers: Vec<Speaker>,
    #[serde(default)]
    pub waiting: Option<Waiting>,
    pub source_lang: Option<String>,
    pub duration_ms: i64,
    pub status: Status,
    pub stage: String,
    pub progress: f32,
    pub error: Option<String>,
    pub parts: Vec<Part>,
    pub output: Option<String>,
    /// SRT: "local" (Whisper, kompyuterda) | "elevenlabs" | "fal" | "replicate"
    #[serde(default = "old_stt")]
    pub stt: String,
    /// Tarjima: "<xizmat>:<model oilasi>" (masalan "google:gemini-pro") yoki "manual" (foydalanuvchi o'zi)
    #[serde(default = "old_translator")]
    pub translator: String,
    /// TTS: "google:gemini" | "elevenlabs:v4" | "fal:eleven" | "replicate:eleven" | "replicate:gemini"
    #[serde(default = "old_tts")]
    pub tts: String,
}

// eski versiyadagi loyihalar (hammasi Replicate orqali edi)
fn old_stt() -> String {
    "replicate".into()
}
fn old_translator() -> String {
    "replicate:gemini-pro".into()
}
fn old_tts() -> String {
    "replicate:gemini".into()
}

fn yes() -> bool {
    true
}

fn auto_mode() -> String {
    "auto".into()
}

pub fn root(base: &Path) -> PathBuf {
    base.join("projects")
}

pub fn dir(base: &Path, id: &str) -> PathBuf {
    root(base).join(id)
}

pub fn load(base: &Path, id: &str) -> Result<Project> {
    Ok(serde_json::from_slice(&std::fs::read(dir(base, id).join("project.json"))?)?)
}

pub fn save(base: &Path, p: &Project) -> Result<()> {
    let d = dir(base, &p.id);
    std::fs::create_dir_all(&d)?;
    let tmp = d.join("project.json.tmp");
    std::fs::write(&tmp, serde_json::to_vec_pretty(p)?)?;
    std::fs::rename(tmp, d.join("project.json"))?;
    Ok(())
}

pub fn list(base: &Path) -> Vec<Project> {
    let mut v: Vec<Project> = std::fs::read_dir(root(base))
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|e| load(base, e.file_name().to_str()?).ok())
        .collect();
    v.sort_by(|a, b| b.created_at.cmp(&a.created_at));
    v
}
