//! Tauri buyruqlari (interfeys shu yerga murojaat qiladi).
use crate::{
    auth::{self, Secrets},
    config, langs, media, models,
    pipeline::{self, Ctx},
    project::{self, Project, Status},
    replicate::Client,
};
use serde::Serialize;
use serde_json::{json, Value};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use tauri::{AppHandle, Emitter, Manager, State};

pub struct AppState {
    pub base: PathBuf,
    pub secrets: Secrets,
    pub running: Mutex<Option<(String, Arc<AtomicBool>)>>,
}

type R<T> = Result<T, String>;

fn e<E: std::fmt::Display>(x: E) -> String {
    x.to_string()
}

fn key(st: &AppState) -> R<String> {
    st.secrets.get("replicate").filter(|k| !k.is_empty()).ok_or_else(|| "NO_REPLICATE_KEY".to_string())
}

// ------------------------------------------------------------ akkaunt
#[tauri::command]
pub async fn auth_status(st: State<'_, AppState>) -> R<Value> {
    let Some(token) = st.secrets.get("session") else { return Ok(json!({"logged_in": false})) };
    match auth::check(&token, &auth::device_id(&st.base)).await {
        Ok(s) => Ok(json!({"logged_in": true, "sub": s})),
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
    if let Some(u) = &sub.username {
        st.secrets.set("username", u);
    }
    Ok(json!({"logged_in": true, "sub": sub}))
}

#[tauri::command]
pub async fn logout(st: State<'_, AppState>) -> R<()> {
    if let Some(t) = st.secrets.get("session") {
        auth::logout(&t).await;
    }
    st.secrets.delete("session");
    st.secrets.delete("username");
    Ok(())
}

#[tauri::command]
pub fn app_info() -> Value {
    json!({"bot_url": config::BOT_URL, "version": env!("CARGO_PKG_VERSION")})
}

// ------------------------------------------------------------ Replicate kaliti
#[tauri::command]
pub fn has_replicate_key(st: State<'_, AppState>) -> bool {
    key(&st).is_ok()
}

#[tauri::command]
pub async fn set_replicate_key(st: State<'_, AppState>, value: String) -> R<Value> {
    let v = value.trim().to_string();
    if v.len() < 10 {
        return Err("REPLICATE_KEY_INVALID".into());
    }
    let acc = Client::new(&v).account().await.map_err(|x| {
        let s = x.to_string();
        if s.contains("REPLICATE_KEY_INVALID") { s } else { format!("NETWORK: {s}") }
    })?;
    st.secrets.set("replicate", &v);
    Ok(json!({"username": acc.get("username")}))
}

#[tauri::command]
pub fn remove_replicate_key(st: State<'_, AppState>) {
    st.secrets.delete("replicate");
}

// ------------------------------------------------------------ tillar va ovozlar
#[tauri::command]
pub fn list_langs() -> Value {
    json!(langs::LANGS.iter().map(|l| json!({"code": l.code, "name": l.native, "english": l.english})).collect::<Vec<_>>())
}

#[derive(Serialize)]
struct VoiceOut {
    name: String,
    gender: Option<char>,
    style: Option<String>,
}

#[tauri::command]
pub async fn list_voices(st: State<'_, AppState>) -> R<Value> {
    let c = Client::new(&key(&st)?);
    let info = models::tts_info(&c).await.map_err(|x| pipeline::friendly_error(&x))?;
    let names: Vec<String> = if info.voices.is_empty() {
        langs::VOICES.iter().map(|v| v.0.to_string()).collect()
    } else {
        info.voices
    };
    let out: Vec<VoiceOut> = names
        .into_iter()
        .map(|n| {
            let meta = langs::VOICES.iter().find(|v| v.0.eq_ignore_ascii_case(&n));
            VoiceOut { gender: meta.map(|m| m.1), style: meta.map(|m| m.2.to_string()), name: n }
        })
        .collect();
    Ok(json!(out))
}

/// Ovoz namunasi: bir marta yaratiladi va diskda saqlanadi (qayta pul sarflanmaydi).
#[tauri::command]
pub async fn preview_voice(st: State<'_, AppState>, voice: String, lang: String) -> R<String> {
    let safe: String = voice.chars().filter(|c| c.is_ascii_alphanumeric()).collect();
    let dir = st.base.join("voices");
    std::fs::create_dir_all(&dir).map_err(e)?;
    let mp3 = dir.join(format!("{safe}_{lang}.mp3"));
    if mp3.exists() {
        return Ok(mp3.to_string_lossy().into());
    }
    let c = Client::new(&key(&st)?);
    let raw = dir.join(format!("{safe}_{lang}.audio"));
    models::tts(&c, langs::sample_sentence(&lang), &voice, &lang, &raw).await.map_err(|x| pipeline::friendly_error(&x))?;
    media::ffmpeg(&["-i", raw.to_str().unwrap_or(""), "-c:a", "libmp3lame", "-b:a", "128k", mp3.to_str().unwrap_or("")])
        .await
        .map_err(e)?;
    let _ = std::fs::remove_file(raw);
    Ok(mp3.to_string_lossy().into())
}

// ------------------------------------------------------------ loyihalar
#[tauri::command]
pub fn list_projects(st: State<'_, AppState>) -> Vec<Project> {
    project::list(&st.base)
}

#[tauri::command]
pub fn get_project(st: State<'_, AppState>, id: String) -> R<Project> {
    project::load(&st.base, &id).map_err(e)
}

#[tauri::command]
pub fn create_project(st: State<'_, AppState>, name: String, source_kind: String, source: String,
                      target_lang: String, voice: String, keep_background: Option<bool>) -> R<Project> {
    if langs::get(&target_lang).is_none() {
        return Err("BAD_LANG".into());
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
        source_lang: None, duration_ms: 0, status: Status::Draft, stage: String::new(), progress: 0.0,
        error: None, parts: vec![], output: None,
    };
    project::save(&st.base, &p).map_err(e)?;
    Ok(p)
}

fn chrono_now() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0)
}

/// "Boshlash": avval obuna serverda tekshiriladi, keyin jarayon fonda ishlaydi.
#[tauri::command]
pub async fn start_project(app: AppHandle, st: State<'_, AppState>, id: String) -> R<()> {
    let rkey = key(&st)?;
    let token = st.secrets.get("session").ok_or("SESSION_EXPIRED")?;
    let sub = auth::check(&token, &auth::device_id(&st.base)).await.map_err(|x| {
        if x.to_string() == "SESSION_EXPIRED" {
            st.secrets.delete("session");
        }
        e(x)
    })?;
    if !sub.allowed {
        return Err(format!("SUB_{}", sub.reason.unwrap_or_else(|| "expired".into()).to_uppercase()));
    }
    let cancel = Arc::new(AtomicBool::new(false));
    {
        let mut r = st.running.lock().unwrap();
        if r.is_some() {
            return Err("BUSY".into());
        }
        *r = Some((id.clone(), cancel.clone()));
    }
    let res_dir = app.path().resource_dir().map_err(e)?.join("resources");
    let lib = res_dir.join(if cfg!(windows) { "onnxruntime.dll" } else if cfg!(target_os = "macos") { "libonnxruntime.dylib" } else { "libonnxruntime.so" });
    let emitter = app.clone();
    let ctx = Ctx {
        base: st.base.clone(),
        runtime_lib: lib,
        model: res_dir.join("vocals.onnx"),
        client: Client::new(&rkey),
        cancel,
        emit: Arc::new(move |v| {
            let _ = emitter.emit("progress", v);
        }),
    };
    let base = st.base.clone();
    let app2 = app.clone();
    tauri::async_runtime::spawn(async move {
        let result = pipeline::run(&ctx, &id).await;
        if let Ok(mut p) = project::load(&base, &id) {
            if let Err(err) = &result {
                let msg = pipeline::friendly_error(err);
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
    if st.running.lock().unwrap().as_ref().map(|x| x.0 == id).unwrap_or(false) {
        return Err("BUSY".into());
    }
    if id.contains("..") || id.contains('/') || id.contains('\\') {
        return Err("BAD_ID".into());
    }
    std::fs::remove_dir_all(project::dir(&st.base, &id)).map_err(e)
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
