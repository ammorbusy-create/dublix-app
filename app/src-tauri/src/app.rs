//! Tauri buyruqlari (interfeys shu yerga murojaat qiladi).
use crate::{
    auth::{self, Secrets},
    config,
    engines::{self, Engines},
    langs, manual, media,
    pipeline::{self, Ctx},
    project::{self, Project, Status},
    whisper,
};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use tauri::{AppHandle, Emitter, Manager, State};
use tauri_plugin_dialog::DialogExt;
use tauri_plugin_opener::OpenerExt;

pub struct AppState {
    pub base: PathBuf,
    pub secrets: Secrets,
    pub running: Mutex<Option<(String, Arc<AtomicBool>)>>,
}

type R<T> = Result<T, String>;

/// Akkaunt nomidan xavfsiz papka nomi.
fn safe_user(u: &str) -> String {
    let s: String = u.trim().to_lowercase().chars().filter(|c| c.is_ascii_alphanumeric() || *c == '_').collect();
    if s.is_empty() { "user".into() } else { s }
}

/// Joriy akkauntning papkasi: har bir akkauntning loyihalari alohida.
fn user_base(st: &AppState) -> R<PathBuf> {
    let u = st.secrets.get("username").filter(|u| !u.is_empty()).ok_or("SESSION_EXPIRED")?;
    let d = st.base.join("users").join(safe_user(&u));
    std::fs::create_dir_all(d.join("projects")).map_err(e)?;
    Ok(d)
}

/// Eski versiyadan o'tish: umumiy loyihalar va kalit birinchi kirgan akkauntga o'tkaziladi.
fn migrate_legacy(st: &AppState, username: &str) {
    let users = st.base.join("users");
    let first = !users.exists() || std::fs::read_dir(&users).map(|mut d| d.next().is_none()).unwrap_or(true);
    let dest = users.join(safe_user(username));
    let _ = std::fs::create_dir_all(&dest);
    let legacy = st.base.join("projects");
    if first && legacy.exists() && !dest.join("projects").exists() {
        let _ = std::fs::rename(&legacy, dest.join("projects"));
    }
    if let Some(k) = st.secrets.get("replicate") {
        if st.secrets.get(&format!("replicate:{}", safe_user(username))).is_none() {
            st.secrets.set(&format!("replicate:{}", safe_user(username)), &k);
        }
        st.secrets.delete("replicate");
    }
}

fn e<E: std::fmt::Display>(x: E) -> String {
    x.to_string()
}

/// Kalit nomi xavfsiz omborda: Replicate — eski nom ("replicate:<akk>"), boshqalar "key:<xizmat>:<akk>".
fn key_name_for(st: &AppState, provider: &str) -> R<String> {
    let u = st.secrets.get("username").filter(|u| !u.is_empty()).ok_or("SESSION_EXPIRED")?;
    Ok(if provider == "replicate" { format!("replicate:{}", safe_user(&u)) } else { format!("key:{provider}:{}", safe_user(&u)) })
}

#[cfg(test)]
fn key_name(st: &AppState) -> R<String> {
    key_name_for(st, "replicate")
}

#[cfg(test)]
fn key(st: &AppState) -> R<String> {
    st.secrets.get(&key_name(st)?).filter(|k| !k.is_empty()).ok_or_else(|| "NO_REPLICATE_KEY".to_string())
}

/// Joriy akkauntning barcha xizmat kalitlari.
fn keys(st: &AppState) -> R<HashMap<String, String>> {
    let mut m = HashMap::new();
    for p in engines::PROVIDERS {
        if let Some(k) = st.secrets.get(&key_name_for(st, p)?).filter(|k| !k.is_empty()) {
            m.insert(p.to_string(), k);
        }
    }
    Ok(m)
}

fn models_dir(st: &AppState) -> PathBuf {
    st.base.join("models")
}

fn res_dir(app: &AppHandle) -> R<PathBuf> {
    Ok(app.path().resource_dir().map_err(e)?.join("resources"))
}

fn engines_for(app: &AppHandle, st: &AppState) -> R<Engines> {
    Ok(Engines::new(keys(st)?, models_dir(st), res_dir(app).unwrap_or_default()))
}

// ------------------------------------------------------------ akkaunt
#[tauri::command]
pub async fn auth_status(st: State<'_, AppState>) -> R<Value> {
    let Some(token) = st.secrets.get("session") else { return Ok(json!({"logged_in": false})) };
    match auth::check(&token, &auth::device_id(&st.base)).await {
        Ok(s) => {
            st.secrets.set("last_check", &json!({"at": chrono_now(), "sub": s}).to_string());
            Ok(json!({"logged_in": true, "sub": s}))
        }
        Err(err) if err.to_string() == "SESSION_EXPIRED" => {
            st.secrets.delete("session");
            Ok(json!({"logged_in": false}))
        }
        Err(err) => Ok(json!({"logged_in": true, "offline": err.to_string() == "OFFLINE", "error": err.to_string(),
                              "username": st.secrets.get("username")})),
    }
}

#[tauri::command]
pub async fn login(st: State<'_, AppState>, username: String, password: String) -> R<Value> {
    let dev = auth::device_id(&st.base);
    let (token, sub) = auth::login(username.trim(), &password, &dev).await.map_err(e)?;
    st.secrets.set("session", &token);
    st.secrets.set("last_check", &json!({"at": chrono_now(), "sub": sub}).to_string());
    let u = sub.username.clone().unwrap_or_else(|| username.trim().to_string());
    st.secrets.set("username", &u);
    migrate_legacy(&st, &u);
    recover(&user_base(&st)?);
    Ok(json!({"logged_in": true, "sub": sub}))
}

#[tauri::command]
pub async fn logout(st: State<'_, AppState>) -> R<()> {
    if let Some((_, c)) = st.running.lock().unwrap().as_ref() {
        c.store(true, Ordering::Relaxed);
    }
    if let Some(t) = st.secrets.get("session") {
        auth::logout(&t).await;
    }
    st.secrets.delete("session");
    st.secrets.delete("username");
    st.secrets.delete("last_check");
    Ok(())
}

#[tauri::command]
pub fn app_info() -> Value {
    json!({"bot_url": config::BOT_URL, "version": env!("CARGO_PKG_VERSION")})
}

// ------------------------------------------------------------ xizmat kalitlari
/// Qaysi xizmatlarga kalit kiritilgan (qiymatlar qaytarilmaydi).
#[tauri::command]
pub fn provider_keys(st: State<'_, AppState>) -> R<Value> {
    let k = keys(&st)?;
    Ok(json!(engines::PROVIDERS.iter().map(|p| json!({"id": p, "has_key": k.contains_key(*p)})).collect::<Vec<_>>()))
}

#[tauri::command]
pub async fn set_provider_key(st: State<'_, AppState>, provider: String, value: String) -> R<()> {
    if !engines::PROVIDERS.contains(&provider.as_str()) {
        return Err("BAD_PROVIDER".into());
    }
    let v = value.trim().to_string();
    if v.len() < 10 {
        return Err(format!("KEY_INVALID:{provider}"));
    }
    Engines::verify_key(&provider, &v).await.map_err(|x| {
        let s = x.to_string();
        if s.starts_with("KEY_INVALID") || s.starts_with("NO_CREDIT") || s.contains("REPLICATE_KEY_INVALID") {
            if s.contains("REPLICATE_KEY_INVALID") { format!("KEY_INVALID:{provider}") } else { s.split(':').take(2).collect::<Vec<_>>().join(":") }
        } else {
            format!("NETWORK: {s}")
        }
    })?;
    st.secrets.set(&key_name_for(&st, &provider)?, &v);
    Ok(())
}

#[tauri::command]
pub fn remove_provider_key(st: State<'_, AppState>, provider: String) -> R<()> {
    st.secrets.delete(&key_name_for(&st, &provider)?);
    Ok(())
}

/// Har bir bosqich variantlari: SRT, tarjima modellari (≈ narx / 1 soat), TTS.
#[tauri::command]
pub async fn catalog(app: AppHandle, st: State<'_, AppState>) -> R<Value> {
    let eng = engines_for(&app, &st)?;
    let mut c = eng.catalog().await;
    c["whisper"] = json!({"ready": whisper::model_ready(&models_dir(&st)), "size_mb": 1080});
    Ok(c)
}

// ------------------------------------------------------------ lokal Whisper modeli
#[tauri::command]
pub fn whisper_status(st: State<'_, AppState>) -> Value {
    json!({"ready": whisper::model_ready(&models_dir(&st)), "downloading": st.running.lock().unwrap().as_ref().map(|r| r.0 == "__whisper__").unwrap_or(false)})
}

/// Modelni yuklab olish (taxminan 1 GB). Jarayon "whisper" hodisasi bilan ko'rsatiladi.
#[tauri::command]
pub async fn download_whisper(app: AppHandle, st: State<'_, AppState>) -> R<()> {
    let cancel = Arc::new(AtomicBool::new(false));
    {
        let mut r = st.running.lock().unwrap();
        if r.is_some() {
            return Err("BUSY".into());
        }
        *r = Some(("__whisper__".into(), cancel.clone()));
    }
    let dir = models_dir(&st);
    let a = app.clone();
    let res = whisper::download_model(&dir, cancel, move |d, t| {
        let _ = a.emit("whisper", json!({"done": d, "total": t}));
    })
    .await;
    *st.running.lock().unwrap() = None;
    res.map_err(|x| pipeline::friendly_error(&x))?;
    let _ = app.emit("whisper", json!({"ready": true}));
    Ok(())
}

#[tauri::command]
pub fn cancel_whisper(st: State<'_, AppState>) {
    if let Some((rid, c)) = st.running.lock().unwrap().as_ref() {
        if rid == "__whisper__" {
            c.store(true, Ordering::Relaxed);
        }
    }
}

// ------------------------------------------------------------ tillar va ovozlar
#[tauri::command]
pub fn list_langs() -> Value {
    json!(langs::LANGS.iter().map(|l| json!({"code": l.code, "name": l.native, "english": l.english})).collect::<Vec<_>>())
}

/// Tanlangan TTS modelining ovozlari.
#[tauri::command]
pub async fn list_voices(app: AppHandle, st: State<'_, AppState>, engine: String) -> R<Value> {
    let eng = engines_for(&app, &st)?;
    let v = eng.voices(&engine).await.map_err(|x| pipeline::friendly_error(&x))?;
    Ok(json!(v))
}

/// Ovoz namunasi: bir marta yaratiladi va diskda saqlanadi (qayta pul sarflanmaydi).
#[tauri::command]
pub async fn preview_voice(app: AppHandle, st: State<'_, AppState>, engine: String, voice: String, lang: String) -> R<String> {
    let clean = |x: &str| x.chars().filter(|c| c.is_ascii_alphanumeric()).collect::<String>();
    let (safe, eng_tag, lang_tag) = (clean(&voice), clean(&engine), clean(&lang));
    let dir = st.base.join("voices");
    std::fs::create_dir_all(&dir).map_err(e)?;
    let mp3 = dir.join(format!("{eng_tag}_{safe}_{lang_tag}.mp3"));
    if mp3.exists() {
        return Ok(mp3.to_string_lossy().into());
    }
    let eng = engines_for(&app, &st)?;
    let raw = dir.join(format!("{eng_tag}_{safe}_{lang_tag}.audio"));
    eng.tts(&engine, langs::sample_sentence(&lang), &voice, &lang, &raw).await.map_err(|x| pipeline::friendly_error(&x))?;
    media::ffmpeg(&["-i", raw.to_str().unwrap_or(""), "-c:a", "libmp3lame", "-b:a", "128k", mp3.to_str().unwrap_or("")])
        .await
        .map_err(e)?;
    let _ = std::fs::remove_file(raw);
    Ok(mp3.to_string_lossy().into())
}

// ------------------------------------------------------------ loyihalar
#[tauri::command]
pub fn list_projects(st: State<'_, AppState>) -> Vec<Project> {
    user_base(&st).map(|b| project::list(&b)).unwrap_or_default()
}

#[tauri::command]
pub fn get_project(st: State<'_, AppState>, id: String) -> R<Project> {
    let ub = user_base(&st)?;
    project::load(&ub, &id).map_err(e)
}

#[tauri::command]
pub fn create_project(st: State<'_, AppState>, name: String, source_kind: String, source: String,
                      target_lang: String, voice: Option<String>, keep_background: Option<bool>,
                      mode: Option<String>, stt: Option<String>, translator: Option<String>,
                      tts: Option<String>) -> R<Project> {
    let ub = user_base(&st)?;
    if langs::get(&target_lang).is_none() {
        return Err("BAD_LANG".into());
    }
    let mode = mode.unwrap_or_else(|| "auto".into());
    if !["auto", "manual", "pro"].contains(&mode.as_str()) {
        return Err("BAD_MODE".into());
    }
    let voice = voice.unwrap_or_default();
    let stt = stt.unwrap_or_else(|| "local".into());
    if !engines::STT_ENGINES.iter().any(|x| x.id == stt) {
        return Err("BAD_STT".into());
    }
    if mode == "pro" && stt == "local" {
        return Err("PRO_NEEDS_CLOUD_STT".into());
    }
    let translator = translator.unwrap_or_else(|| "manual".into());
    if translator != "manual" && engines::provider_of(&translator).is_none() {
        return Err("BAD_TRANSLATOR".into());
    }
    let tts = tts.unwrap_or_else(|| "google:gemini".into());
    if !engines::TTS_ENGINES.iter().any(|x| x.id == tts) {
        return Err("BAD_TTS".into());
    }
    let source = source.trim().to_string();
    if source_kind == "url" && !(source.starts_with("http://") || source.starts_with("https://")) {
        return Err("BAD_URL".into());
    }
    if source_kind == "file" && !std::path::Path::new(&source).exists() {
        return Err("FILE_NOT_FOUND".into());
    }
    let id = format!("{}-{}", chrono_now(), &uuid::Uuid::new_v4().to_string()[..6]);
    let name = if name.trim().is_empty() {
        if source_kind == "file" {
            std::path::Path::new(&source).file_stem().and_then(|s| s.to_str()).unwrap_or("Video").to_string()
        } else {
            "Video".into()
        }
    } else {
        name.trim().to_string()
    };
    let p = Project {
        id, name, created_at: chrono_now(), source_kind, source, media_path: None, target_lang, voice,
        keep_background: keep_background.unwrap_or(true),
        mode, voices: Default::default(), speakers: vec![], waiting: None,
        source_lang: None, duration_ms: 0, status: Status::Draft, stage: String::new(), progress: 0.0,
        error: None, parts: vec![], output: None, stt, translator, tts,
    };
    project::save(&ub, &p).map_err(e)?;
    Ok(p)
}

fn chrono_now() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0)
}

/// "Boshlash": avval obuna serverda tekshiriladi, keyin jarayon fonda ishlaydi.
#[tauri::command]
pub async fn start_project(app: AppHandle, st: State<'_, AppState>, id: String) -> R<()> {
    let ub = user_base(&st)?;
    let token = st.secrets.get("session").ok_or("SESSION_EXPIRED")?;
    let sub = match auth::check(&token, &auth::device_id(&ub)).await {
        Ok(s) => {
            // oxirgi muvaffaqiyatli tekshiruv (tarmoq vaqtincha uzilganda qisqa muddat ishlatiladi)
            st.secrets.set("last_check", &json!({"at": chrono_now(), "sub": s}).to_string());
            s
        }
        Err(x) if x.to_string() == "OFFLINE" => {
            let cached = st.secrets.get("last_check").and_then(|v| serde_json::from_str::<Value>(&v).ok()).and_then(|v| {
                let at = v.get("at")?.as_i64()?;
                let s: auth::SubStatus = serde_json::from_value(v.get("sub")?.clone()).ok()?;
                (chrono_now() - at < 30 * 60 && s.allowed && s.expires_at > chrono_now()).then_some(s)
            });
            cached.ok_or_else(|| e(x))?
        }
        Err(x) => {
            if x.to_string() == "SESSION_EXPIRED" {
                st.secrets.delete("session");
            }
            return Err(e(x));
        }
    };
    if !sub.allowed {
        return Err(format!("SUB_{}", sub.reason.unwrap_or_else(|| "expired".into()).to_uppercase()));
    }
    // kalitlar oldindan tekshiriladi — yo'q bo'lsa jarayon boshlanmaydi
    let pr = project::load(&ub, &id).map_err(e)?;
    let k = keys(&st)?;
    let probe = Engines::new(k.clone(), models_dir(&st), PathBuf::new());
    probe.require(&pr.stt).map_err(e)?;
    if pr.mode != "manual" {
        if pr.translator != "manual" {
            probe.require(&pr.translator).map_err(e)?;
        }
        probe.require(&pr.tts).map_err(e)?;
    }
    let cancel = Arc::new(AtomicBool::new(false));
    {
        let mut r = st.running.lock().unwrap();
        if r.is_some() {
            return Err("BUSY".into());
        }
        *r = Some((id.clone(), cancel.clone()));
    }
    let res_dir = res_dir(&app)?;
    let lib = crate::selftest::ort_lib(&res_dir);
    let emitter = app.clone();
    let ctx = Ctx {
        base: ub.clone(),
        runtime_lib: lib,
        model: res_dir.join("vocals.onnx"),
        eng: {
            let (lb, lid, la) = (ub.clone(), id.clone(), app.clone());
            Engines::new(k, models_dir(&st), res_dir.clone())
                .with_log(move |m| {
                    pipeline::project_log(&lb, &lid, m);
                    let _ = la.emit("progress", json!({"id": lid, "detail": m}));
                })
                .with_cancel(cancel.clone())
        },
        cancel,
        emit: Arc::new(move |v| {
            let _ = emitter.emit("progress", v);
        }),
    };
    let base = ub.clone();
    let app2 = app.clone();
    pipeline::project_log(&ub, &id, &format!("=== boshlandi (Dublix {}) ===", env!("CARGO_PKG_VERSION")));
    tauri::async_runtime::spawn(async move {
        let result = pipeline::run(&ctx, &id).await;
        match &result {
            Ok(()) => pipeline::project_log(&base, &id, "=== tayyor ==="),
            Err(err) => pipeline::project_log(&base, &id, &format!("=== to'xtadi: {err:#}")),
        }
        if let Ok(mut p) = project::load(&base, &id) {
            if let Err(err) = &result {
                let msg = pipeline::friendly_error(err);
                if msg == pipeline::WAITING {
                    // foydalanuvchi javobini kutyapmiz — pipeline holatni o'zi saqlagan
                    let _ = app2.emit("progress", json!({"id": id, "stage": p.stage, "progress": p.progress, "status": p.status,
                                                          "parts": p.parts, "waiting": p.waiting, "final": true}));
                    if let Some(s) = app2.try_state::<AppState>() {
                        *s.running.lock().unwrap() = None;
                    }
                    return;
                }
                p.status = if msg == "CANCELED" { Status::Canceled } else { Status::Error };
                p.error = Some(msg);
                for part in p.parts.iter_mut() {
                    if part.status == Status::Running {
                        part.status = Status::Queued;
                    }
                }
                let _ = project::save(&base, &p);
            }
            let _ = app2.emit("progress", json!({"id": id, "stage": p.stage, "progress": p.progress, "status": p.status,
                                                  "parts": p.parts, "error": p.error, "final": true}));
        }
        if let Some(s) = app2.try_state::<AppState>() {
            *s.running.lock().unwrap() = None;
        }
    });
    Ok(())
}

#[tauri::command]
pub fn cancel_project(st: State<'_, AppState>, id: String) {
    if let Some((rid, c)) = st.running.lock().unwrap().as_ref() {
        if *rid == id {
            c.store(true, Ordering::Relaxed);
        }
    }
}

#[tauri::command]
pub fn running_project(st: State<'_, AppState>) -> Option<String> {
    st.running.lock().unwrap().as_ref().map(|x| x.0.clone())
}

#[tauri::command]
pub fn delete_project(st: State<'_, AppState>, id: String) -> R<()> {
    let ub = user_base(&st)?;
    if st.running.lock().unwrap().as_ref().map(|x| x.0 == id).unwrap_or(false) {
        return Err("BUSY".into());
    }
    if id.contains("..") || id.contains('/') || id.contains('\\') {
        return Err("BAD_ID".into());
    }
    std::fs::remove_dir_all(project::dir(&ub, &id)).map_err(e)
}

/// Natijani foydalanuvchi tanlagan joyga nusxalash.
#[tauri::command]
pub fn export_file(from: String, to: String) -> R<()> {
    std::fs::copy(from, to).map(|_| ()).map_err(e)
}

/// Ishga tushganda: to'xtab qolgan (ilova yopilgan) loyihalarni "to'xtatilgan" holatiga o'tkazish.
pub fn recover(base: &std::path::Path) {
    for mut p in project::list(base) {
        if p.status == Status::Running || p.status == Status::Queued {
            p.status = Status::Canceled;
            for part in p.parts.iter_mut() {
                if part.status == Status::Running {
                    part.status = Status::Queued;
                }
            }
            let _ = project::save(base, &p);
        }
    }
}

// ------------------------------------------------------------ 2-rejim (Qo'lda)
/// Kutilayotgan part uchun tarjima prompti va (tarjima bo'lsa) TTS matni.
#[tauri::command]
pub fn manual_info(st: State<'_, AppState>, id: String) -> R<Value> {
    let ub = user_base(&st)?;
    let p = project::load(&ub, &id).map_err(e)?;
    let Some(w) = p.waiting.clone() else { return Ok(json!(null)) };
    let sample = p.speakers.first().and_then(|s| s.sample.clone());
    let Some(part) = w.part else { return Ok(json!({"kind": w.kind, "sample": sample})) };
    let segs = pipeline::part_segments(&ub, &id, part).map_err(e)?;
    let mut out = json!({"kind": w.kind, "part": part, "count": segs.len(), "sample": sample, "mode": p.mode,
                         "prompt": manual::translation_prompt(&p.target_lang, &segs)});
    let tr = pipeline::part_dir(&ub, &id, part).join("translated.srt");
    if let Ok(t) = std::fs::read_to_string(&tr) {
        out["tts_text"] = json!(manual::tts_text(&crate::srt::parse(&t)));
    }
    Ok(out)
}

#[tauri::command]
pub fn submit_translation(st: State<'_, AppState>, id: String, part: usize, text: String) -> R<Value> {
    let ub = user_base(&st)?;
    let segs = pipeline::part_segments(&ub, &id, part).map_err(e)?;
    let texts = manual::parse_translation(&text, segs.len())?;
    let tr: Vec<crate::srt::Seg> = segs
        .iter()
        .zip(texts)
        .map(|(s, t)| crate::srt::Seg { start_ms: s.start_ms, end_ms: s.end_ms, text: t, speaker: s.speaker.clone() })
        .collect();
    let d = pipeline::part_dir(&ub, &id, part);
    std::fs::write(d.join("translated.srt"), crate::srt::format(&tr)).map_err(e)?;
    let _ = std::fs::remove_file(d.join("clips.json"));
    let mut p = project::load(&ub, &id).map_err(e)?;
    if p.mode == "manual" {
        // qo'lda rejim: endi foydalanuvchi audio yuklaydi
        p.waiting = Some(project::Waiting { kind: "audio".into(), part: Some(part) });
        p.stage = "wait_audio".into();
    } else {
        // avtomatik/pro rejim + qo'lda tarjima: TTS o'zimiz qilamiz, davom etamiz
        p.waiting = None;
    }
    project::save(&ub, &p).map_err(e)?;
    Ok(json!({"tts_text": manual::tts_text(&tr)}))
}

#[tauri::command]
pub fn submit_audio(st: State<'_, AppState>, id: String, part: usize, path: String) -> R<()> {
    let ub = user_base(&st)?;
    let src = std::path::Path::new(&path);
    if !src.exists() {
        return Err("FILE_NOT_FOUND".into());
    }
    let ext = src.extension().and_then(|x| x.to_str()).unwrap_or("audio").to_lowercase();
    let d = pipeline::part_dir(&ub, &id, part);
    if let Some(old) = pipeline::manual_audio(&d) {
        let _ = std::fs::remove_file(old);
    }
    let _ = std::fs::remove_file(d.join("clips.json"));
    std::fs::copy(src, d.join(format!("manual_audio.{ext}"))).map_err(e)?;
    Ok(())
}

// ------------------------------------------------------------ 3-rejim (Pro)
#[tauri::command]
pub fn submit_voices(st: State<'_, AppState>, id: String, voices: std::collections::BTreeMap<String, String>) -> R<()> {
    let ub = user_base(&st)?;
    let mut p = project::load(&ub, &id).map_err(e)?;
    if p.speakers.iter().any(|s| voices.get(&s.id).map(|v| v.is_empty()).unwrap_or(true)) {
        return Err("NO_VOICE".into());
    }
    p.voices = voices;
    project::save(&ub, &p).map_err(e)
}

// ------------------------------------------------------------ tizim oynalari (Rust orqali — ishonchli)
#[tauri::command]
pub fn open_url(app: AppHandle, url: String) -> R<()> {
    if !(url.starts_with("https://") || url.starts_with("http://") || url.starts_with("tg://")) {
        return Err("BAD_URL".into());
    }
    app.opener().open_url(url, None::<&str>).map_err(e)
}

#[tauri::command]
pub fn open_path(app: AppHandle, path: String) -> R<()> {
    app.opener().open_path(path, None::<&str>).map_err(e)
}

#[tauri::command]
pub fn reveal_path(app: AppHandle, path: String) -> R<()> {
    app.opener().reveal_item_in_dir(path).map_err(e)
}

#[tauri::command]
pub async fn pick_file(app: AppHandle, kind: String) -> R<Option<String>> {
    let (name, exts): (&str, &[&str]) = if kind == "audio" {
        ("Audio", &["mp3", "wav", "m4a", "aac", "flac", "ogg", "opus", "webm"])
    } else {
        ("Video / Audio", &["mp4", "mov", "mkv", "webm", "avi", "m4v", "mp3", "wav", "m4a", "aac", "flac", "ogg"])
    };
    let (tx, rx) = tokio::sync::oneshot::channel();
    app.dialog().file().add_filter(name, exts).pick_file(move |f| {
        let _ = tx.send(f.and_then(|p| p.into_path().ok()).map(|p| p.to_string_lossy().to_string()));
    });
    rx.await.map_err(e)
}

#[tauri::command]
pub async fn save_file(app: AppHandle, from: String) -> R<bool> {
    let name = std::path::Path::new(&from).file_name().and_then(|s| s.to_str()).unwrap_or("video.mp4").to_string();
    let (tx, rx) = tokio::sync::oneshot::channel();
    app.dialog().file().set_file_name(&name).add_filter("MP4", &["mp4"]).save_file(move |f| {
        let _ = tx.send(f.and_then(|p| p.into_path().ok()));
    });
    match rx.await.map_err(e)? {
        Some(to) => std::fs::copy(&from, to).map(|_| true).map_err(e),
        None => Ok(false),
    }
}

/// Tarjima subtitri (.srt) faylining yo'li (tayyor loyiha uchun).
fn srt_path(st: &AppState, id: &str) -> R<PathBuf> {
    let ub = user_base(st)?;
    let p = project::load(&ub, id).map_err(e)?;
    let out = PathBuf::from(p.output.ok_or("NOT_READY")?);
    let srt = out.with_extension("srt");
    if !srt.exists() {
        return Err("NO_SUBTITLES".into());
    }
    Ok(srt)
}

/// Subtitrni (.srt) foydalanuvchi tanlagan joyga saqlash.
#[tauri::command]
pub async fn save_srt(app: AppHandle, st: State<'_, AppState>, id: String) -> R<bool> {
    let from = srt_path(&st, &id)?;
    let name = from.file_name().and_then(|s| s.to_str()).unwrap_or("subtitles.srt").to_string();
    let (tx, rx) = tokio::sync::oneshot::channel();
    app.dialog().file().set_file_name(&name).add_filter("SRT", &["srt"]).save_file(move |f| {
        let _ = tx.send(f.and_then(|p| p.into_path().ok()));
    });
    match rx.await.map_err(e)? {
        Some(to) => std::fs::copy(&from, to).map(|_| true).map_err(e),
        None => Ok(false),
    }
}

/// Loyiha logini tizim dasturida ochish.
#[tauri::command]
pub fn open_log(app: AppHandle, st: State<'_, AppState>, id: String) -> R<()> {
    let f = project::dir(&user_base(&st)?, &id).join("log.txt");
    if !f.exists() {
        return Err("FILE_NOT_FOUND".into());
    }
    app.opener().open_path(f.to_string_lossy().to_string(), None::<&str>).map_err(e)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn state(dir: &std::path::Path) -> AppState {
        AppState { base: dir.to_path_buf(), secrets: Secrets::new(dir), running: Mutex::new(None) }
    }

    #[test]
    fn accounts_are_isolated_and_legacy_migrates_once() {
        let tag = uuid::Uuid::new_v4().to_string()[..8].to_string();
        let dir = std::env::temp_dir().join(format!("dublix_users_{tag}"));
        let st = state(&dir);
        // eski versiya: umumiy loyiha va umumiy kalit
        std::fs::create_dir_all(dir.join("projects/old1")).unwrap();
        std::fs::write(dir.join("projects/old1/project.json"), "{}").unwrap();
        st.secrets.set("replicate", "r8_legacy_key_000");
        let (a, b) = (format!("Ali{tag}"), format!("vali{tag}"));

        // 1-akkaunt kiradi -> eski ma'lumotlar unga o'tadi
        st.secrets.set("username", &a);
        migrate_legacy(&st, &a);
        let ua = user_base(&st).unwrap();
        assert!(ua.join("projects/old1/project.json").exists());
        assert!(!dir.join("projects").exists());
        assert_eq!(key(&st).unwrap(), "r8_legacy_key_000");
        assert!(st.secrets.get("replicate").is_none());

        // 2-akkaunt: bo'sh, kalit yo'q, 1-akkauntnikini ko'rmaydi
        st.secrets.set("username", &b);
        migrate_legacy(&st, &b);
        let ub = user_base(&st).unwrap();
        assert_ne!(ua, ub);
        assert!(project::list(&ub).is_empty());
        assert_eq!(key(&st).unwrap_err(), "NO_REPLICATE_KEY");
        st.secrets.set(&key_name(&st).unwrap(), "r8_vali_key_111");

        // 1-akkauntga qaytish: o'z kaliti
        st.secrets.set("username", &a);
        assert_eq!(key(&st).unwrap(), "r8_legacy_key_000");
        st.secrets.set("username", &b);
        assert_eq!(key(&st).unwrap(), "r8_vali_key_111");

        // username bo'lmasa — hech qaysi papka ochilmaydi
        st.secrets.delete("username");
        assert_eq!(user_base(&st).unwrap_err(), "SESSION_EXPIRED");

        for u in [&a, &b] {
            st.secrets.delete(&format!("replicate:{}", safe_user(u)));
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn safe_user_names() {
        assert_eq!(safe_user("Ali_01"), "ali_01");
        assert_eq!(safe_user("../x"), "x");
        assert_eq!(safe_user(""), "user");
    }
}
