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

/// Nima kutilyapti: "voices" (gapiruvchilarga ovoz), "translation" (tarjima) yoki "audio" (foydalanuvchi ovoz yuklaydi).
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
    /// Klon/STS uchun toza ovoz namunasi (fon ajratilgan, ~12 s)
    #[serde(default)]
    pub reference: Option<String>,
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
    /// "simple" (Oddiy dublyaj). Eski versiyalar: "auto" | "manual" | "pro"
    #[serde(default = "auto_mode")]
    pub mode: String,
    /// speaker -> ovoz (Edge: ovoz nomi; Chatterbox: "clone" yoki "default")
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
    /// SRT: "local" (Whisper). Eski versiyalarda bulut xizmatlari ham bo'lgan.
    #[serde(default = "old_stt")]
    pub stt: String,
    /// Tarjima: "manual" (foydalanuvchi prompt bilan ChatGPT/Gemini/DeepSeek/Claude'da qiladi)
    #[serde(default = "old_translator")]
    pub translator: String,
    /// TTS: "edge" | "chatterbox" | "upload" (eski: bulut xizmatlari)
    #[serde(default = "old_tts")]
    pub tts: String,
    /// Gapiruvchilarni ajratish (har biriga alohida ovoz)
    #[serde(default)]
    pub diarize: bool,
    /// Gapiruvchilar soni: 0 = avtomatik
    #[serde(default)]
    pub speakers_n: u32,
    /// STS (ovozni asl gapiruvchiga o'tkazish): "none" | "seed-vc"
    #[serde(default = "no_vc")]
    pub vc: String,
    /// Qo'lda audio (upload), klonsiz: har bir gapiruvchiga alohida audio fayl (matn va namuna ham alohida)
    #[serde(default)]
    pub upload_split: bool,
}

fn no_vc() -> String {
    "none".into()
}

impl Project {
    /// v0.4.5: Chatterbox VC → Seed-VC; Silero olib tashlandi → Edge (ovozlar qaytadan tanlanadi)
    pub fn migrate(&mut self) {
        self.vc = crate::engines::vc_id(&self.vc).to_string();
        if self.tts == "silero" {
            self.tts = "edge".into();
            self.voices.clear();
        }
    }
    /// Eski (bulut) versiyada yaratilgan va endi davom ettirib bo'lmaydigan loyiha
    pub fn is_legacy(&self) -> bool {
        self.stt != "local" || !["edge", "gapiring", "chatterbox", "kokoro", "upload"].contains(&self.tts.as_str())
    }
    /// Qo'lda audio har bir gapiruvchi uchun alohida faylmi (klon bo'lsa — bitta fayl, ilova o'zi klonlaydi)
    pub fn upload_per_speaker(&self) -> bool {
        self.tts == "upload" && self.vc == "none" && self.diarize && self.upload_split
    }
    /// Klon yoki STS uchun gapiruvchilarning toza ovozi kerakmi
    pub fn needs_reference(&self) -> bool {
        self.vc != "none" || (self.tts == "chatterbox" && self.voices.values().any(|v| v == "clone"))
    }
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
    let mut p: Project = serde_json::from_slice(&std::fs::read(dir(base, id).join("project.json"))?)?;
    p.migrate();
    Ok(p)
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
