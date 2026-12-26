//! Dublyaj jarayoni (foydalanuvchi aytgan usul):
//! 1) to'liq SRT  2) ~5 daqiqalik partlar (segment oxiridan kesiladi)  3) har bir part navbat bilan:
//!    vokal/fon ajratish -> tarjima (vaqtga mos) -> TTS (to'liq matn) -> TTS'ni qayta SRT (so'z vaqtlari)
//!    -> segmentlarga kesish -> 0.5x..1.5x audio / aks holda 50/50 -> video+fon+ovoz yig'ish
//! 4) hamma partlar bitta videoga ulanadi.
//! Klon (Chatterbox) yoki STS tanlansa: har bir gapiruvchi uchun toza ovoz namunasi olinadi, uning gaplari bitta to'liq
//! trekka yig'ilib klonlanadi/o'tkaziladi, keyin O'SHA trek qayta SRT qilinib so'z vaqtlari bo'yicha kesiladi —
//! kesish, 50/50 va joyiga qo'yish o'zgarmaydi.
use crate::{
    align,
    engines::Engines,
    media, mixdown, models,
    project::{self, Part, Project, Speaker, Status, Waiting},
    separator::Separator,
    split, srt, timeline,
};
use anyhow::{bail, Context, Result};
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

pub struct Ctx {
    pub base: PathBuf,          // app local data
    pub runtime_lib: PathBuf,   // onnxruntime
    pub model: PathBuf,         // vocals.onnx
    pub eng: Engines,
    pub cancel: Arc<AtomicBool>,
    pub emit: Arc<dyn Fn(serde_json::Value) + Send + Sync>,
}

impl Ctx {
    fn check(&self) -> Result<()> {
        if self.cancel.load(Ordering::Relaxed) {
            bail!("CANCELED");
        }
        Ok(())
    }
    fn update(&self, p: &mut Project, stage: &str, progress: f32) {
        if p.stage != stage {
            project_log(&self.base, &p.id, &format!("bosqich: {stage} ({:.0}%)", progress * 100.0));
        }
        p.stage = stage.to_string();
        p.progress = progress.clamp(0.0, 1.0);
        let _ = project::save(&self.base, p);
        (self.emit)(json!({"id": p.id, "stage": stage, "progress": p.progress, "parts": p.parts, "status": p.status}));
    }
}

const TTS_CHUNK_CHARS: usize = 2500;

/// Loyiha logiga yozish (projects/<id>/log.txt).
pub fn project_log(base: &Path, id: &str, msg: &str) {
    use std::io::Write;
    let f = project::dir(base, id).join("log.txt");
    let t = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
    let (h, m, sec) = ((t / 3600 + 5) % 24, t / 60 % 60, t % 60); // Toshkent vaqti
    if let Ok(mut fh) = std::fs::OpenOptions::new().create(true).append(true).open(f) {
        let _ = writeln!(fh, "{h:02}:{m:02}:{sec:02}  {msg}");
    }
}

/// Foydalanuvchidan javob kutilmoqda (xato emas): loyiha "waiting" holatiga o'tadi.
pub const WAITING: &str = "WAITING";

fn wait_for(ctx: &Ctx, p: &mut Project, kind: &str, part: Option<usize>) -> anyhow::Error {
    p.waiting = Some(Waiting { kind: kind.into(), part });
    p.status = Status::Waiting;
    if let Some(i) = part {
        if let Some(pt) = p.parts.get_mut(i) {
            pt.status = Status::Waiting;
        }
    }
    let stage = format!("wait_{kind}");
    ctx.update(p, &stage, p.progress);
    anyhow::anyhow!(WAITING)
}

pub fn part_dir(base: &Path, id: &str, i: usize) -> PathBuf {
    project::dir(base, id).join("work").join(format!("p{:02}", i + 1))
}

/// Partning asl segmentlari (part boshiga nisbatan) — qo'lda rejim prompti uchun.
pub fn part_segments(base: &Path, id: &str, i: usize) -> Result<Vec<srt::Seg>> {
    Ok(serde_json::from_slice(&std::fs::read(part_dir(base, id, i).join("source_segs.json"))?)?)
}

/// Foydalanuvchi bergan audio (qo'lda rejim).
pub fn manual_audio(work: &Path) -> Option<PathBuf> {
    manual_audio_for(work, None)
}

/// Qo'lda audio fayl nomi (kengaytmasiz): bitta fayl — "manual_audio", gapiruvchi bo'yicha — "manual_audio_<id>".
pub fn manual_audio_stem(speaker: Option<&str>) -> String {
    match speaker {
        Some(sp) => format!("manual_audio_{}", sanitize(sp)),
        None => "manual_audio".into(),
    }
}

pub fn manual_audio_for(work: &Path, speaker: Option<&str>) -> Option<PathBuf> {
    let stem = manual_audio_stem(speaker);
    std::fs::read_dir(work).ok()?.flatten().map(|e| e.path()).find(|p| p.file_stem().and_then(|s| s.to_str()) == Some(stem.as_str()))
}

/// Partdagi gapiruvchilar va ularning segmentlari (birinchi chiqish tartibida).
pub fn part_speakers(p: &Project, segs: &[srt::Seg]) -> Vec<(String, Vec<usize>)> {
    let mut by: Vec<(String, Vec<usize>)> = vec![];
    for (k, s) in segs.iter().enumerate() {
        let sp = if p.diarize { s.speaker.clone().unwrap_or_else(|| "speaker_0".into()) } else { "speaker_0".into() };
        match by.iter_mut().find(|(x, _)| *x == sp) {
            Some((_, l)) => l.push(k),
            None => by.push((sp, vec![k])),
        }
    }
    by
}

/// Part tarjimasi gapiruvchi belgilari bilan (translated.srt belgini saqlamaydi — source_segs.json dan olinadi).
pub fn translated_with_speakers(work: &Path) -> Option<Vec<srt::Seg>> {
    let mut t = srt::parse(&std::fs::read_to_string(work.join("translated.srt")).ok()?);
    if let Ok(b) = std::fs::read(work.join("source_segs.json")) {
        if let Ok(src) = serde_json::from_slice::<Vec<srt::Seg>>(&b) {
            for (a, s) in t.iter_mut().zip(src) {
                a.speaker = s.speaker;
            }
        }
    }
    Some(t)
}

/// Shu part uchun qo'lda audio to'liqmi (gapiruvchi bo'yicha bo'lsa — har biriniki).
pub fn manual_audio_ready(p: &Project, work: &Path) -> bool {
    if !p.upload_per_speaker() {
        return manual_audio(work).is_some();
    }
    let Some(segs) = translated_with_speakers(work) else { return false };
    part_speakers(p, &segs).iter().all(|(sp, _)| manual_audio_for(work, Some(sp)).is_some())
}

pub async fn run(ctx: &Ctx, id: &str) -> Result<()> {
    let mut p = project::load(&ctx.base, id)?;
    let dir = project::dir(&ctx.base, id);
    let work = dir.join("work");
    std::fs::create_dir_all(&work)?;
    p.status = Status::Running;
    p.error = None;
    p.waiting = None;
    if p.is_legacy() {
        bail!("LEGACY_PROJECT");
    }
    // kerakli modellar oldindan tekshiriladi (yarim yo'lda to'xtab qolmasin)
    ctx.eng.require(&required_models(&p))?;

    // ---------- 0. Manba ----------
    let media_path = match &p.media_path {
        Some(m) if Path::new(m).exists() => PathBuf::from(m),
        _ if p.source_kind == "url" => {
            ctx.update(&mut p, "download", 0.0);
            let ctx_emit = ctx.emit.clone();
            let pid = p.id.clone();
            let f = media::download_url(&p.source, &dir, ctx.cancel.clone(), move |x| {
                ctx_emit(json!({"id": pid, "stage": "download", "progress": x * 0.1}));
            })
            .await?;
            p.media_path = Some(f.to_string_lossy().into());
            f
        }
        _ => {
            let f = PathBuf::from(&p.source);
            if !f.exists() {
                bail!("Fayl topilmadi: {}", p.source);
            }
            p.media_path = Some(p.source.clone());
            f
        }
    };
    ctx.check()?;
    let info = media::probe(&media_path).await?;
    if !info.has_audio {
        bail!("Videoda ovoz yo'q");
    }
    p.duration_ms = info.duration_ms;

    // ---------- 1. To'liq SRT ----------
    let full_srt = dir.join("source.srt");
    let full_json = dir.join("source.json");
    let segs: Vec<srt::Seg> = if let Ok(b) = std::fs::read(&full_json) {
        serde_json::from_slice(&b)?
    } else if full_srt.exists() && !p.diarize {
        srt::parse(&std::fs::read_to_string(&full_srt)?)
    } else {
        // Whisper musiqa/shovqinni emas, faqat inson ovozini eshitsin: avval vokal ajratiladi
        let mp3 = clean_voice_for_stt(ctx, &mut p, &media_path, info.duration_ms, &work).await?;
        ctx.check()?;
        ctx.update(&mut p, "transcribe", 0.12);
        let (emit, pid) = (ctx.emit.clone(), p.id.clone());
        let speakers = p.diarize.then_some(p.speakers_n);
        let t = ctx.eng.transcribe(&mp3, None, speakers, move |x| {
            emit(json!({"id": pid, "stage": "transcribe", "progress": 0.12 + 0.03 * x}));
        }).await?;
        p.source_lang = t.language.clone();
        let segs = models::words_to_segments(&t.words);
        std::fs::write(&full_srt, srt::format(&segs))?;
        std::fs::write(&full_json, serde_json::to_vec(&segs)?)?;
        segs
    };
    if segs.is_empty() {
        bail!("Videoda nutq topilmadi");
    }

    // ---------- 2. Partlarga bo'lish ----------
    let plans = split::split(&segs, info.duration_ms);
    if p.parts.len() != plans.len() {
        p.parts = plans
            .iter()
            .enumerate()
            .map(|(i, x)| Part { index: i, start_ms: x.start_ms, end_ms: x.end_ms, status: Status::Queued, output: None })
            .collect();
    }
    for (i, plan) in plans.iter().enumerate() {
        let d = work.join(format!("p{:02}", i + 1));
        std::fs::create_dir_all(&d)?;
        std::fs::write(d.join("source_segs.json"), serde_json::to_vec(&plan.segs)?)?;
    }
    ctx.update(&mut p, "parts", 0.15);

    // ---------- 2b. Ovoz tanlash: asl ovozni eshitib, har bir gapiruvchiga ovoz ----------
    {
        let speakers = if p.diarize { collect_speakers(&segs) } else { one_speaker(&segs) };
        let need_choice = p.tts != "upload";
        let missing = need_choice && speakers.iter().any(|s| !p.voices.contains_key(&s.id));
        if missing || p.speakers.len() != speakers.len() || p.speakers.iter().any(|s| s.sample.is_none()) {
            ctx.update(&mut p, "samples", 0.15);
            let sdir = dir.join("samples");
            std::fs::create_dir_all(&sdir)?;
            let mut out = Vec::new();
            for sp in speakers {
                let f = sdir.join(format!("{}.mp3", sanitize(&sp.id)));
                if !f.exists() {
                    if let Some(g) = pick_sample(&segs, if p.diarize { Some(&sp.id) } else { None }) {
                        let start = format!("{:.3}", (g.start_ms - 150).max(0) as f64 / 1000.0);
                        let len = format!("{:.3}", (g.end_ms - g.start_ms + 300) as f64 / 1000.0);
                        let (m, o) = (media_path.to_string_lossy().to_string(), f.to_string_lossy().to_string());
                        media::ffmpeg(&["-ss", &start, "-t", &len, "-i", &m, "-vn", "-ac", "1", "-c:a", "libmp3lame", "-b:a", "128k", &o]).await?;
                    }
                }
                let old_ref = p.speakers.iter().find(|x| x.id == sp.id).and_then(|x| x.reference.clone());
                out.push(Speaker { sample: f.exists().then(|| f.to_string_lossy().into()), reference: old_ref, ..sp });
            }
            p.speakers = out;
            if need_choice && p.speakers.iter().any(|s| !p.voices.contains_key(&s.id)) {
                return Err(wait_for(ctx, &mut p, "voices", None));
            }
        }
    }
    // ovozlar tanlangandan keyin (klon tanlangan bo'lishi mumkin) — modellar yana tekshiriladi
    ctx.eng.require(&required_models(&p))?;

    // ---------- 2c. Klon / STS uchun har bir gapiruvchining toza ovozi ----------
    let mut sep: Option<Separator> = None;
    if p.needs_reference() && p.speakers.iter().any(|s| s.reference.as_ref().map(|r| !Path::new(r).exists()).unwrap_or(true)) {
        ctx.update(&mut p, "references", 0.15);
        build_references(ctx, &mut p, &segs, &media_path, &dir.join("refs"), &mut sep).await?;
        project::save(&ctx.base, &p)?;
        sep = None; // xotira bo'shasin (keyin TTS modeli yuklanadi)
    }

    // ---------- 3. Har bir part navbat bilan ----------
    let n = plans.len();
    for (i, plan) in plans.iter().enumerate() {
        let out = dir.join(format!("part_{:02}.mp4", i + 1));
        if p.parts[i].status == Status::Done && out.exists() {
            continue;
        }
        p.parts[i].status = Status::Running;
        p.status = Status::Running;
        let base_prog = 0.15 + 0.8 * i as f32 / n as f32;
        let span = 0.8 / n as f32;
        process_part(ctx, &mut p, i, plan, &media_path, &info, &work.join(format!("p{:02}", i + 1)), &out, &mut sep, base_prog, span)
            .await
            .with_context(|| format!("Part {}", i + 1))?;
        p.parts[i].status = Status::Done;
        p.parts[i].output = Some(out.to_string_lossy().into());
        ctx.update(&mut p, "part_done", base_prog + span);
    }

    // ---------- 4. Yakuniy birlashtirish ----------
    ctx.update(&mut p, "merge", 0.96);
    let final_out = dir.join(format!("{}_dublix.mp4", sanitize(&p.name)));
    let parts: Vec<PathBuf> = p.parts.iter().filter_map(|x| x.output.as_ref().map(PathBuf::from)).collect();
    let wavs: Vec<PathBuf> = (0..p.parts.len()).map(|i| work.join(format!("p{:02}", i + 1)).join("final_audio.wav")).collect();
    if parts.len() == 1 {
        std::fs::copy(&parts[0], &final_out)?;
    } else if wavs.iter().all(|w| w.exists()) {
        // partlar ulangan joyda uzilish bo'lmasin: audio bitta uzluksiz fayl qilib bir marta kodlanadi
        let full = work.join("full_audio.wav");
        join_part_audio(&parts, &wavs, &full).await?;
        media::concat_parts_with_audio(&parts, &full, &final_out, &work).await?;
        let _ = std::fs::remove_file(&full);
    } else {
        media::concat_parts(&parts, &final_out, &work).await?;
    }
    // tarjima subtitri (dublyaj qilingan video vaqtida)
    let srt_out = dir.join(format!("{}_dublix.srt", sanitize(&p.name)));
    if let Some(all) = merge_subs(&work, p.parts.len()) {
        std::fs::write(&srt_out, srt::format(&all))?;
    }
    let _ = std::fs::remove_file(work.join(BG_FULL));
    p.output = Some(final_out.to_string_lossy().into());
    p.status = Status::Done;
    ctx.update(&mut p, "done", 1.0);
    ctx.eng.stop_worker().await;
    Ok(())
}

/// "SRT olish": tayyor dublyaj videosi qaytadan SRT qilinadi (vaqtlar — 50/50 dan keyingi HAQIQIY holat),
/// matn esa tarjimadan olinadi (lokal model so'zlarni xato eshitishi mumkin; to'g'ri matn bizda bor).
/// Whisper so'zlari tarjima gaplariga `align::cut_points` bilan moslanadi; moslanmagan gap qo'shnilaridan hisoblanadi.
pub async fn final_srt(eng: &Engines, base: &Path, id: &str, progress: impl Fn(f32) + Send + Sync) -> Result<PathBuf> {
    let p = project::load(base, id)?;
    let out = PathBuf::from(p.output.clone().ok_or_else(|| anyhow::anyhow!("NOT_READY"))?);
    let dest = out.with_extension("srt");
    let work = project::dir(base, id).join("work");
    // tarjima gaplari, butun video bo'yicha tartibda
    let mut texts: Vec<String> = vec![];
    let mut approx: Vec<(i64, i64)> = vec![];
    let quick = merge_subs(&work, p.parts.len()).unwrap_or_default();
    for i in 0..p.parts.len() {
        let tr = work.join(format!("p{:02}", i + 1)).join("translated.srt");
        for sg in srt::parse(&std::fs::read_to_string(&tr).with_context(|| format!("part {} tarjimasi yo'q", i + 1))?) {
            if !sg.text.trim().is_empty() && sg.text.trim() != "…" {
                texts.push(sg.text);
            }
        }
    }
    for q in &quick {
        approx.push((q.start_ms, q.end_ms));
    }
    let mp3 = work.join("final_for_srt.mp3");
    media::audio_for_stt(&out, &mp3, None, None).await?;
    let audio_ms = media::probe(&out).await?.duration_ms;
    let t = eng.transcribe(&mp3, Some(&p.target_lang), None, progress).await?;
    let _ = std::fs::remove_file(&mp3);
    let cuts = align::cut_points(&t.words, &texts, audio_ms);
    let segs = place_subtitles(&texts, &cuts, &approx, audio_ms);
    std::fs::write(&dest, srt::format(&segs))?;
    Ok(dest)
}

/// Moslangan vaqtlar + moslanmaganlar uchun: tezkor subtitr vaqti (bo'lsa) yoki qo'shnilar orasida matn uzunligiga qarab.
pub fn place_subtitles(texts: &[String], cuts: &[Option<(i64, i64)>], approx: &[(i64, i64)], audio_ms: i64) -> Vec<srt::Seg> {
    let n = texts.len();
    let mut t: Vec<Option<(i64, i64)>> = cuts.to_vec();
    t.resize(n, None);
    let mut k = 0;
    while k < n {
        if t[k].is_some() {
            k += 1;
            continue;
        }
        let a = k;
        while k < n && t[k].is_none() {
            k += 1;
        }
        let from = (0..a).rev().find_map(|q| t[q].map(|c| c.1)).unwrap_or(0);
        let to = t.get(k).copied().flatten().map(|c| c.0).unwrap_or(audio_ms).max(from);
        let use_approx = approx.len() == n && (a..k).all(|q| approx[q].0 >= from && approx[q].1 <= to);
        let w: Vec<i64> = (a..k).map(|q| texts[q].chars().count().max(1) as i64).collect();
        let total: i64 = w.iter().sum();
        let mut acc = 0;
        for (j, q) in (a..k).enumerate() {
            if use_approx {
                t[q] = Some(approx[q]);
            } else {
                let s = from + (to - from) * acc / total;
                acc += w[j];
                t[q] = Some((s, from + (to - from) * acc / total));
            }
        }
    }
    texts
        .iter()
        .zip(t)
        .map(|(x, c)| {
            let (a, b) = c.unwrap_or((0, 0));
            srt::Seg { start_ms: a, end_ms: b.max(a + 300), text: x.clone(), speaker: None }
        })
        .collect()
}

/// Loyiha uchun kerakli modellar (localmodels id'lari).
pub fn required_models(p: &Project) -> Vec<&'static str> {
    let mut v = vec!["whisper"];
    if p.diarize {
        v.push("diarization");
    }
    if matches!(p.tts.as_str(), "chatterbox" | "kokoro" | "gapiring") {
        v.extend(["engine", crate::engines::tts_model(&p.tts, &p.target_lang)]);
    }
    if crate::engines::vc_id(&p.vc) == "seed-vc" {
        v.extend(["engine", "seed-vc"]);
    }
    v.dedup();
    v
}

/// Klon va STS uchun har bir gapiruvchining TOZA ovozi (musiqa/fon ajratilgan): eng uzun gaplaridan ~12 soniya.
async fn build_references(ctx: &Ctx, p: &mut Project, segs: &[srt::Seg], media_path: &Path, rdir: &Path, sep: &mut Option<Separator>) -> Result<()> {
    std::fs::create_dir_all(rdir)?;
    let ids: Vec<String> = p.speakers.iter().map(|s| s.id.clone()).collect();
    for id in ids {
        ctx.check()?;
        let mine: Vec<&srt::Seg> = segs.iter().filter(|g| !p.diarize || g.speaker.as_deref().unwrap_or("speaker_0") == id).collect();
        let pick = reference_segments(&mine, REF_TARGET_MS);
        if pick.is_empty() {
            continue;
        }
        // tanlangan gaplar ketma-ket bitta audio (orasida qisqa jimlik), keyin vokal ajratiladi
        let mut pcm: Vec<f32> = vec![];
        for (k, g) in pick.iter().enumerate() {
            let f = rdir.join(format!("_{k}.wav"));
            media::audio_wav(media_path, &f, (g.start_ms - 60).max(0), g.end_ms - g.start_ms + 120, 1).await?;
            pcm.extend(mixdown::read_wav(&f)?);
            pcm.extend(std::iter::repeat_n(0.0, mixdown::ms_to_samples(150)));
            let _ = std::fs::remove_file(f);
        }
        if sep.is_none() {
            let (rt, m) = (ctx.runtime_lib.clone(), ctx.model.clone());
            *sep = Some(tokio::task::spawn_blocking(move || Separator::new(&rt, &m)).await??);
        }
        let mut s = sep.take().unwrap();
        let (s, res) = tokio::task::spawn_blocking(move || {
            let r = s.vocals(&pcm, &pcm, |_| {});
            (s, r)
        })
        .await?;
        *sep = Some(s);
        let (vl, vr) = res?;
        let voc: Vec<f32> = vl.iter().zip(&vr).map(|(a, b)| (a + b) * 0.5).collect();
        let out = rdir.join(format!("{}.wav", sanitize(&id)));
        mixdown::write_wav(&out, &normalize_peak(&voc, 0.9))?;
        if let Some(sp) = p.speakers.iter_mut().find(|x| x.id == id) {
            sp.reference = Some(out.to_string_lossy().into());
        }
        ctx.eng.note(&format!("{id}: ovoz namunasi tayyor ({} gap, {:.1} s)", pick.len(), voc.len() as f32 / mixdown::SAMPLE_RATE as f32));
    }
    Ok(())
}

const REF_TARGET_MS: i64 = 12_000;

/// Namuna uchun gaplar: avval 2–12 s lik eng uzunlari, jami ~12 s bo'lguncha (vaqt tartibida qaytadi).
fn reference_segments<'a>(mine: &[&'a srt::Seg], target_ms: i64) -> Vec<&'a srt::Seg> {
    let mut c: Vec<&srt::Seg> = mine.iter().copied().filter(|g| (1500..=12_000).contains(&(g.end_ms - g.start_ms))).collect();
    if c.is_empty() {
        c = mine.to_vec();
    }
    c.sort_by_key(|g| std::cmp::Reverse(g.end_ms - g.start_ms));
    let mut out = vec![];
    let mut total = 0;
    for g in c {
        if total >= target_ms {
            break;
        }
        total += g.end_ms - g.start_ms;
        out.push(g);
    }
    out.sort_by_key(|g| g.start_ms);
    out
}

fn normalize_peak(x: &[f32], peak: f32) -> Vec<f32> {
    let m = x.iter().fold(0.0f32, |a, v| a.max(v.abs()));
    if m < 1e-4 {
        return x.to_vec();
    }
    x.iter().map(|v| v * peak / m).collect()
}

/// Partlarning audiosini bitta uzluksiz WAV'ga yozadi (har biri o'z videosi uzunligiga keltiriladi — sinxron saqlanadi).
async fn join_part_audio(parts: &[PathBuf], wavs: &[PathBuf], out: &Path) -> Result<()> {
    let spec = hound::WavSpec { channels: 2, sample_rate: mixdown::SAMPLE_RATE, bits_per_sample: 32, sample_format: hound::SampleFormat::Float };
    let mut w = hound::WavWriter::create(out, spec)?;
    for (mp4, wav) in parts.iter().zip(wavs) {
        let dur = media::probe(mp4).await?.duration_ms;
        let want = mixdown::ms_to_samples(dur);
        let (l, r) = read_stereo(wav)?;
        for k in 0..want {
            w.write_sample(l.get(k).copied().unwrap_or(0.0))?;
            w.write_sample(r.get(k).copied().unwrap_or(0.0))?;
        }
    }
    w.finalize()?;
    Ok(())
}

/// Speakerlar ro'yxati (ko'p gapirganidan boshlab).
fn collect_speakers(segs: &[srt::Seg]) -> Vec<Speaker> {
    let mut m: std::collections::BTreeMap<String, (usize, i64)> = Default::default();
    for g in segs {
        let e = m.entry(g.speaker.clone().unwrap_or_else(|| "speaker_0".into())).or_default();
        e.0 += 1;
        e.1 += g.end_ms - g.start_ms;
    }
    let mut v: Vec<Speaker> = m
        .into_iter()
        .map(|(id, (lines, ms))| Speaker { id, sample: None, reference: None, lines, seconds: ms as f32 / 1000.0 })
        .collect();
    v.sort_by(|a, b| b.seconds.partial_cmp(&a.seconds).unwrap());
    v
}

/// Partlar subtitrlarini bitta ro'yxatga (har part o'z boshidan siljitiladi).
pub fn merge_subs(work: &Path, parts: usize) -> Option<Vec<srt::Seg>> {
    let mut all = vec![];
    let mut off = 0i64;
    for i in 0..parts {
        let v: Value = serde_json::from_slice(&std::fs::read(work.join(format!("p{:02}", i + 1)).join("subs.json")).ok()?).ok()?;
        let subs: Vec<srt::Seg> = serde_json::from_value(v.get("subs")?.clone()).ok()?;
        for mut s in subs {
            s.start_ms += off;
            s.end_ms += off;
            all.push(s);
        }
        off += v.get("total_ms")?.as_i64()?;
    }
    Some(all)
}

/// Avtomatik/qo'lda rejim: bitta ovoz (hamma gaplar).
fn one_speaker(segs: &[srt::Seg]) -> Vec<Speaker> {
    let ms: i64 = segs.iter().map(|g| g.end_ms - g.start_ms).sum();
    vec![Speaker { id: "speaker_0".into(), sample: None, reference: None, lines: segs.len(), seconds: ms as f32 / 1000.0 }]
}

/// Speakerning tinglash uchun eng mos gapi: ~6 soniyaga yaqin (2–12 s), bo'lmasa eng uzuni.
fn pick_sample<'a>(segs: &'a [srt::Seg], id: Option<&str>) -> Option<&'a srt::Seg> {
    let mine: Vec<&srt::Seg> = segs.iter().filter(|g| id.map(|i| g.speaker.as_deref().unwrap_or("speaker_0") == i).unwrap_or(true)).collect();
    mine.iter()
        .filter(|g| (2000..=12000).contains(&(g.end_ms - g.start_ms)))
        .min_by_key(|g| ((g.end_ms - g.start_ms) - 6000).abs())
        .or_else(|| mine.iter().max_by_key(|g| g.end_ms - g.start_ms))
        .copied()
}

fn sanitize(s: &str) -> String {
    let t: String = s.chars().map(|c| if c.is_alphanumeric() || c == '-' || c == '_' { c } else { '_' }).collect();
    let t = t.trim_matches('_').chars().take(60).collect::<String>();
    if t.is_empty() { "video".into() } else { t }
}

#[allow(clippy::too_many_arguments)]
async fn process_part(
    ctx: &Ctx,
    p: &mut Project,
    i: usize,
    plan: &split::PartPlan,
    media_path: &Path,
    info: &media::Probe,
    work: &Path,
    out: &Path,
    sep: &mut Option<Separator>,
    base: f32,
    span: f32,
) -> Result<()> {
    std::fs::create_dir_all(work)?;
    let part_len = plan.end_ms - plan.start_ms;
    let prog = |x: f32| base + span * x;

    // b) tarjima (vaqtga mos)
    ctx.update(p, "translate", prog(0.25));
    let tr_srt = work.join("translated.srt");
    let mut tsegs: Vec<srt::Seg> = if tr_srt.exists() {
        srt::parse(&std::fs::read_to_string(&tr_srt)?)
    } else {
        // tarjimani foydalanuvchi o'zi qiladi: prompt -> ChatGPT / Gemini / DeepSeek / Claude -> natijani qaytaradi
        return Err(wait_for(ctx, p, "translation", Some(i)));
    };
    if tsegs.len() != plan.segs.len() {
        bail!("tarjima segmentlari soni mos emas");
    }
    for (t, s) in tsegs.iter_mut().zip(&plan.segs) {
        t.speaker = s.speaker.clone();
    }
    // ovozni foydalanuvchi o'zi yasab, faylni beradi
    if p.tts == "upload" && !manual_audio_ready(p, work) {
        return Err(wait_for(ctx, p, "audio", Some(i)));
    }
    ctx.check()?;



    // a) part audiosi + vokal/fon ajratish (foydalanuvchi fonni xohlamasa — o'tkazib yuboriladi)
    let bg_path = work.join("background.wav");
    if p.keep_background {
        ctx.update(p, "separate", prog(0.0));
    }
    if !bg_path.exists() && !p.keep_background {
        write_stereo(&bg_path, &vec![0.0; mixdown::ms_to_samples(part_len)], &vec![0.0; mixdown::ms_to_samples(part_len)])?;
    }
    // SRT oldidan butun audio ajratilgan bo'lsa — fon o'sha fayldan aniq kesib olinadi (model qayta ishlamaydi)
    let bg_full = work.parent().map(|w| w.join(BG_FULL)).filter(|f| f.exists());
    if !bg_path.exists() {
        if let Some(full) = &bg_full {
            let (l, r) = read_stereo_range(full, mixdown::ms_to_samples(plan.start_ms), mixdown::ms_to_samples(part_len))?;
            write_stereo(&bg_path, &l, &r)?;
        }
    }
    if !bg_path.exists() {
        let mix_wav = work.join("mix.wav");
        media::audio_wav(media_path, &mix_wav, plan.start_ms, part_len, 2).await?;
        let (l, r) = read_stereo(&mix_wav)?;
        if sep.is_none() {
            let (rt, m) = (ctx.runtime_lib.clone(), ctx.model.clone());
            *sep = Some(tokio::task::spawn_blocking(move || Separator::new(&rt, &m)).await??);
        }
        let mut s = sep.take().unwrap();
        let emit = ctx.emit.clone();
        let pid = p.id.clone();
        let cancel = ctx.cancel.clone();
        let (s, res) = tokio::task::spawn_blocking(move || {
            let res = s.vocals(&l, &r, |x| {
                if !cancel.load(Ordering::Relaxed) {
                    emit(json!({"id": pid, "stage": "separate", "progress": base + span * 0.2 * x}));
                }
            });
            let res = res.map(|(vl, vr)| {
                let bl: Vec<f32> = l.iter().zip(&vl).map(|(a, b)| a - b).collect();
                let br: Vec<f32> = r.iter().zip(&vr).map(|(a, b)| a - b).collect();
                (bl, br)
            });
            (s, res)
        })
        .await?;
        // vokal modeli xotirada qolmasin: keyingi bosqichda TTS/Whisper modellari yuklanadi (8 GB'li kompyuterlar)
        drop(s);
        *sep = None;
        let (bl, br) = res?;
        write_stereo(&bg_path, &bl, &br)?;
        let _ = std::fs::remove_file(&mix_wav);
    }
    ctx.check()?;

    // c) TTS (to'liq matn, kerak bo'lsa bo'laklab) + qayta SRT + segmentlarga kesish
    ctx.update(p, "tts", prog(0.35));
    let clips = tts_clips(ctx, p, &tsegs, work, |x| prog(0.35 + 0.35 * x)).await?;
    ctx.check()?;

    // d) vaqt chizig'i (0.5x..1.5x: faqat audio, aks holda 50/50)
    ctx.update(p, "sync", prog(0.72));
    let lens: Vec<i64> = clips.iter().map(|c| (c.len() as i64 * 1000) / mixdown::SAMPLE_RATE as i64).collect();
    let tl = timeline::build(part_len, &tsegs, &lens);

    // ovoz bo'laklari: tezlik va aniq uzunlik
    let mut placed: Vec<(i64, Vec<f32>)> = Vec::with_capacity(clips.len());
    for (pl, clip) in tl.placements.iter().zip(clips.iter()) {
        if clip.is_empty() {
            continue;
        }
        let target = mixdown::ms_to_samples(pl.target_ms);
        let mut pcm = if (pl.audio_tempo - 1.0).abs() < 0.01 {
            clip.clone()
        } else {
            let a = work.join("c_in.wav");
            let b = work.join("c_out.wav");
            mixdown::write_wav_f32(&a, clip, 1)?;
            media::tempo_wav(&a, &b, pl.audio_tempo).await?;
            mixdown::read_wav(&b)?
        };
        fade(&mut pcm);
        if pcm.len() > target {
            pcm.truncate(target);
            fade_out(&mut pcm);
        } else if pcm.len() < target {
            pcm.resize(target, 0.0);
        }
        placed.push((pl.out_start_ms, pcm));
    }
    let voice = mixdown::mix(tl.total_ms, &placed);
    // subtitr: dublyaj qilingan video vaqtida (part boshiga nisbatan)
    let subs: Vec<srt::Seg> = tl
        .placements
        .iter()
        .zip(tsegs.iter())
        .filter(|(_, s)| !s.text.trim().is_empty() && s.text.trim() != "…")
        .map(|(pl, s)| srt::Seg { start_ms: pl.out_start_ms, end_ms: pl.out_start_ms + pl.target_ms, text: s.text.clone(), speaker: None })
        .collect();
    std::fs::write(work.join("subs.json"), serde_json::to_vec(&json!({"total_ms": tl.total_ms, "subs": subs}))?)?;
    ctx.check()?;

    // e) fon ovozi: video bilan bir xil cho'ziladi/qisqaradi
    let (bl, br) = read_stereo(&bg_path)?;
    let total = mixdown::ms_to_samples(tl.total_ms);
    let mut out_l = Vec::with_capacity(total);
    let mut out_r = Vec::with_capacity(total);
    let mut joins: Vec<usize> = vec![]; // tezligi o'zgargan bo'lak chegaralari
    let mut prev_tempo = 1.0f64;
    for piece in &tl.pieces {
        if !out_l.is_empty() && ((piece.tempo - 1.0).abs() > 1e-6 || (prev_tempo - 1.0).abs() > 1e-6) {
            joins.push(out_l.len());
        }
        prev_tempo = piece.tempo;
        let a = mixdown::ms_to_samples(piece.src_start_ms).min(bl.len());
        let b = mixdown::ms_to_samples(piece.src_end_ms).min(bl.len());
        let want = mixdown::ms_to_samples(piece.out_ms);
        let (mut sl, mut sr) = (bl[a..b].to_vec(), br[a..b].to_vec());
        if (piece.tempo - 1.0).abs() > 1e-6 && b > a {
            let tin = work.join("bg_in.wav");
            let tout = work.join("bg_out.wav");
            write_stereo(&tin, &sl, &sr)?;
            media::tempo_wav(&tin, &tout, piece.tempo).await?;
            (sl, sr) = read_stereo(&tout)?;
        }
        sl.resize(want, 0.0);
        sr.resize(want, 0.0);
        out_l.extend(sl);
        out_r.extend(sr);
    }
    out_l.resize(total, 0.0);
    out_r.resize(total, 0.0);
    // bo'laklar ulangan joyda chertish chiqmasin: 10 ms silliq chiqish/kirish
    for &j in &joins {
        smooth_join(&mut out_l, j);
        smooth_join(&mut out_r, j);
    }
    for k in 0..total {
        let v = voice.get(k).copied().unwrap_or(0.0);
        out_l[k] = soft_limit(out_l[k] + v);
        out_r[k] = soft_limit(out_r[k] + v);
    }
    let audio = work.join("final_audio.wav");
    write_stereo(&audio, &out_l, &out_r)?;
    ctx.check()?;

    // f) video: bo'laklar (kadrlar soni yig'ma hisoblanadi — siljish bo'lmaydi)
    ctx.update(p, "render", prog(0.8));
    // kadr sanog'i aniq kadr tezligi bilan (yaxlitlangan 29.97 emas, 30000/1001)
    let fps = media::exact_fps(info.fps).1;
    let mut files = Vec::new();
    let mut cum_ms = 0i64;
    let mut cum_frames = 0u64;
    let np = tl.pieces.len();
    for (k, piece) in tl.pieces.iter().enumerate() {
        cum_ms += piece.out_ms;
        let want = ((cum_ms as f64 / 1000.0) * fps).round() as u64;
        let frames = want.saturating_sub(cum_frames);
        if frames == 0 {
            continue;
        }
        cum_frames = want;
        let f = work.join(format!("v{k:04}.mp4"));
        if info.has_video {
            media::video_piece(media_path, &f, plan.start_ms + piece.src_start_ms,
                               piece.src_end_ms - piece.src_start_ms, piece.out_ms, fps, frames).await?;
        } else {
            media::black_piece(&f, piece.out_ms, fps, frames).await?;
        }
        files.push(f);
        ctx.check()?;
        (ctx.emit)(json!({"id": p.id, "stage": "render", "progress": prog(0.8 + 0.18 * (k + 1) as f32 / np as f32)}));
    }
    media::assemble(&files, &audio, out, work).await?;
    for f in files {
        let _ = std::fs::remove_file(f);
    }
    Ok(())
}

/// TTS -> (klon/STS) -> qayta SRT (so'z vaqtlari) -> har bir tarjima segmenti uchun audio bo'lak (mono 44.1 kHz).
///  * edge / chatterbox: har bir ovoz (klon yoki STS bo'lsa — har bir gapiruvchi) gaplari jamlanib, ~2500 belgilik bo'laklarda
///  * upload: foydalanuvchi bergan audio fayl; STS tanlangan bo'lsa keyin har bir gapiruvchi o'z ovoziga o'tkaziladi
async fn tts_clips(ctx: &Ctx, p: &Project, segs: &[srt::Seg], work: &Path, prog: impl Fn(f32) -> f32) -> Result<Vec<Vec<f32>>> {
    let cache = work.join("clips.json");
    if let Ok(b) = std::fs::read(&cache) {
        if let Ok(v) = serde_json::from_slice::<Vec<Vec<f32>>>(&b) {
            if v.len() == segs.len() {
                return Ok(v);
            }
        }
    }
    let mut clips: Vec<Vec<f32>> = vec![vec![]; segs.len()];
    let speaker_of = |k: usize| -> String { if p.diarize { segs[k].speaker.clone().unwrap_or_else(|| "speaker_0".into()) } else { "speaker_0".into() } };
    let reference = |sp: &str| -> Option<PathBuf> {
        p.speakers.iter().find(|x| x.id == sp).and_then(|x| x.reference.clone()).map(PathBuf::from).filter(|f| f.exists())
    };
    let vc_on = p.vc != "none";

    if p.upload_per_speaker() {
        // har bir gapiruvchining o'z audiosi: o'sha gapiruvchi gaplari bo'yicha qayta SRT -> kesish (sxema o'sha)
        let by = part_speakers(p, segs);
        let nb = by.len();
        for (bi, (sp, idxs)) in by.into_iter().enumerate() {
            let audio = manual_audio_for(work, Some(&sp)).ok_or_else(|| anyhow::anyhow!("audio fayl topilmadi: {sp}"))?;
            let (pcm, cuts) = cut_audio(ctx, p, segs, &idxs, &audio, work, &format!("manual_{bi}")).await?;
            fill_with_gaps(&mut clips, &idxs, &cuts, &pcm, segs);
            (ctx.emit)(json!({"id": p.id, "stage": "tts", "progress": prog(0.2 + 0.6 * (bi + 1) as f32 / nb as f32)}));
        }
        let _ = std::fs::write(&cache, serde_json::to_vec(&clips)?);
        return Ok(clips);
    }
    if p.tts == "upload" {
        let audio = manual_audio(work).ok_or_else(|| anyhow::anyhow!("audio fayl topilmadi"))?;
        let idx: Vec<usize> = (0..segs.len()).collect();
        (ctx.emit)(json!({"id": p.id, "stage": "tts", "progress": prog(0.2)}));
        let (pcm, cuts) = cut_audio(ctx, p, segs, &idx, &audio, work, "manual").await?;
        fill_with_gaps(&mut clips, &idx, &cuts, &pcm, segs);
        if vc_on {
            // har bir gapiruvchining gaplari bitta trek -> o'z ovoziga -> qayta SRT -> kesish
            let mut by: Vec<(String, Vec<usize>)> = vec![];
            for k in 0..segs.len() {
                let sp = speaker_of(k);
                match by.iter_mut().find(|(x, _)| *x == sp) {
                    Some((_, l)) => l.push(k),
                    None => by.push((sp, vec![k])),
                }
            }
            let nb = by.len();
            // 1) hamma gapiruvchilar o'z ovoziga (Dvigatel)  2) Dvigatel to'xtatiladi  3) qayta SRT va kesish (Whisper)
            let mut done: Vec<(usize, Vec<usize>, PathBuf)> = vec![];
            for (bi, (sp, idxs)) in by.into_iter().enumerate() {
                let Some(r) = reference(&sp) else { continue };
                let gap = vec![0.0f32; mixdown::ms_to_samples(350)];
                let mut track: Vec<f32> = vec![];
                for &k in &idxs {
                    track.extend_from_slice(&clips[k]);
                    track.extend_from_slice(&gap);
                }
                let src = work.join(format!("vc_src_{bi}.wav"));
                let out = work.join(format!("vc_out_{bi}.wav"));
                mixdown::write_wav(&src, &track)?;
                ctx.eng.vc(&p.vc, &src, &r, &out).await?;
                (ctx.emit)(json!({"id": p.id, "stage": "tts", "progress": prog(0.3 + 0.4 * (bi + 1) as f32 / nb as f32)}));
                done.push((bi, idxs, out));
            }
            ctx.eng.stop_worker().await;
            for (bi, idxs, out) in done {
                let (pcm2, cuts2) = cut_audio(ctx, p, segs, &idxs, &out, work, &format!("vc_{bi}")).await?;
                for (pos, &k) in idxs.iter().enumerate() {
                    if let Some((a, b)) = cuts2[pos] {
                        clips[k] = trim_silence(&pcm2[a..b]);
                    } // kesib bo'lmasa — o'zgartirilmagan bo'lagi qoladi
                }
            }
        }
        let _ = std::fs::write(&cache, serde_json::to_vec(&clips)?);
        return Ok(clips);
    }

    // har bir segmentning ovozi (gapiruvchisiga tanlangan)
    let default_voice = p.voices.get("speaker_0").or_else(|| p.voices.values().next()).cloned().unwrap_or_default();
    let seg_voice: Vec<String> = (0..segs.len()).map(|k| p.voices.get(&speaker_of(k)).cloned().unwrap_or_else(|| default_voice.clone())).collect();
    // klon yoki STS: bir xil ovoz tanlangan bo'lsa ham har bir gapiruvchi alohida (namunasi boshqa)
    let per_speaker = vc_on || (p.tts == "chatterbox" && seg_voice.iter().any(|v| v == "clone"));
    let keys: Vec<String> = (0..segs.len()).map(|k| if per_speaker { format!("{}\u{1}{}", seg_voice[k], speaker_of(k)) } else { seg_voice[k].clone() }).collect();
    let jobs = voice_jobs(segs, &keys);

    // 1) hamma bo'laklar ovozga (+ STS)  2) Dvigatel to'xtatiladi (xotira)  3) har bir bo'lak qayta SRT va kesish
    let nj = jobs.len();
    // Dvigateldagi modellar (keyin xotiradan bo'shatiladi — Whisper uchun joy)
    let uses_engine = matches!(p.tts.as_str(), "chatterbox" | "kokoro" | "gapiring") || vc_on;
    let mut made: Vec<PathBuf> = Vec::with_capacity(nj);
    for (ji, idxs) in jobs.iter().enumerate() {
        let k0 = idxs[0];
        let (voice, sp) = (seg_voice[k0].clone(), speaker_of(k0));
        let r = reference(&sp);
        let raw = work.join(format!("tts_{ji}.audio"));
        let text: Vec<String> = idxs.iter().map(|&k| segs[k].text.clone()).collect();
        ctx.eng.tts(&p.tts, &text.join("\n"), &voice, &p.target_lang, r.as_deref(), &raw).await?;
        ctx.check()?;
        made.push(raw);
        (ctx.emit)(json!({"id": p.id, "stage": "tts", "progress": prog(0.5 * (ji + 1) as f32 / nj as f32)}));
    }
    // STS hamma bo'laklarga TTS'dan KEYIN (Dvigatelda model bir marta almashadi)
    if vc_on {
        for (ji, idxs) in jobs.iter().enumerate() {
            if let Some(r) = reference(&speaker_of(idxs[0])) {
                let out = work.join(format!("tts_{ji}_vc.wav"));
                ctx.eng.vc(&p.vc, &made[ji], &r, &out).await?;
                made[ji] = out;
            }
            (ctx.emit)(json!({"id": p.id, "stage": "tts", "progress": prog(0.5 + 0.2 * (ji + 1) as f32 / nj as f32)}));
        }
    }
    if uses_engine {
        ctx.eng.stop_worker().await;
    }
    for (ji, idxs) in jobs.iter().enumerate() {
        let r = reference(&speaker_of(idxs[0]));
        let (pcm, cuts) = cut_audio(ctx, p, segs, idxs, &made[ji], work, &format!("tts_{ji}")).await?;
        for (pos, &k) in idxs.iter().enumerate() {
            match cuts[pos] {
                Some((a, b)) => clips[k] = trim_silence(&pcm[a..b]),
                None => {
                    // kesib bo'lmadi: shu segmentni alohida yaratamiz
                    let one = work.join(format!("tts_{ji}_{pos}.audio"));
                    ctx.eng.tts(&p.tts, &segs[k].text, &seg_voice[k], &p.target_lang, r.as_deref(), &one).await?;
                    let one = if vc_on && r.is_some() {
                        let o = work.join(format!("tts_{ji}_{pos}_vc.wav"));
                        ctx.eng.vc(&p.vc, &one, r.as_deref().unwrap(), &o).await?;
                        o
                    } else {
                        one
                    };
                    let w1 = work.join(format!("tts_{ji}_{pos}.wav"));
                    media::to_mono_wav(&one, &w1).await?;
                    clips[k] = trim_silence(&mixdown::read_wav(&w1)?);
                }
            }
        }
        (ctx.emit)(json!({"id": p.id, "stage": "tts", "progress": prog(0.7 + 0.3 * (ji + 1) as f32 / nj as f32)}));
    }
    if uses_engine {
        ctx.eng.stop_worker().await;
    }
    let _ = std::fs::write(&cache, serde_json::to_vec(&clips)?);
    Ok(clips)
}

/// Ovoz bo'yicha guruhlar, har ovoz ichida ~2500 belgilik bo'laklar (har bo'lak bitta ovozda).
fn voice_jobs(segs: &[srt::Seg], voice: &[String]) -> Vec<Vec<usize>> {
    let mut by_voice: Vec<(String, Vec<usize>)> = vec![];
    for k in 0..segs.len() {
        match by_voice.iter_mut().find(|(x, _)| *x == voice[k]) {
            Some((_, list)) => list.push(k),
            None => by_voice.push((voice[k].clone(), vec![k])),
        }
    }
    let mut jobs = vec![];
    for (_, idxs) in by_voice {
        let mut cur: Vec<usize> = vec![];
        let mut chars = 0;
        for k in idxs {
            if chars > 0 && chars + segs[k].text.len() > TTS_CHUNK_CHARS {
                jobs.push(std::mem::take(&mut cur));
                chars = 0;
            }
            chars += segs[k].text.len() + 1;
            cur.push(k);
        }
        if !cur.is_empty() {
            jobs.push(cur);
        }
    }
    jobs
}

/// Audio -> mono WAV -> qayta SRT (Whisper, so'z vaqtlari) -> har bir segment uchun namuna oralig'i.
async fn cut_audio(
    ctx: &Ctx,
    p: &Project,
    segs: &[srt::Seg],
    idxs: &[usize],
    raw: &Path,
    work: &Path,
    tag: &str,
) -> Result<(Vec<f32>, Vec<Option<(usize, usize)>>)> {
    let wav = work.join(format!("{tag}.wav"));
    media::to_mono_wav(raw, &wav).await?;
    let pcm = mixdown::read_wav(&wav)?;
    let audio_ms = pcm.len() as i64 * 1000 / mixdown::SAMPLE_RATE as i64;
    // SRT'ga AYNAN kesiladigan audio beriladi (FLAC = yo'qotishsiz; mp3 boshidagi kechikish bo'lmaydi)
    let flac = work.join(format!("{tag}.flac"));
    media::wav_to_flac(&wav, &flac).await?;
    ctx.check()?;
    let t = ctx.eng.transcribe(&flac, Some(&p.target_lang), None, |_| {}).await?;
    let texts: Vec<String> = idxs.iter().map(|&k| segs[k].text.clone()).collect();
    let ms = align::snap_to_silence(&align::cut_points(&t.words, &texts, audio_ms), &pcm, mixdown::SAMPLE_RATE);
    let cuts = ms
        .into_iter()
        .map(|c| c.map(|(a, b)| (mixdown::ms_to_samples(a).min(pcm.len()), mixdown::ms_to_samples(b).min(pcm.len()))))
        .map(|c| c.filter(|(a, b)| b > a))
        .collect();
    Ok((pcm, cuts))
}

/// Qo'lda rejim: kesib bo'lmagan segmentlarni qo'shnilari orasidagi bo'shliqdan matn uzunligiga qarab olamiz.
fn fill_with_gaps(clips: &mut [Vec<f32>], idxs: &[usize], cuts: &[Option<(usize, usize)>], pcm: &[f32], segs: &[srt::Seg]) {
    let mut pos = 0;
    while pos < idxs.len() {
        if let Some((a, b)) = cuts[pos] {
            clips[idxs[pos]] = trim_silence(&pcm[a..b]);
            pos += 1;
            continue;
        }
        let run_start = pos;
        while pos < idxs.len() && cuts[pos].is_none() {
            pos += 1;
        }
        let from = (0..run_start).rev().find_map(|q| cuts[q].map(|c| c.1)).unwrap_or(0);
        let to = cuts.get(pos).copied().flatten().map(|c| c.0).unwrap_or(pcm.len()).max(from);
        let weights: Vec<usize> = (run_start..pos).map(|q| segs[idxs[q]].text.chars().count().max(1)).collect();
        let total: usize = weights.iter().sum();
        let mut acc = 0;
        for (w, q) in weights.iter().zip(run_start..pos) {
            let a = from + (to - from) * acc / total;
            acc += w;
            let b = from + (to - from) * acc / total;
            clips[idxs[q]] = trim_silence(&pcm[a..b]);
        }
    }
}

/// Chegaradan oshgan ovozni qattiq qirqish (xirillash) o'rniga yumshoq bosadi. Natija doim |x| < 1.
pub fn soft_limit(x: f32) -> f32 {
    const K: f32 = 0.9;
    let a = x.abs();
    if a <= K {
        x
    } else {
        x.signum() * (K + (1.0 - K) * ((a - K) / (1.0 - K)).tanh())
    }
}

/// `j` nuqtada ikki bo'lak ulangan: 10 ms silliq chiqish + 10 ms silliq kirish (chertish bo'lmasin).
pub fn smooth_join(x: &mut [f32], j: usize) {
    let n = mixdown::ms_to_samples(10);
    for i in 0..n {
        let g = i as f32 / n as f32;
        if j >= i + 1 && j - i - 1 < x.len() {
            x[j - i - 1] *= g;
        }
        if j + i < x.len() {
            x[j + i] *= g;
        }
    }
}

/// Bo'lak boshi/oxiridagi ortiqcha jimlikni olib tashlaydi (yumshoq undoshlar saqlanadi).
fn trim_silence(x: &[f32]) -> Vec<f32> {
    let th = 0.008;
    let a = x.iter().position(|v| v.abs() > th).unwrap_or(0);
    let b = x.iter().rposition(|v| v.abs() > th).map(|i| i + 1).unwrap_or(x.len());
    if b <= a {
        return vec![];
    }
    let pad = mixdown::ms_to_samples(35);
    x[a.saturating_sub(pad)..(b + pad).min(x.len())].to_vec()
}

fn fade(x: &mut [f32]) {
    let n = mixdown::ms_to_samples(12).min(x.len() / 2);
    for i in 0..n {
        let g = i as f32 / n as f32;
        x[i] *= g;
        let j = x.len() - 1 - i;
        x[j] *= g;
    }
}

fn fade_out(x: &mut [f32]) {
    let n = mixdown::ms_to_samples(12).min(x.len());
    for i in 0..n {
        let g = i as f32 / n as f32;
        let j = x.len() - 1 - i;
        x[j] *= g;
    }
}

/// Butun videoning foni (fon = aralash − vokal), partlar shundan kesib oladi.
const BG_FULL: &str = "background_full.wav";
/// Vokal ajratish bo'lagi (part o'lchami bilan bir xil — xotira avvalgidek) va bo'laklar ustma-ust tushadigan qism.
const SEP_CHUNK_MS: i64 = split::TARGET_MS;
const SEP_OVERLAP_MS: i64 = 2_000;

/// SRT'dan oldin: butun audio bo'laklab vokal/fonga ajratiladi va qayta ulanadi.
/// Whisper va diarizatsiya faqat toza vokalni eshitadi (musiqa, effekt, shovqin yo'q) — gap vaqtlari aniqroq,
/// demak partlarga kesish va 50/50 ham to'g'ri pauzaga tushadi. Fon saqlanadi (keyin partlarda ishlatiladi).
async fn clean_voice_for_stt(ctx: &Ctx, p: &mut Project, media_path: &Path, duration_ms: i64, work: &Path) -> Result<PathBuf> {
    let mp3 = work.join("full_vocals.mp3");
    let bg_full = work.join(BG_FULL);
    if mp3.exists() && (bg_full.exists() || !p.keep_background) {
        return Ok(mp3);
    }
    ctx.update(p, "separate", 0.1);
    let mix = work.join("mix_full.wav");
    media::audio_wav(media_path, &mix, 0, duration_ms + 1_000, 2).await?;
    ctx.check()?;
    let vocals = work.join("vocals_full.wav");
    let bg_tmp = work.join("background_full.part.wav");
    let (rt, model) = (ctx.runtime_lib.clone(), ctx.model.clone());
    let (emit, pid, cancel) = (ctx.emit.clone(), p.id.clone(), ctx.cancel.clone());
    let keep_bg = p.keep_background;
    let (mix2, voc2, bg2) = (mix.clone(), vocals.clone(), bg_tmp.clone());
    let peak = tokio::task::spawn_blocking(move || -> Result<f32> {
        let mut sep = Separator::new(&rt, &model)?;
        separate_chunked(
            &mix2,
            &voc2,
            keep_bg.then_some(bg2.as_path()),
            mixdown::ms_to_samples(SEP_CHUNK_MS),
            mixdown::ms_to_samples(SEP_OVERLAP_MS),
            |l, r| sep.vocals(l, r, |_| {}),
            |x| emit(json!({"id": pid, "stage": "separate", "progress": 0.1 + 0.02 * x})),
            || cancel.load(Ordering::Relaxed),
        )
        // sep shu yerda yo'qoladi — Whisper yuklanishidan oldin xotira bo'shaydi
    })
    .await??;
    let _ = std::fs::remove_file(&mix);
    ctx.check()?;
    if keep_bg {
        std::fs::rename(&bg_tmp, &bg_full)?;
    }
    // ajratilgan vokal ko'pincha past chiqadi — Whisper past ovozda gapni takrorlab yuboradi: balandlik ko'tariladi
    media::audio_for_stt_gain(&vocals, &mp3, stt_gain_db(peak)).await?;
    let _ = std::fs::remove_file(&vocals);
    Ok(mp3)
}

/// `mix` (stereo WAV) bo'laklab ajratiladi: har bo'lak oldingisi bilan `overlap` namuna ustma-ust olinadi va vokal
/// u yerda chiziqli silliq o'tadi (ulangan joyda sakrash bo'lmaydi). Chiqish: mono vokal (16 bit) va ixtiyoriy
/// stereo fon (float, fon = aralash − vokal — partdagi formula bilan bir xil). Uzunlik aralash bilan aynan teng.
#[allow(clippy::too_many_arguments)]
fn separate_chunked(
    mix: &Path,
    vocals_out: &Path,
    bg_out: Option<&Path>,
    chunk: usize,
    overlap: usize,
    mut sep: impl FnMut(&[f32], &[f32]) -> Result<(Vec<f32>, Vec<f32>)>,
    mut progress: impl FnMut(f32),
    canceled: impl Fn() -> bool,
) -> Result<f32> {
    let mut rd = hound::WavReader::open(mix)?;
    let spec = rd.spec();
    let ch = spec.channels as usize;
    let n = rd.duration() as usize;
    let vspec = hound::WavSpec { channels: 1, sample_rate: spec.sample_rate, bits_per_sample: 16, sample_format: hound::SampleFormat::Int };
    let mut vw = hound::WavWriter::create(vocals_out, vspec)?;
    let bspec = hound::WavSpec { channels: 2, sample_rate: spec.sample_rate, bits_per_sample: 32, sample_format: hound::SampleFormat::Float };
    let mut bw = match bg_out {
        Some(p) => Some(hound::WavWriter::create(p, bspec)?),
        None => None,
    };
    let chunk = chunk.max(overlap * 2).max(1);
    // `hold`: oldingi bo'lakning oxirgi `overlap` vokali — [written, written + hold.len()) oralig'i, hali yozilmagan
    let mut hold: Option<(Vec<f32>, Vec<f32>)> = None;
    let mut written = 0usize;
    let mut peak = 0f32;
    let max = (1i64 << (spec.bits_per_sample.max(1) - 1)) as f32;
    while written < n {
        if canceled() {
            bail!("CANCELED");
        }
        let pre = hold.as_ref().map(|h| h.0.len()).unwrap_or(0);
        let a = written;
        let e = (a + pre + chunk).min(n);
        rd.seek(a as u32)?;
        let mut l = Vec::with_capacity(e - a);
        let mut r = Vec::with_capacity(e - a);
        {
            let mut it: Box<dyn Iterator<Item = f32>> = match spec.sample_format {
                hound::SampleFormat::Float => Box::new(rd.samples::<f32>().map(|x| x.unwrap_or(0.0))),
                hound::SampleFormat::Int => Box::new(rd.samples::<i32>().map(move |x| x.map(|v| v as f32 / max).unwrap_or(0.0))),
            };
            for _ in a..e {
                let x0 = it.next().unwrap_or(0.0);
                let x1 = if ch > 1 { it.next().unwrap_or(0.0) } else { x0 };
                for _ in 2..ch {
                    it.next();
                }
                l.push(x0);
                r.push(x1);
            }
        }
        let (mut vl, mut vr) = sep(&l, &r)?;
        vl.resize(l.len(), 0.0);
        vr.resize(r.len(), 0.0);
        if let Some((hl, hr)) = hold.take() {
            for k in 0..pre {
                let w = (k as f32 + 0.5) / pre as f32;
                vl[k] = hl[k] * (1.0 - w) + vl[k] * w;
                vr[k] = hr[k] * (1.0 - w) + vr[k] * w;
            }
        }
        let last = e >= n;
        let upto = if last { l.len() } else { (l.len() - overlap).max(pre) };
        for k in 0..upto {
            let m = (vl[k] + vr[k]) * 0.5;
            peak = peak.max(m.abs());
            vw.write_sample((m.clamp(-1.0, 1.0) * 32767.0) as i16)?;
            if let Some(w) = bw.as_mut() {
                w.write_sample(l[k] - vl[k])?;
                w.write_sample(r[k] - vr[k])?;
            }
        }
        written += upto;
        progress(e as f32 / n as f32);
        if last {
            break;
        }
        hold = Some((vl[upto..].to_vec(), vr[upto..].to_vec()));
    }
    vw.finalize()?;
    if let Some(w) = bw {
        w.finalize()?;
    }
    Ok(peak)
}

/// Vokal cho'qqisi −1 dBFS ga ko'tariladi (ko'pi bilan +30 dB; baland ovoz pasaytirilmaydi).
fn stt_gain_db(peak: f32) -> f32 {
    if peak <= 1e-6 {
        return 0.0;
    }
    (-1.0 - 20.0 * peak.log10()).clamp(0.0, 30.0)
}

/// Stereo WAV'ning [start, start+len) namunalari (fayl oxirida qisqa bo'lishi mumkin).
fn read_stereo_range(path: &Path, start: usize, len: usize) -> Result<(Vec<f32>, Vec<f32>)> {
    let mut rd = hound::WavReader::open(path)?;
    let ch = rd.spec().channels as usize;
    let n = rd.duration() as usize;
    let a = start.min(n);
    let e = (start + len).min(n);
    rd.seek(a as u32)?;
    let all: Vec<f32> = rd.samples::<f32>().take((e - a) * ch).collect::<std::result::Result<_, _>>()?;
    let l = all.iter().step_by(ch).copied().collect();
    let r = all.iter().skip(1.min(ch - 1)).step_by(ch).copied().collect();
    Ok((l, r))
}

fn read_stereo(path: &Path) -> Result<(Vec<f32>, Vec<f32>)> {
    let r = hound::WavReader::open(path)?;
    let ch = r.spec().channels as usize;
    let all = mixdown::read_wav(path)?;
    if ch == 1 {
        return Ok((all.clone(), all));
    }
    let l = all.iter().step_by(ch).copied().collect();
    let rr = all.iter().skip(1).step_by(ch).copied().collect();
    Ok((l, rr))
}

fn write_stereo(path: &Path, l: &[f32], r: &[f32]) -> Result<()> {
    let mut v = Vec::with_capacity(l.len() * 2);
    for k in 0..l.len().min(r.len()) {
        v.push(l[k]);
        v.push(r[k]);
    }
    mixdown::write_wav_f32(path, &v, 2)
}

pub fn friendly_error(e: &anyhow::Error) -> String {
    let s = format!("{e:#}");
    // ma'lum kodlar: interfeys tarjima qiladi
    for code in ["MODEL_MISSING:", "LANG_NOT_SUPPORTED:", "EDGE_HTTP:", "EDGE_OFFLINE", "EDGE_NO_AUDIO", "LEGACY_PROJECT", "WHISPER_MODEL_MISSING"] {
        if let Some(i) = s.find(code) {
            let tail = &s[i..];
            let end = tail.find([' ', '\n', ',', ')']).unwrap_or(tail.len());
            return tail[..end].trim_end_matches(':').to_string();
        }
    }
    if s.contains("CANCELED") {
        "CANCELED".into()
    } else if s.ends_with(WAITING) {
        WAITING.into()
    } else {
        s.chars().take(400).collect()
    }
}

#[cfg(test)]
mod audio_tests {
    use super::*;

    #[test]
    fn soft_limit_never_clips_and_keeps_normal_levels() {
        assert_eq!(soft_limit(0.5), 0.5);
        assert_eq!(soft_limit(-0.9), -0.9);
        for x in [1.0f32, 1.5, 3.0, 10.0] {
            let y = soft_limit(x);
            assert!(y <= 1.0 && y > 0.9, "{x} -> {y}");
            assert!((soft_limit(-x) + y).abs() < 1e-6);
        }
        // monoton (tartib buzilmaydi)
        assert!(soft_limit(1.2) < soft_limit(1.3));
    }

    #[test]
    fn smooth_join_removes_step() {
        let mut x = vec![1.0f32; 2000];
        x[1000..].iter_mut().for_each(|v| *v = -1.0); // keskin sakrash = chertish
        smooth_join(&mut x, 1000);
        assert!(x[999].abs() < 0.01 && x[1000].abs() < 0.01);
        let max_step = x.windows(2).map(|w| (w[1] - w[0]).abs()).fold(0.0, f32::max);
        assert!(max_step < 0.01, "eng katta sakrash {max_step}");
    }
}

#[cfg(test)]
mod local_tests {
    use super::*;

    fn seg(a: i64, b: i64, sp: &str) -> srt::Seg {
        srt::Seg { start_ms: a, end_ms: b, text: "x".into(), speaker: Some(sp.into()) }
    }

    #[test]
    fn reference_picks_longest_clean_lines_in_time_order() {
        let s = [seg(0, 1000, "a"), seg(2000, 8000, "a"), seg(9000, 13000, "a"), seg(14000, 30000, "a"), seg(31000, 35000, "a")];
        let mine: Vec<&srt::Seg> = s.iter().collect();
        let r = reference_segments(&mine, 12_000);
        // 16 s lik gap (juda uzun, ichida boshqa ovoz bo'lishi mumkin) va 1 s lik gap olinmaydi
        let starts: Vec<i64> = r.iter().map(|g| g.start_ms).collect();
        assert_eq!(starts, vec![2000, 9000, 31000]);
    }

    #[test]
    fn subtitles_fill_unmatched_lines() {
        let texts: Vec<String> = ["Salom", "qalaysiz", "yaxshi"].iter().map(|x| x.to_string()).collect();
        let cuts = vec![Some((1000, 2000)), None, Some((5000, 6000))];
        let s = place_subtitles(&texts, &cuts, &[], 10_000);
        assert_eq!((s[0].start_ms, s[0].end_ms), (1000, 2000));
        assert!(s[1].start_ms >= 2000 && s[1].end_ms <= 5000);
        assert_eq!(s[2].text, "yaxshi");
        // tezkor subtitr vaqti oraliqqa sig'sa — o'shani oladi
        let s2 = place_subtitles(&texts, &cuts, &[(900, 2100), (2500, 4000), (5000, 6100)], 10_000);
        assert_eq!((s2[1].start_ms, s2[1].end_ms), (2500, 4000));
    }

    #[test]
    fn friendly_codes() {
        assert_eq!(friendly_error(&anyhow::anyhow!("Part 2: MODEL_MISSING:chatterbox-vc")), "MODEL_MISSING:chatterbox-vc");
        assert_eq!(friendly_error(&anyhow::anyhow!("EDGE_HTTP:403 Forbidden")), "EDGE_HTTP:403");
        assert_eq!(friendly_error(&anyhow::anyhow!("CANCELED")), "CANCELED");
    }

    #[test]
    fn chunked_separation_keeps_length_and_bg_formula() {
        let dir = std::env::temp_dir().join(format!("dublix_sep_{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let mix = dir.join("mix.wav");
        let n = 10_007usize;
        let mut v = Vec::new();
        for k in 0..n {
            v.push(((k as f32) * 0.01).sin() * 0.5);
            v.push(((k as f32) * 0.013).cos() * 0.5);
        }
        mixdown::write_wav_f32(&mix, &v, 2).unwrap();
        let (voc, bg) = (dir.join("v.wav"), dir.join("bg.wav"));
        let mut calls = 0;
        // soxta "model": vokal = aralashning 0.6 qismi
        let peak = separate_chunked(&mix, &voc, Some(&bg), 3000, 400,
            |l, r| { calls += 1; Ok((l.iter().map(|x| x * 0.6).collect(), r.iter().map(|x| x * 0.6).collect())) },
            |_| {}, || false).unwrap();
        assert!(calls >= 4);
        assert!(peak > 0.15 && peak < 0.3, "peak {peak}");
        assert_eq!(stt_gain_db(0.0), 0.0);
        assert!((stt_gain_db(0.1) - 19.0).abs() < 0.01);
        assert_eq!(stt_gain_db(1e-4), 30.0);
        assert_eq!(stt_gain_db(1.0), 0.0);
        let vv = mixdown::read_wav(&voc).unwrap();
        assert_eq!(vv.len(), n);
        let (bl, br) = read_stereo(&bg).unwrap();
        assert_eq!(bl.len(), n);
        for k in 0..n {
            assert!((bl[k] - v[2 * k] * 0.4).abs() < 1e-5, "bg l {k}");
            assert!((br[k] - v[2 * k + 1] * 0.4).abs() < 1e-5, "bg r {k}");
            assert!((vv[k] - (v[2 * k] + v[2 * k + 1]) * 0.3).abs() < 2e-4, "voc {k}");
        }
        let (pl, _) = read_stereo_range(&bg, 5000, 1000).unwrap();
        assert_eq!(pl.len(), 1000);
        assert!((pl[0] - v[10_000] * 0.4).abs() < 1e-5);
        let (tail, _) = read_stereo_range(&bg, 9_900, 1000).unwrap();
        assert_eq!(tail.len(), 107);
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn required_models_follow_choices() {
        let mut p: Project = serde_json::from_value(json!({
            "id": "x", "name": "n", "created_at": 0, "source_kind": "file", "source": "a.mp4", "media_path": null,
            "target_lang": "uz", "voice": "", "source_lang": null, "duration_ms": 0, "status": "draft", "stage": "",
            "progress": 0.0, "error": null, "parts": [], "output": null, "stt": "local", "translator": "manual", "tts": "edge"
        })).unwrap();
        assert_eq!(required_models(&p), vec!["whisper"]);
        assert!(!p.is_legacy() && !p.needs_reference());
        p.diarize = true;
        p.vc = "seed-vc".into();
        assert_eq!(required_models(&p), vec!["whisper", "diarization", "engine", "seed-vc"]);
        p.vc = "chatterbox-vc".into(); // eski loyiha
        assert_eq!(required_models(&p), vec!["whisper", "diarization", "engine", "seed-vc"]);
        assert!(p.needs_reference());
        p.vc = "none".into();
        p.tts = "kokoro".into();
        assert_eq!(required_models(&p), vec!["whisper", "diarization", "engine", "kokoro"]);
        assert!(!p.is_legacy());
        p.tts = "gapiring".into();
        assert_eq!(required_models(&p), vec!["whisper", "diarization", "engine", "gapiring"]);
        assert!(!p.is_legacy());
        p.tts = "silero".into(); // v0.4.4 gacha: endi Edge'ga o'tadi, ovozlar qayta tanlanadi
        p.voices.insert("speaker_0".into(), "uzb_saida".into());
        p.vc = "chatterbox-vc".into();
        p.migrate();
        assert_eq!((p.tts.as_str(), p.vc.as_str()), ("edge", "seed-vc"));
        assert!(p.voices.is_empty() && !p.is_legacy());
        p.tts = "replicate:gemini".into();
        assert!(p.is_legacy());
    }
}
