//! Dublyaj jarayoni (foydalanuvchi aytgan usul):
//! 1) to'liq SRT  2) ~5 daqiqalik partlar (segment oxiridan kesiladi)  3) har bir part navbat bilan:
//!    vokal/fon ajratish -> tarjima (vaqtga mos) -> TTS (to'liq matn) -> TTS'ni qayta SRT (so'z vaqtlari)
//!    -> segmentlarga kesish -> 0.5x..1.5x audio / aks holda 50/50 -> video+fon+ovoz yig'ish
//! 4) hamma partlar bitta videoga ulanadi.
use crate::{
    align, media, mixdown, models,
    project::{self, Part, Project, Status},
    replicate::Client,
    separator::Separator,
    split, srt, timeline,
};
use anyhow::{bail, Context, Result};
use serde_json::json;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

pub struct Ctx {
    pub base: PathBuf,          // app local data
    pub runtime_lib: PathBuf,   // onnxruntime
    pub model: PathBuf,         // vocals.onnx
    pub client: Client,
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
        p.stage = stage.to_string();
        p.progress = progress.clamp(0.0, 1.0);
        let _ = project::save(&self.base, p);
        (self.emit)(json!({"id": p.id, "stage": stage, "progress": p.progress, "parts": p.parts, "status": p.status}));
    }
}

const TTS_CHUNK_CHARS: usize = 2500;

pub async fn run(ctx: &Ctx, id: &str) -> Result<()> {
    let mut p = project::load(&ctx.base, id)?;
    let dir = project::dir(&ctx.base, id);
    let work = dir.join("work");
    std::fs::create_dir_all(&work)?;
    p.status = Status::Running;
    p.error = None;

    // ---------- 0. Manba ----------
    let media_path = match &p.media_path {
        Some(m) if Path::new(m).exists() => PathBuf::from(m),
        _ if p.source_kind == "url" => {
            ctx.update(&mut p, "download", 0.0);
            let ctx_emit = ctx.emit.clone();
            let pid = p.id.clone();
            let f = media::download_url(&p.source, &dir, move |x| {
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
    let segs = if full_srt.exists() {
        srt::parse(&std::fs::read_to_string(&full_srt)?)
    } else {
        ctx.update(&mut p, "transcribe", 0.1);
        let mp3 = work.join("full.mp3");
        media::audio_for_stt(&media_path, &mp3, None, None).await?;
        ctx.check()?;
        let t = models::transcribe(&ctx.client, &mp3, None).await?;
        p.source_lang = t.language.clone();
        let segs = models::words_to_segments(&t.words);
        std::fs::write(&full_srt, srt::format(&segs))?;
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
    ctx.update(&mut p, "parts", 0.15);

    // ---------- 3. Har bir part navbat bilan ----------
    let n = plans.len();
    let mut sep: Option<Separator> = None;
    for (i, plan) in plans.iter().enumerate() {
        let out = dir.join(format!("part_{:02}.mp4", i + 1));
        if p.parts[i].status == Status::Done && out.exists() {
            continue;
        }
        p.parts[i].status = Status::Running;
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
    if parts.len() == 1 {
        std::fs::copy(&parts[0], &final_out)?;
    } else {
        media::concat_parts(&parts, &final_out, &work).await?;
    }
    p.output = Some(final_out.to_string_lossy().into());
    p.status = Status::Done;
    ctx.update(&mut p, "done", 1.0);
    Ok(())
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
    _i: usize,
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

    // a) part audiosi + vokal/fon ajratish (foydalanuvchi fonni xohlamasa — o'tkazib yuboriladi)
    let bg_path = work.join("background.wav");
    if p.keep_background {
        ctx.update(p, "separate", prog(0.0));
    }
    if !bg_path.exists() && !p.keep_background {
        write_stereo(&bg_path, &vec![0.0; mixdown::ms_to_samples(part_len)], &vec![0.0; mixdown::ms_to_samples(part_len)])?;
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
        *sep = Some(s);
        let (bl, br) = res?;
        write_stereo(&bg_path, &bl, &br)?;
        let _ = std::fs::remove_file(&mix_wav);
    }
    ctx.check()?;

    // b) tarjima (vaqtga mos)
    ctx.update(p, "translate", prog(0.25));
    let tr_srt = work.join("translated.srt");
    let tsegs: Vec<srt::Seg> = if tr_srt.exists() {
        srt::parse(&std::fs::read_to_string(&tr_srt)?)
    } else {
        let texts = models::translate(&ctx.client, &plan.segs, &p.target_lang, p.source_lang.as_deref()).await?;
        let v: Vec<srt::Seg> = plan
            .segs
            .iter()
            .zip(texts)
            .map(|(s, t)| srt::Seg { start_ms: s.start_ms, end_ms: s.end_ms, text: if t.trim().is_empty() { "…".into() } else { t } })
            .collect();
        std::fs::write(&tr_srt, srt::format(&v))?;
        v
    };
    if tsegs.len() != plan.segs.len() {
        bail!("tarjima segmentlari soni mos emas");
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
        pcm.resize(target, 0.0);
        fade(&mut pcm);
        placed.push((pl.out_start_ms, pcm));
    }
    let voice = mixdown::mix(tl.total_ms, &placed);
    ctx.check()?;

    // e) fon ovozi: video bilan bir xil cho'ziladi/qisqaradi
    let (bl, br) = read_stereo(&bg_path)?;
    let total = mixdown::ms_to_samples(tl.total_ms);
    let mut out_l = Vec::with_capacity(total);
    let mut out_r = Vec::with_capacity(total);
    for piece in &tl.pieces {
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
    for k in 0..total {
        let v = voice.get(k).copied().unwrap_or(0.0);
        out_l[k] = (out_l[k] + v).clamp(-1.0, 1.0);
        out_r[k] = (out_r[k] + v).clamp(-1.0, 1.0);
    }
    let audio = work.join("final_audio.wav");
    write_stereo(&audio, &out_l, &out_r)?;
    ctx.check()?;

    // f) video: bo'laklar (kadrlar soni yig'ma hisoblanadi — siljish bo'lmaydi)
    ctx.update(p, "render", prog(0.8));
    let fps = info.fps;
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

/// TTS -> qayta SRT (so'z vaqtlari) -> har bir tarjima segmenti uchun audio bo'lak (mono 44.1 kHz).
async fn tts_clips(ctx: &Ctx, p: &Project, segs: &[srt::Seg], work: &Path, prog: impl Fn(f32) -> f32) -> Result<Vec<Vec<f32>>> {
    let cache = work.join("clips.json");
    if let Ok(b) = std::fs::read(&cache) {
        if let Ok(v) = serde_json::from_slice::<Vec<Vec<f32>>>(&b) {
            if v.len() == segs.len() {
                return Ok(v);
            }
        }
    }
    // matnni ~2500 belgilik guruhlarga (segment chegarasida) bo'lamiz
    let mut groups: Vec<std::ops::Range<usize>> = vec![];
    let mut start = 0;
    let mut chars = 0;
    for (k, s) in segs.iter().enumerate() {
        if chars > 0 && chars + s.text.len() > TTS_CHUNK_CHARS {
            groups.push(start..k);
            start = k;
            chars = 0;
        }
        chars += s.text.len() + 1;
    }
    groups.push(start..segs.len());

    let mut clips: Vec<Vec<f32>> = vec![vec![]; segs.len()];
    let ng = groups.len();
    for (gi, g) in groups.into_iter().enumerate() {
        let texts: Vec<String> = segs[g.clone()].iter().map(|s| s.text.clone()).collect();
        let raw = work.join(format!("tts_{gi}.audio"));
        models::tts(&ctx.client, &texts.join("\n"), &p.voice, &p.target_lang, &raw).await?;
        let wav = work.join(format!("tts_{gi}.wav"));
        media::to_mono_wav(&raw, &wav).await?;
        let pcm = mixdown::read_wav(&wav)?;
        let audio_ms = pcm.len() as i64 * 1000 / mixdown::SAMPLE_RATE as i64;
        ctx.check()?;
        (ctx.emit)(json!({"id": p.id, "stage": "tts", "progress": prog((gi as f32 + 0.5) / ng as f32)}));

        let mp3 = work.join(format!("tts_{gi}.mp3"));
        media::wav_to_mp3(&wav, &mp3).await?;
        let t = models::transcribe(&ctx.client, &mp3, Some(&p.target_lang)).await?;
        let cuts = align::cut_points(&t.words, &texts, audio_ms);
        for (k, c) in cuts.into_iter().enumerate() {
            let idx = g.start + k;
            match c {
                Some((a, b)) => {
                    let (a, b) = (mixdown::ms_to_samples(a).min(pcm.len()), mixdown::ms_to_samples(b).min(pcm.len()));
                    clips[idx] = trim_silence(&pcm[a..b]);
                }
                None => {
                    // kesib bo'lmadi: shu segmentni alohida TTS qilamiz
                    let one = work.join(format!("tts_{gi}_{k}.audio"));
                    models::tts(&ctx.client, &segs[idx].text, &p.voice, &p.target_lang, &one).await?;
                    let w1 = work.join(format!("tts_{gi}_{k}.wav"));
                    media::to_mono_wav(&one, &w1).await?;
                    clips[idx] = trim_silence(&mixdown::read_wav(&w1)?);
                }
            }
        }
        (ctx.emit)(json!({"id": p.id, "stage": "tts", "progress": prog((gi + 1) as f32 / ng as f32)}));
    }
    let _ = std::fs::write(&cache, serde_json::to_vec(&clips)?);
    Ok(clips)
}

/// Bo'lak boshi/oxiridagi jimlikni olib tashlaydi (vaqt hisobini aniq qiladi).
fn trim_silence(x: &[f32]) -> Vec<f32> {
    let th = 0.01;
    let a = x.iter().position(|v| v.abs() > th).unwrap_or(0);
    let b = x.iter().rposition(|v| v.abs() > th).map(|i| i + 1).unwrap_or(x.len());
    if b <= a {
        return vec![];
    }
    let pad = mixdown::ms_to_samples(15);
    x[a.saturating_sub(pad)..(b + pad).min(x.len())].to_vec()
}

fn fade(x: &mut [f32]) {
    let n = mixdown::ms_to_samples(8).min(x.len() / 2);
    for i in 0..n {
        let g = i as f32 / n as f32;
        x[i] *= g;
        let j = x.len() - 1 - i;
        x[j] *= g;
    }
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
    if s.contains("REPLICATE_KEY_INVALID") {
        "REPLICATE_KEY_INVALID".into()
    } else if s.contains("REPLICATE_NO_CREDIT") {
        "REPLICATE_NO_CREDIT".into()
    } else if s.contains("CANCELED") {
        "CANCELED".into()
    } else {
        s.chars().take(400).collect()
    }
}
