//! Tauri buyruqlari (interfeys shu yerga murojaat qiladi).
use crate::{
    auth::{self, Secrets},
    config, diarize, edge,
    engines::{self, Engines},
    langs, localmodels, manual, media, mixdown,
    pipeline::{self, Ctx},
    project::{self, Project, Status},
};
use serde_json::{json, Value};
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
    // eski versiyadagi API kalitlari endi kerak emas
    st.secrets.delete("replicate");
}

/// Ilova bir vaqtda bitta og'ir ish qiladi (loyiha, model yuklash, tezlik o'lchash, SRT olish).
/// Band bo'lsa — nima band ekanini aytadigan kod: BUSY:project:<id> | BUSY:model:<id> | BUSY:bench | BUSY:srt:<id>.
fn busy_code(key: &str) -> String {
    if let Some(m) = key.strip_prefix("__model__:") {
        format!("BUSY:model:{m}")
    } else if key == "__bench__" {
        "BUSY:bench".into()
    } else if let Some(p) = key.strip_prefix("__srt__:") {
        format!("BUSY:srt:{p}")
    } else {
        format!("BUSY:project:{key}")
    }
}

fn lock_running(st: &AppState) -> std::sync::MutexGuard<'_, Option<(String, Arc<AtomicBool>)>> {
    st.running.lock().unwrap_or_else(|p| p.into_inner())
}

/// Ishni egallaydi; band bo'lsa BUSY:... qaytaradi.
fn claim(st: &AppState, key: &str, cancel: &Arc<AtomicBool>) -> R<()> {
    let mut r = lock_running(st);
    if let Some((k, _)) = r.as_ref() {
        return Err(busy_code(k));
    }
    *r = Some((key.to_string(), cancel.clone()));
    Ok(())
}

/// Ish tugaganda (xato yoki kutilmagan qulash — panic bo'lsa ham) "band" belgisini bo'shatadi.
/// Faqat o'zi egallagan belgini bo'shatadi (keyingi ishni tasodifan o'chirib yubormaydi).
struct RunGuard {
    app: AppHandle,
    key: String,
}
impl Drop for RunGuard {
    fn drop(&mut self) {
        if let Some(s) = self.app.try_state::<AppState>() {
            let mut r = lock_running(&s);
            if r.as_ref().map(|x| x.0 == self.key).unwrap_or(false) {
                *r = None;
            }
        }
    }
}

fn e<E: std::fmt::Display>(x: E) -> String {
    x.to_string()
}

fn models_dir(st: &AppState) -> PathBuf {
    st.base.join("models")
}

fn res_dir(app: &AppHandle) -> R<PathBuf> {
    Ok(app.path().resource_dir().map_err(e)?.join("resources"))
}

fn engines_for(app: &AppHandle, st: &AppState) -> R<Engines> {
    Ok(Engines::new(models_dir(st), res_dir(app).unwrap_or_default()))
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
    if let Some((_, c)) = lock_running(&st).as_ref() {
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

// ------------------------------------------------------------ modellar (Sozlamalar -> Modellar)
#[tauri::command]
pub fn models_status(st: State<'_, AppState>) -> Value {
    localmodels::cleanup_removed(&models_dir(&st));
    let mut v = localmodels::status(&models_dir(&st));
    v["busy"] = json!(lock_running(&st).as_ref().map(|r| r.0.clone()));
    v
}

/// Modelni yuklab olish/o'rnatish. Jarayon "model" hodisasi bilan ko'rsatiladi: {id, step, done, total}.
#[tauri::command]
pub async fn install_model(app: AppHandle, st: State<'_, AppState>, id: String) -> R<()> {
    if localmodels::info(&id).is_none() {
        return Err("BAD_MODEL".into());
    }
    let cancel = Arc::new(AtomicBool::new(false));
    let key = format!("__model__:{id}");
    claim(&st, &key, &cancel)?;
    let _guard = RunGuard { app: app.clone(), key };
    let (a, mid) = (app.clone(), id.clone());
    let prog: localmodels::Progress = Arc::new(move |step: &str, done: u64, total: u64| {
        let _ = a.emit("model", json!({"id": mid, "step": step, "done": done, "total": total}));
    });
    let res = localmodels::install(&models_dir(&st), &res_dir(&app)?, &id, cancel, prog).await;
    match res {
        Ok(()) => {
            let _ = app.emit("model", json!({"id": id, "ready": true}));
            Ok(())
        }
        Err(x) => {
            let msg = pipeline::friendly_error(&x);
            let _ = app.emit("model", json!({"id": id, "error": msg}));
            Err(msg)
        }
    }
}

#[tauri::command]
pub fn cancel_install(st: State<'_, AppState>) {
    if let Some((rid, c)) = lock_running(&st).as_ref() {
        if rid.starts_with("__model__:") || rid == "__bench__" {
            c.store(true, Ordering::Relaxed);
        }
    }
}

#[tauri::command]
pub fn remove_model(st: State<'_, AppState>, id: String) -> R<()> {
    if let Some((k, _)) = lock_running(&st).as_ref() {
        return Err(busy_code(k));
    }
    localmodels::remove(&models_dir(&st), &id).map_err(e)
}

/// "Tezlikni o'lchash": o'rnatilgan har bir model 10 soniyalik namunada ishlatiladi (RTF = ishlash vaqti / audio).
#[tauri::command]
pub async fn bench_models(app: AppHandle, st: State<'_, AppState>) -> R<Value> {
    let cancel = Arc::new(AtomicBool::new(false));
    claim(&st, "__bench__", &cancel)?;
    let _guard = RunGuard { app: app.clone(), key: "__bench__".into() };
    let md = models_dir(&st);
    let res = res_dir(&app)?;
    let out = run_bench(&app, &md, &res, cancel).await;
    out.map_err(|x| pipeline::friendly_error(&x))?;
    Ok(localmodels::status(&md))
}

async fn run_bench(app: &AppHandle, md: &std::path::Path, res: &std::path::Path, cancel: Arc<AtomicBool>) -> anyhow::Result<()> {
    let sample = res.join("worker").join("bench.wav");
    let dur = media::probe(&sample).await?.duration_ms.max(1) as f64 / 1000.0;
    let eng = Engines::new(md.to_path_buf(), res.to_path_buf()).with_cancel(cancel.clone());
    let tmp = md.join("bench_tmp");
    std::fs::create_dir_all(&tmp)?;
    let emit = |id: &str, extra: Value| {
        let _ = app.emit("bench", json!({"id": id, "data": extra}));
    };
    // SRT: ishlatiladigan (o'rnatilganlarning eng kuchlisi) variant o'lchanadi
    let stt = crate::whisper::VARIANTS.iter().find(|v| crate::whisper::installed(md, v.id)).map(|v| v.id).unwrap_or("whisper");
    let ids: Vec<&str> = ["separator", stt, "diarization", "edge", "silero", "kokoro", "chatterbox-multi", "chatterbox-vc"].to_vec();
    for id in ids {
        if cancel.load(Ordering::Relaxed) {
            anyhow::bail!("CANCELED");
        }
        if id != "separator" && !localmodels::installed(md, id) {
            continue;
        }
        emit(id, json!({"running": true}));
        let t0 = std::time::Instant::now();
        let r: anyhow::Result<(f64, String)> = async {
            match id {
                "separator" => {
                    let f = tmp.join("sep.wav");
                    media::audio_wav(&sample, &f, 0, (dur * 1000.0) as i64, 1).await?;
                    let pcm = mixdown::read_wav(&f)?;
                    let (rt, m) = (crate::selftest::ort_lib(res), res.join("vocals.onnx"));
                    let el = tokio::task::spawn_blocking(move || -> anyhow::Result<f64> {
                        let mut s = crate::separator::Separator::new(&rt, &m)?;
                        let t = std::time::Instant::now();
                        s.vocals(&pcm, &pcm, |_| {})?;
                        Ok(t.elapsed().as_secs_f64())
                    })
                    .await??;
                    Ok((el / dur, "cpu".into()))
                }
                "whisper" | "whisper-q8" | "whisper-f16" => {
                    eng.transcribe(&sample, Some("en"), None, |_| {}).await?;
                    Ok((t0.elapsed().as_secs_f64() / dur, "cpu".into()))
                }
                "diarization" => {
                    diarize::run(md, &sample, 0, Some(cancel.clone())).await?;
                    Ok((t0.elapsed().as_secs_f64() / dur, "cpu".into()))
                }
                "edge" => {
                    let f = tmp.join("edge.mp3");
                    edge::synthesize("Bu tezlikni o'lchash uchun qisqa namuna gapi. Dublix kompyuteringizda ishlaydi.", "uz-UZ-MadinaNeural", &f).await?;
                    let d = media::probe(&f).await?.duration_ms.max(1) as f64 / 1000.0;
                    Ok((t0.elapsed().as_secs_f64() / d, "internet".into()))
                }
                _ => eng.bench_engine(id, &sample, &tmp.join(format!("{id}.wav"))).await,
            }
        }
        .await;
        match r {
            Ok((rtf, dev)) => {
                localmodels::save_bench(md, id, rtf, &dev);
                emit(id, json!({"rtf": rtf, "device": dev}));
            }
            Err(x) => emit(id, json!({"error": pipeline::friendly_error(&x)})),
        }
    }
    eng.stop_worker().await;
    let _ = std::fs::remove_dir_all(&tmp);
    Ok(())
}

// ------------------------------------------------------------ tillar va ovozlar
#[tauri::command]
pub fn list_langs() -> Value {
    json!(langs::LANGS.iter().map(|l| json!({"code": l.code, "name": l.native, "english": l.english,
        "chatterbox": engines::tts_supports("chatterbox", l.code), "silero": engines::tts_supports("silero", l.code),
        "kokoro": engines::tts_supports("kokoro", l.code)})).collect::<Vec<_>>())
}

/// TTS ovozlari (Edge: dublyaj tilidagi ovozlar; Chatterbox: klon / standart).
#[tauri::command]
pub async fn list_voices(app: AppHandle, st: State<'_, AppState>, engine: String, lang: String) -> R<Value> {
    let eng = engines_for(&app, &st)?;
    let v = eng.voices(&engine, &lang).await.map_err(|x| pipeline::friendly_error(&x))?;
    Ok(json!(v))
}

/// Ovoz namunasi: bir marta yaratiladi va diskda saqlanadi.
#[tauri::command]
pub async fn preview_voice(app: AppHandle, st: State<'_, AppState>, engine: String, voice: String, lang: String) -> R<String> {
    if voice == "clone" {
        return Err("CLONE_NO_PREVIEW".into());
    }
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
    let r = eng.tts(&engine, langs::sample_sentence(&lang), &voice, &lang, None, &raw).await;
    eng.stop_worker().await;
    r.map_err(|x| pipeline::friendly_error(&x))?;
    media::ffmpeg(&["-i", raw.to_str().unwrap_or(""), "-c:a", "libmp3lame", "-b:a", "128k", mp3.to_str().unwrap_or("")])
        .await
        .map_err(e)?;
    let _ = std::fs::remove_file(raw);
    Ok(mp3.to_string_lossy().into())
}

// ------------------------------------------------------------ yangiliklar, tariflar, yordam (server)
#[tauri::command]
pub async fn list_news() -> R<Value> {
    auth::public_get("/api/news").await.map_err(e)
}

#[tauri::command]
pub async fn list_plans() -> R<Value> {
    auth::public_get("/api/plans").await.map_err(e)
}

#[tauri::command]
pub async fn support_thread(st: State<'_, AppState>) -> R<Value> {
    let token = st.secrets.get("session").ok_or("SESSION_EXPIRED")?;
    auth::support_get(&token, &auth::device_id(&st.base)).await.map_err(e)
}

#[tauri::command]
pub async fn support_send(st: State<'_, AppState>, text: String) -> R<()> {
    let t = text.trim();
    if t.is_empty() || t.chars().count() > 2000 {
        return Err("BAD_TEXT".into());
    }
    let token = st.secrets.get("session").ok_or("SESSION_EXPIRED")?;
    auth::support_send(&token, &auth::device_id(&st.base), t).await.map_err(e)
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
#[allow(clippy::too_many_arguments)]
pub fn create_project(st: State<'_, AppState>, name: String, source_kind: String, source: String,
                      target_lang: String, keep_background: Option<bool>, tts: Option<String>, vc: Option<String>,
                      diarize: Option<bool>, speakers_n: Option<u32>, upload_split: Option<bool>) -> R<Project> {
    let ub = user_base(&st)?;
    if langs::get(&target_lang).is_none() {
        return Err("BAD_LANG".into());
    }
    let tts = tts.unwrap_or_else(|| "edge".into());
    if !engines::TTS_ENGINES.iter().any(|x| x.id == tts) {
        return Err("BAD_TTS".into());
    }
    if !engines::tts_supports(&tts, &target_lang) {
        return Err(format!("LANG_NOT_SUPPORTED:{target_lang}"));
    }
    let vc = vc.unwrap_or_else(|| "none".into());
    if !engines::VC_ENGINES.iter().any(|x| x.0 == vc) {
        return Err("BAD_VC".into());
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
        id, name, created_at: chrono_now(), source_kind, source, media_path: None, target_lang, voice: String::new(),
        keep_background: keep_background.unwrap_or(true),
        mode: "simple".into(), voices: Default::default(), speakers: vec![], waiting: None,
        source_lang: None, duration_ms: 0, status: Status::Draft, stage: String::new(), progress: 0.0,
        error: None, parts: vec![], output: None, stt: "local".into(), translator: "manual".into(), tts,
        diarize: diarize.unwrap_or(false), speakers_n: speakers_n.unwrap_or(0).min(20), vc,
        upload_split: upload_split.unwrap_or(false),
    };
    project::save(&ub, &p).map_err(e)?;
    Ok(p)
}

fn chrono_now() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0)
}

/// "Boshlash": avval obuna serverda tekshiriladi, keyin jarayon fonda ishlaydi.
/// Boshlanmasa ham sababi loyiha logiga yoziladi (log doim ochiladi).
#[tauri::command]
pub async fn start_project(app: AppHandle, st: State<'_, AppState>, id: String) -> R<()> {
    let r = start_inner(app, &st, id.clone()).await;
    if let (Err(x), Ok(ub)) = (&r, user_base(&st)) {
        if project::dir(&ub, &id).exists() {
            pipeline::project_log(&ub, &id, &format!("=== boshlanmadi: {x}"));
        }
    }
    r
}

async fn start_inner(app: AppHandle, st: &AppState, id: String) -> R<()> {
    let ub = user_base(st)?;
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
    // kerakli modellar oldindan tekshiriladi — yo'q bo'lsa jarayon boshlanmaydi (Sozlamalar -> Modellar)
    let pr = project::load(&ub, &id).map_err(e)?;
    if pr.is_legacy() {
        return Err("LEGACY_PROJECT".into());
    }
    let probe = Engines::new(models_dir(st), PathBuf::new());
    probe.require(&pipeline::required_models(&pr)).map_err(e)?;
    let cancel = Arc::new(AtomicBool::new(false));
    claim(st, &id, &cancel)?;
    // vazifa ishga tushmasa ham (pastdagi xatolar) belgi bo'shasin
    let guard = RunGuard { app: app.clone(), key: id.clone() };
    let res_dir = res_dir(&app)?;
    let lib = crate::selftest::ort_lib(&res_dir);
    let emitter = app.clone();
    let ctx = Ctx {
        base: ub.clone(),
        runtime_lib: lib,
        model: res_dir.join("vocals.onnx"),
        eng: {
            let (lb, lid, la) = (ub.clone(), id.clone(), app.clone());
            Engines::new(models_dir(st), res_dir.clone())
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
        let _guard = guard; // vazifa tugasa yoki qulasa — "band" belgisi bo'shaydi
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
    });
    Ok(())
}

#[tauri::command]
pub fn cancel_project(st: State<'_, AppState>, id: String) {
    if let Some((rid, c)) = lock_running(&st).as_ref() {
        if *rid == id {
            c.store(true, Ordering::Relaxed);
        }
    }
}

#[tauri::command]
pub fn running_project(st: State<'_, AppState>) -> Option<String> {
    lock_running(&st).as_ref().map(|x| x.0.clone())
}

#[tauri::command]
pub fn delete_project(st: State<'_, AppState>, id: String) -> R<()> {
    let ub = user_base(&st)?;
    if lock_running(&st).as_ref().map(|x| x.0 == id).unwrap_or(false) {
        return Err(busy_code(&id));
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

// ------------------------------------------------------------ tarjima va ovoz (foydalanuvchidan)
/// Kutilayotgan part uchun tarjima prompti va (tarjima bo'lsa) TTS matni.
#[tauri::command]
pub fn manual_info(st: State<'_, AppState>, id: String) -> R<Value> {
    let ub = user_base(&st)?;
    let p = project::load(&ub, &id).map_err(e)?;
    let Some(w) = p.waiting.clone() else { return Ok(json!(null)) };
    let sample = p.speakers.first().and_then(|s| s.sample.clone());
    let Some(part) = w.part else { return Ok(json!({"kind": w.kind, "sample": sample})) };
    let segs = pipeline::part_segments(&ub, &id, part).map_err(e)?;
    let mut out = json!({"kind": w.kind, "part": part, "count": segs.len(), "sample": sample, "tts": p.tts,
                         "prompt": manual::translation_prompt(&p.target_lang, &segs)});
    let d = pipeline::part_dir(&ub, &id, part);
    if let Some(tsegs) = pipeline::translated_with_speakers(&d) {
        out["tts_text"] = json!(manual::tts_text(&tsegs));
        if p.upload_per_speaker() {
            // har bir gapiruvchining shu partdagi to'liq matni + asl ovozidan namuna + yuklanganmi
            let by: Vec<Value> = pipeline::part_speakers(&p, &tsegs)
                .into_iter()
                .map(|(sp, idxs)| {
                    let segs: Vec<crate::srt::Seg> = idxs.iter().map(|&k| tsegs[k].clone()).collect();
                    let s = p.speakers.iter().find(|x| x.id == sp);
                    json!({"speaker": sp, "sample": s.and_then(|x| x.sample.clone()),
                           "lines": idxs.len(), "text": manual::tts_text(&segs),
                           "uploaded": pipeline::manual_audio_for(&d, Some(&sp)).is_some()})
                })
                .collect();
            out["by_speaker"] = json!(by);
        }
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
    if p.tts == "upload" {
        // ovozni foydalanuvchi o'zi yuklaydi
        p.waiting = Some(project::Waiting { kind: "audio".into(), part: Some(part) });
        p.stage = "wait_audio".into();
    } else {
        // TTS kompyuterda qilinadi, davom etamiz
        p.waiting = None;
    }
    project::save(&ub, &p).map_err(e)?;
    Ok(json!({"tts_text": manual::tts_text(&tr)}))
}

#[tauri::command]
/// Qo'lda audio. `speaker` berilsa — o'sha gapiruvchining alohida fayli. Qaytaradi: hamma kerakli fayllar tayyormi.
pub fn submit_audio(st: State<'_, AppState>, id: String, part: usize, path: String, speaker: Option<String>) -> R<bool> {
    let ub = user_base(&st)?;
    let src = std::path::Path::new(&path);
    if !src.exists() {
        return Err("FILE_NOT_FOUND".into());
    }
    let ext = src.extension().and_then(|x| x.to_str()).unwrap_or("audio").to_lowercase();
    let d = pipeline::part_dir(&ub, &id, part);
    if let Some(old) = pipeline::manual_audio_for(&d, speaker.as_deref()) {
        let _ = std::fs::remove_file(old);
    }
    let _ = std::fs::remove_file(d.join("clips.json"));
    std::fs::copy(src, d.join(format!("{}.{ext}", pipeline::manual_audio_stem(speaker.as_deref())))).map_err(e)?;
    let p = project::load(&ub, &id).map_err(e)?;
    Ok(pipeline::manual_audio_ready(&p, &d))
}

// ------------------------------------------------------------ gapiruvchilarga ovoz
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

/// "SRT olish": tayyor videoni qayta SRT qiladi (matn tarjimadan), keyin saqlash oynasi.
#[tauri::command]
pub async fn save_srt(app: AppHandle, st: State<'_, AppState>, id: String) -> R<bool> {
    let ub = user_base(&st)?;
    let cancel = Arc::new(AtomicBool::new(false));
    let key = format!("__srt__:{id}");
    claim(&st, &key, &cancel)?;
    let _guard = RunGuard { app: app.clone(), key };
    let eng = Engines::new(models_dir(&st), res_dir(&app)?).with_cancel(cancel);
    let a = app.clone();
    let pid = id.clone();
    let res = pipeline::final_srt(&eng, &ub, &id, move |x| {
        let _ = a.emit("srt", json!({"id": pid, "progress": x}));
    })
    .await;
    drop(_guard); // saqlash oynasini kutayotganda ilova band bo'lmasin
    let from = res.map_err(|x| pipeline::friendly_error(&x))?;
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

/// Loyiha logining oxirgi qismi (ilova ichida ko'rsatish uchun). Log yo'q bo'lsa — bo'sh.
#[tauri::command]
pub fn read_log(st: State<'_, AppState>, id: String) -> R<String> {
    if id.contains("..") || id.contains('/') || id.contains('\\') {
        return Err("BAD_ID".into());
    }
    let f = project::dir(&user_base(&st)?, &id).join("log.txt");
    let txt = std::fs::read_to_string(&f).unwrap_or_default();
    let lines: Vec<&str> = txt.lines().collect();
    Ok(lines[lines.len().saturating_sub(400)..].join("\n"))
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

    #[test]
    fn busy_says_what_is_running() {
        assert_eq!(busy_code("__model__:chatterbox-vc"), "BUSY:model:chatterbox-vc");
        assert_eq!(busy_code("__bench__"), "BUSY:bench");
        assert_eq!(busy_code("__srt__:p1"), "BUSY:srt:p1");
        assert_eq!(busy_code("p7"), "BUSY:project:p7");
        let dir = std::env::temp_dir().join(format!("dublix_busy_{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let st = state(&dir);
        let c = Arc::new(AtomicBool::new(false));
        claim(&st, "__model__:silero", &c).unwrap();
        assert_eq!(claim(&st, "p1", &c).unwrap_err(), "BUSY:model:silero");
        std::fs::remove_dir_all(&dir).ok();
    }

    fn state(dir: &std::path::Path) -> AppState {
        AppState { base: dir.to_path_buf(), secrets: Secrets::new(dir), running: Mutex::new(None) }
    }

    #[test]
    fn accounts_are_isolated_and_legacy_migrates_once() {
        let tag = uuid::Uuid::new_v4().to_string()[..8].to_string();
        let dir = std::env::temp_dir().join(format!("dublix_users_{tag}"));
        let st = state(&dir);
        // eski versiya: umumiy loyiha va eski API kaliti
        std::fs::create_dir_all(dir.join("projects/old1")).unwrap();
        std::fs::write(dir.join("projects/old1/project.json"), "{}").unwrap();
        st.secrets.set("replicate", "r8_legacy_key_000");
        let (a, b) = (format!("Ali{tag}"), format!("vali{tag}"));

        // 1-akkaunt kiradi -> eski loyihalar unga o'tadi, eski kalit o'chiriladi
        st.secrets.set("username", &a);
        migrate_legacy(&st, &a);
        let ua = user_base(&st).unwrap();
        assert!(ua.join("projects/old1/project.json").exists());
        assert!(!dir.join("projects").exists());
        assert!(st.secrets.get("replicate").is_none());

        // 2-akkaunt: bo'sh, 1-akkauntnikini ko'rmaydi
        st.secrets.set("username", &b);
        migrate_legacy(&st, &b);
        let ub = user_base(&st).unwrap();
        assert_ne!(ua, ub);
        assert!(project::list(&ub).is_empty());

        // username bo'lmasa — hech qaysi papka ochilmaydi
        st.secrets.delete("username");
        assert_eq!(user_base(&st).unwrap_err(), "SESSION_EXPIRED");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn safe_user_names() {
        assert_eq!(safe_user("Ali_01"), "ali_01");
        assert_eq!(safe_user("../x"), "x");
        assert_eq!(safe_user(""), "user");
    }
}
