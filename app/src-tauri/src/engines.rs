//! Kompyuterdagi modellar (API kaliti yo'q):
//!   SRT:   Whisper large-v3 (whisper.cpp) + ixtiyoriy gapiruvchilarni ajratish (sherpa-onnx)
//!   TTS:   Edge TTS (internet orqali, bepul) · Chatterbox Multilingual (Dvigatel, ovozni klonlaydi)
//!   STS:   Chatterbox VC (Dvigatel) — tayyor ovozni gapiruvchining asl ovoziga o'tkazadi, uzunlik saqlanadi
use crate::{diarize, edge, langs, localmodels, models::Transcript, net::Log, whisper, worker::Worker};
use anyhow::{anyhow, bail, Result};
use serde::Serialize;
use serde_json::json;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

pub struct TtsEngine {
    pub id: &'static str,
    /// localmodels'dagi kerakli model
    pub model: &'static str,
}
pub static TTS_ENGINES: &[TtsEngine] = &[
    TtsEngine { id: "edge", model: "edge" },
    TtsEngine { id: "chatterbox", model: "chatterbox-multi" },
    TtsEngine { id: "silero", model: "silero" },
    TtsEngine { id: "kokoro", model: "kokoro" },
    // foydalanuvchi ovozni o'zi yasab yuklaydi (AI Studio, ElevenLabs sayti va h.k.)
    TtsEngine { id: "upload", model: "" },
];
pub static VC_ENGINES: &[(&str, &str)] = &[("none", ""), ("chatterbox-vc", "chatterbox-vc")];

/// Chatterbox Multilingual tillari (rasmiy ro'yxat)
pub const CHATTERBOX_LANGS: &[&str] = &["ar", "da", "de", "el", "en", "es", "fi", "fr", "he", "hi", "it", "ja", "ko", "ms", "nl", "no", "pl", "pt", "ru", "sv", "sw", "tr", "zh"];

/// Silero v5 MIT ("cis_base") ovozlari: (bizning til kodi, ovozlar). Ovoz nomi oldidagi prefiks — modeldagi til.
pub const SILERO_VOICES: &[(&str, &[&str])] = &[
    ("uz", &["uzb_saida"]),
    ("kk", &["kaz_zhadyra", "kaz_zhazira"]),
    ("ky", &["kir_nurgul"]),
    ("tg", &["tgk_onaoy", "tgk_safarhuja"]),
    ("az", &["aze_gamat"]),
    ("uk", &["ukr_igor", "ukr_roman"]),
    ("ka", &["kat_vika"]),
    ("hy", &["hye_zara"]),
    ("ru", &["ru_saida", "ru_zhazira", "ru_nurgul", "ru_onaoy", "ru_safarhuja", "ru_gamat", "ru_igor", "ru_roman", "ru_vika", "ru_zara",
             "ru_aigul", "ru_albina", "ru_alexandr", "ru_alfia", "ru_alfia2", "ru_bogdan", "ru_dmitriy", "ru_ekaterina", "ru_eduard",
             "ru_karina", "ru_kejilgan", "ru_kermen", "ru_marat", "ru_miyau", "ru_oksana", "ru_ramilia", "ru_sibday", "ru_zhadyra", "ru_zinaida"]),
];
/// Kokoro ovozlari: til -> ovoz nomi prefikslari (a = Amerika inglizchasi, b = Britaniya ...)
pub const KOKORO_LANGS: &[(&str, &[char])] = &[("en", &['a', 'b']), ("es", &['e']), ("fr", &['f']), ("hi", &['h']), ("it", &['i']), ("pt", &['p'])];
pub const KOKORO_VOICES: &[&str] = &["af_alloy", "af_aoede", "af_bella", "af_heart", "af_jessica", "af_kore", "af_nicole", "af_nova", "af_river",
    "af_sarah", "af_sky", "am_adam", "am_echo", "am_eric", "am_fenrir", "am_liam", "am_michael", "am_onyx", "am_puck", "am_santa", "bf_alice",
    "bf_emma", "bf_isabella", "bf_lily", "bm_daniel", "bm_fable", "bm_george", "bm_lewis", "ef_dora", "em_alex", "em_santa", "ff_siwis",
    "hf_alpha", "hf_beta", "hm_omega", "hm_psi", "if_sara", "im_nicola", "pf_dora", "pm_alex", "pm_santa"];

pub fn tts_supports(engine: &str, lang: &str) -> bool {
    match engine {
        // o'zbekcha — alohida o'zbekcha modeli bilan
        "chatterbox" => CHATTERBOX_LANGS.contains(&lang) || lang == "uz",
        "silero" => SILERO_VOICES.iter().any(|(l, _)| *l == lang),
        "kokoro" => KOKORO_LANGS.iter().any(|(l, _)| *l == lang),
        _ => true,
    }
}

/// TTS uchun kerakli model (Chatterbox o'zbekchada — o'zbekcha model)
pub fn tts_model(engine: &str, lang: &str) -> &'static str {
    match engine {
        "chatterbox" if lang == "uz" => "chatterbox-uz",
        _ => TTS_ENGINES.iter().find(|e| e.id == engine).map(|e| e.model).unwrap_or(""),
    }
}

#[derive(Clone, Debug, Serialize)]
pub struct VoiceInfo {
    pub id: String,
    pub name: String,
    pub gender: Option<char>,
    pub style: Option<String>,
}

#[derive(Clone)]
pub struct Engines {
    log: Log,
    cancel: Option<Arc<AtomicBool>>,
    worker: Worker,
    pub models_dir: PathBuf,
    pub res_dir: PathBuf,
}

static EDGE_VOICES: Mutex<Option<Vec<edge::Voice>>> = Mutex::new(None);

impl Engines {
    pub fn new(models_dir: PathBuf, res_dir: PathBuf) -> Self {
        let worker = Worker::new(localmodels::engine_dir(&models_dir), res_dir.join("worker").join("dublix_worker.py"));
        Self { log: None, cancel: None, worker, models_dir, res_dir }
    }

    pub fn with_log(mut self, f: impl Fn(&str) + Send + Sync + 'static) -> Self {
        self.log = Some(Arc::new(f));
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

    /// Kerakli modellar o'rnatilganmi; yo'q bo'lsa "MODEL_MISSING:<id>".
    pub fn require(&self, ids: &[&str]) -> Result<()> {
        for id in ids.iter().filter(|x| !x.is_empty()) {
            // "whisper" — SRT talabi: 3 variantdan istalgani yetadi
            let ok = if *id == "whisper" { whisper::model_ready(&self.models_dir) } else { localmodels::installed(&self.models_dir, id) };
            if !ok {
                bail!("MODEL_MISSING:{id}");
            }
        }
        Ok(())
    }

    pub async fn stop_worker(&self) {
        self.worker.stop().await;
    }

    // ================================================================ SRT
    /// Nutq -> so'zlar. `lang` ma'lum bo'lsa (qayta SRT'da dublyaj tili). `speakers`: Some(0) = gapiruvchilarni avtomatik ajratish.
    pub async fn transcribe(&self, audio: &Path, lang: Option<&str>, speakers: Option<u32>, progress: impl Fn(f32) + Send + Sync) -> Result<Transcript> {
        self.check()?;
        let mut t = whisper::transcribe(&self.models_dir, &self.res_dir, audio, lang, lang.is_none(), self.cancel.clone(), &progress, &self.log).await?;
        if let Some(n) = speakers {
            self.note("Gapiruvchilar ajratilmoqda (diarizatsiya)…");
            let turns = diarize::run(&self.models_dir, audio, n, self.cancel.clone()).await?;
            diarize::assign(&mut t.words, &turns);
            let set: std::collections::BTreeSet<_> = turns.iter().map(|x| x.speaker.clone()).collect();
            self.note(&format!("Gapiruvchilar: {}", set.len().max(1)));
        }
        Ok(t)
    }

    // ================================================================ ovozlar
    pub async fn edge_voices(&self) -> Result<Vec<edge::Voice>> {
        if let Some(v) = EDGE_VOICES.lock().unwrap().clone() {
            return Ok(v);
        }
        let cache = self.models_dir.join("edge_voices.json");
        match edge::voices().await {
            Ok(v) => {
                let _ = std::fs::create_dir_all(&self.models_dir);
                let _ = std::fs::write(&cache, serde_json::to_vec(&v)?);
                *EDGE_VOICES.lock().unwrap() = Some(v.clone());
                Ok(v)
            }
            // internet yo'q: oxirgi saqlangan ro'yxat
            Err(e) => std::fs::read(&cache).ok().and_then(|b| serde_json::from_slice(&b).ok()).ok_or(e),
        }
    }

    pub async fn voices(&self, engine: &str, lang: &str) -> Result<Vec<VoiceInfo>> {
        match engine {
            "edge" => {
                let l = langs::get(lang).ok_or_else(|| anyhow!("BAD_LANG"))?;
                let prefix = format!("{}-", l.bcp47.split('-').next().unwrap_or(lang));
                let alt = format!("{lang}-");
                let mut out: Vec<VoiceInfo> = self
                    .edge_voices()
                    .await?
                    .into_iter()
                    .filter(|v| v.locale.starts_with(&prefix) || v.locale.starts_with(&alt))
                    .map(|v| {
                        let short = v.short_name.rsplit('-').next().unwrap_or(&v.short_name).trim_end_matches("Neural").to_string();
                        VoiceInfo {
                            gender: match v.gender.as_str() { "Female" => Some('f'), "Male" => Some('m'), _ => None },
                            style: Some(v.locale.clone()),
                            name: short,
                            id: v.short_name,
                        }
                    })
                    .collect();
                out.sort_by(|a, b| a.style.cmp(&b.style).then(a.name.cmp(&b.name)));
                Ok(out)
            }
            "chatterbox" => Ok(vec![
                VoiceInfo { id: "clone".into(), name: "clone".into(), gender: None, style: None },
                VoiceInfo { id: "default".into(), name: "default".into(), gender: None, style: None },
            ]),
            "silero" => Ok(SILERO_VOICES
                .iter()
                .find(|(l, _)| *l == lang)
                .map(|(_, v)| v.iter().map(|id| VoiceInfo { id: id.to_string(), name: silero_name(id), gender: silero_gender(id), style: None }).collect())
                .unwrap_or_default()),
            "kokoro" => {
                let pre = KOKORO_LANGS.iter().find(|(l, _)| *l == lang).map(|(_, p)| *p).unwrap_or(&[]);
                Ok(KOKORO_VOICES
                    .iter()
                    .filter(|v| v.chars().next().map(|c| pre.contains(&c)).unwrap_or(false))
                    .map(|v| {
                        let mut ch = v.chars();
                        let (region, g) = (ch.next().unwrap_or('a'), ch.next().unwrap_or('f'));
                        let name = v.split('_').nth(1).unwrap_or(v);
                        let name = name[..1].to_uppercase() + &name[1..];
                        VoiceInfo {
                            id: v.to_string(),
                            name,
                            gender: Some(if g == 'm' { 'm' } else { 'f' }),
                            style: (lang == "en").then(|| if region == 'b' { "en-GB".to_string() } else { "en-US".to_string() }),
                        }
                    })
                    .collect())
            }
            _ => bail!("BAD_TTS"),
        }
    }

    // ================================================================ TTS
    /// Matn -> audio fayl (`dest`). `reference` — klon uchun gapiruvchining toza ovozi.
    pub async fn tts(&self, engine: &str, text: &str, voice: &str, lang: &str, reference: Option<&Path>, dest: &Path) -> Result<()> {
        self.check()?;
        match engine {
            "edge" => {
                match edge::synthesize(text, voice, dest).await {
                    Ok(()) => {
                        self.note(&format!("TTS Edge ({voice}): {} belgi", text.chars().count()));
                        Ok(())
                    }
                    // Microsoft protokolni o'zgartirsa: Dvigateldagi edge-tts (yangilanadigan) bilan urinib ko'ramiz
                    Err(e) if localmodels::installed(&self.models_dir, "engine") && !e.to_string().starts_with("EDGE_OFFLINE") => {
                        self.note(&format!("Edge TTS: {e}; Dvigatel orqali qayta urinilmoqda"));
                        self.worker
                            .call(json!({"cmd": "edge", "text": text, "voice": voice, "out": dest}), self.cancel.clone(), |_, _| {})
                            .await
                            .map(|_| ())
                    }
                    Err(e) => Err(e),
                }
            }
            "chatterbox" => {
                if !tts_supports("chatterbox", lang) {
                    bail!("LANG_NOT_SUPPORTED:{lang}");
                }
                let model = tts_model("chatterbox", lang);
                self.require(&["engine", model])?;
                let r = if voice == "clone" { reference } else { None };
                let out = dest.with_extension("wav");
                let n = text.chars().count();
                let req = if model == "chatterbox-uz" {
                    json!({"cmd": "tts_uz", "text": text, "ref": r, "out": out, "model_dir": localmodels::model_dir(&self.models_dir, model)})
                } else {
                    json!({"cmd": "tts", "text": text, "lang": lang, "ref": r, "out": out})
                };
                self.worker.call(req, self.cancel.clone(), |_, _| {}).await?;
                if out != dest {
                    std::fs::rename(&out, dest)?;
                }
                self.note(&format!("TTS Chatterbox ({}): {n} belgi", if r.is_some() { "klon" } else { "standart" }));
                Ok(())
            }
            "silero" => {
                if !tts_supports("silero", lang) {
                    bail!("LANG_NOT_SUPPORTED:{lang}");
                }
                self.require(&["engine", "silero"])?;
                let out = dest.with_extension("wav");
                let path = localmodels::silero_path(&self.models_dir);
                self.worker
                    .call(json!({"cmd": "silero", "text": text, "voice": voice, "model": path, "out": out}), self.cancel.clone(), |_, _| {})
                    .await?;
                if out != dest {
                    std::fs::rename(&out, dest)?;
                }
                self.note(&format!("TTS Silero ({voice}): {} belgi", text.chars().count()));
                Ok(())
            }
            "kokoro" => {
                if !tts_supports("kokoro", lang) {
                    bail!("LANG_NOT_SUPPORTED:{lang}");
                }
                self.require(&["engine", "kokoro"])?;
                let out = dest.with_extension("wav");
                let dir = localmodels::model_dir(&self.models_dir, "kokoro");
                self.worker
                    .call(json!({"cmd": "kokoro", "text": text, "voice": voice, "model_dir": dir, "out": out}), self.cancel.clone(), |_, _| {})
                    .await?;
                if out != dest {
                    std::fs::rename(&out, dest)?;
                }
                self.note(&format!("TTS Kokoro ({voice}): {} belgi", text.chars().count()));
                Ok(())
            }
            _ => bail!("BAD_TTS"),
        }
    }

    // ================================================================ STS (ovozni o'zgartirish)
    pub async fn vc(&self, engine: &str, src: &Path, reference: &Path, dest: &Path) -> Result<()> {
        self.check()?;
        match engine {
            "chatterbox-vc" => {
                self.require(&["engine", "chatterbox-vc"])?;
                // Edge mp3 beradi — Python tomonida format muammosi bo'lmasin, doim WAV
                let wav = if src.extension().and_then(|e| e.to_str()) == Some("wav") {
                    src.to_path_buf()
                } else {
                    let w = src.with_extension("vcin.wav");
                    crate::media::to_mono_wav(src, &w).await?;
                    w
                };
                let r = self
                    .worker
                    .call(json!({"cmd": "vc", "model": "chatterbox-vc", "src": wav, "ref": reference, "out": dest}), self.cancel.clone(), |_, _| {})
                    .await;
                if wav != src {
                    let _ = std::fs::remove_file(&wav);
                }
                r?;
                self.note("STS (Chatterbox VC): ovoz asl gapiruvchiga o'tkazildi");
                Ok(())
            }
            _ => bail!("BAD_VC"),
        }
    }

    /// Tezlik o'lchash uchun Dvigatel modeli.
    pub async fn bench_engine(&self, model: &str, sample: &Path, out: &Path) -> Result<(f64, String)> {
        let md = &self.models_dir;
        let v = self
            .worker
            .call(json!({"cmd": "bench", "model": model, "sample": sample, "out": out,
                         "model_dir": localmodels::model_dir(md, model), "model_path": localmodels::silero_path(md)}), self.cancel.clone(), |_, _| {})
            .await?;
        Ok((v.get("rtf").and_then(|x| x.as_f64()).unwrap_or(0.0), v.get("device").and_then(|x| x.as_str()).unwrap_or("cpu").to_string()))
    }
}

/// "kaz_zhazira" -> "Zhazira"
fn silero_name(id: &str) -> String {
    let n = id.split('_').nth(1).unwrap_or(id);
    n[..1].to_uppercase() + &n[1..]
}
fn silero_gender(id: &str) -> Option<char> {
    const MALE: &[&str] = &["safarhuja", "gamat", "igor", "roman", "alexandr", "bogdan", "dmitriy", "eduard", "marat", "sibday"];
    let n = id.split('_').nth(1).unwrap_or(id);
    Some(if MALE.contains(&n) { 'm' } else { 'f' })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn chatterbox_language_support() {
        assert!(tts_supports("chatterbox", "ru"));
        assert!(tts_supports("chatterbox", "tr"));
        assert!(tts_supports("chatterbox", "uz"));
        assert_eq!(tts_model("chatterbox", "uz"), "chatterbox-uz");
        assert_eq!(tts_model("chatterbox", "ru"), "chatterbox-multi");
        assert!(tts_supports("silero", "kk") && tts_supports("silero", "uz") && !tts_supports("silero", "en"));
        assert!(tts_supports("kokoro", "fr") && !tts_supports("kokoro", "uz"));
        assert!(tts_supports("edge", "uz"));
    }

    #[test]
    fn require_reports_missing_model() {
        let dir = std::env::temp_dir().join(format!("dublix_eng_{}", std::process::id()));
        let e = Engines::new(dir.clone(), dir);
        assert!(e.require(&["edge", ""]).is_ok());
        assert_eq!(e.require(&["whisper"]).unwrap_err().to_string(), "MODEL_MISSING:whisper");
    }
}
