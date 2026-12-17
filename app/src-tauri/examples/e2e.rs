// To'liq jarayon sinovi (GUI'siz, haqiqiy lokal modellar bilan):
//   TTS=edge|chatterbox|upload VC=none|chatterbox-vc DIARIZE=0|1 VOICE=clone|default|<edge ovoz> LANG=ru KEEP_BG=0|1
//   cargo run --profile e2e --example e2e -- <base_dir> <video> <ort_lib> <vocals.onnx> <models_dir> <res_dir>
// Foydalanuvchi o'rnida avtomatik javob beradi (ovoz tanlash, tarjima, audio).
use dublix_lib::{engines::Engines, manual, mixdown, pipeline, project, srt};
use std::sync::{atomic::AtomicBool, Arc};

static START: std::sync::LazyLock<std::time::Instant> = std::sync::LazyLock::new(std::time::Instant::now);

#[tokio::main]
async fn main() {
    let a: Vec<String> = std::env::args().collect();
    let base = std::path::PathBuf::from(&a[1]);
    let env = |k: &str, d: &str| std::env::var(k).unwrap_or_else(|_| d.into());
    let (tts, vc, lang, voice) = (env("TTS", "chatterbox"), env("VC", "none"), env("LANG", "ru"), env("VOICE", "clone"));
    let p = project::Project {
        id: "e2e".into(), name: "Sinov video".into(), created_at: 0, source_kind: "file".into(), source: a[2].clone(),
        media_path: None, target_lang: lang.clone(), voice: String::new(),
        keep_background: env("KEEP_BG", "1") != "0",
        mode: "simple".into(), voices: Default::default(), speakers: vec![], waiting: None,
        source_lang: None, duration_ms: 0, status: project::Status::Draft, stage: String::new(), progress: 0.0,
        error: None, parts: vec![], output: None, stt: "local".into(), translator: "manual".into(), tts: tts.clone(),
        diarize: env("DIARIZE", "1") == "1", speakers_n: env("SPEAKERS", "0").parse().unwrap(), vc,
        upload_split: env("SPLIT", "0") == "1",
    };
    if project::load(&base, "e2e").is_err() {
        project::save(&base, &p).unwrap();
    }
    let eng = Engines::new(a[5].clone().into(), a[6].clone().into()).with_log(|m| eprintln!("    LOG {m}"));
    let ctx = pipeline::Ctx {
        base: base.clone(), runtime_lib: a[3].clone().into(), model: a[4].clone().into(), eng: eng.clone(),
        cancel: Arc::new(AtomicBool::new(false)),
        emit: Arc::new(move |v| {
            if v.get("parts").is_some() {
                eprintln!("[{:>6.1}s] {} {:.0}%", START.elapsed().as_secs_f32(), v["stage"].as_str().unwrap_or(""),
                          v["progress"].as_f64().unwrap_or(0.0) * 100.0);
            }
        }),
    };
    let _ = *START;
    for round in 0..60 {
        match pipeline::run(&ctx, "e2e").await {
            Ok(()) => {
                let pr = project::load(&base, "e2e").unwrap();
                let out = pr.output.clone().unwrap();
                println!("SPEAKERS: {:?}", pr.speakers.iter().map(|s| (&s.id, s.reference.is_some())).collect::<Vec<_>>());
                // "SRT olish": tayyor videoni qayta SRT qilish, matn tarjimadan
                let f = pipeline::final_srt(&eng, &base, "e2e", |_| {}).await.expect("final srt");
                let subs = srt::parse(&std::fs::read_to_string(&f).unwrap());
                assert!(!subs.is_empty() && subs.windows(2).all(|w| w[0].start_ms <= w[1].start_ms), "subtitr tartibi");
                println!("SUBTITR: {} qator, birinchisi {:?}", subs.len(), subs.first().map(|s| (s.start_ms, s.end_ms, &s.text)));
                println!("OK {:.1}s (raund {round}) -> {out}", START.elapsed().as_secs_f32());
                eng.stop_worker().await;
                return;
            }
            Err(e) if pipeline::friendly_error(&e) == pipeline::WAITING => {
                let mut p = project::load(&base, "e2e").unwrap();
                let w = p.waiting.clone().unwrap();
                println!("KUTILMOQDA: {} part={:?}", w.kind, w.part);
                match w.kind.as_str() {
                    "voices" => {
                        let pool: Vec<String> = eng.voices(&tts, &lang).await.unwrap().into_iter().map(|v| v.id).collect();
                        let pick = if pool.contains(&voice) { voice.clone() } else { pool[0].clone() };
                        p.voices = p.speakers.iter().map(|s| (s.id.clone(), pick.clone())).collect();
                        println!("  ovozlar: {} gapiruvchi -> {pick}", p.speakers.len());
                    }
                    "translation" => {
                        let part = w.part.unwrap();
                        let segs = pipeline::part_segments(&base, "e2e", part).unwrap();
                        // AI o'rnida: har bir gapga uzunligiga mos ruscha jumla
                        let reply: String = segs.iter().enumerate().map(|(i, s)| {
                            let n = ((s.end_ms - s.start_ms) / 900).clamp(1, 6) as usize;
                            let words: [&str; 6] = if lang == "uz" { ["bu", "juda", "yaxshi", "sinov", "namunasi", "gapi"] } else { ["это", "очень", "хороший", "тестовый", "пример", "речи"] };
                            format!("{} | {}\n", i + 1, (0..n).map(|k| words[(i + k) % 6]).collect::<Vec<_>>().join(" ") + ".")
                        }).collect();
                        let texts = manual::parse_translation(&reply, segs.len()).unwrap();
                        let tr: Vec<srt::Seg> = segs.iter().zip(texts).map(|(s, t)| srt::Seg { start_ms: s.start_ms, end_ms: s.end_ms, text: t, speaker: s.speaker.clone() }).collect();
                        let d = pipeline::part_dir(&base, "e2e", part);
                        std::fs::write(d.join("translated.srt"), srt::format(&tr)).unwrap();
                        p.waiting = if tts == "upload" { Some(project::Waiting { kind: "audio".into(), part: Some(part) }) } else { None };
                    }
                    "audio" => {
                        // foydalanuvchi o'rnida: matnni Chatterbox (standart ovoz) bilan o'qitib, fayl qilib beramiz
                        let part = w.part.unwrap();
                        let d = pipeline::part_dir(&base, "e2e", part);
                        let tr = pipeline::translated_with_speakers(&d).unwrap();
                        if p.upload_per_speaker() {
                            // har bir gapiruvchiga alohida fayl, boshqa-boshqa ovoz (tez: Silero)
                            let voices = ["ru_saida", "ru_igor", "ru_zhazira", "ru_roman"];
                            for (bi, (sp, idxs)) in pipeline::part_speakers(&p, &tr).into_iter().enumerate() {
                                let segs: Vec<srt::Seg> = idxs.iter().map(|&k| tr[k].clone()).collect();
                                let f = d.join(format!("{}.wav", pipeline::manual_audio_stem(Some(&sp))));
                                eng.tts("silero", &manual::tts_text(&segs), voices[bi % voices.len()], &lang, None, &f).await.unwrap();
                                println!("  audio {sp}: {} qator", idxs.len());
                            }
                            eng.stop_worker().await;
                            assert!(pipeline::manual_audio_ready(&p, &d));
                        } else {
                            let text = manual::tts_text(&tr);
                            let f = d.join("manual_audio.wav");
                            eng.tts(&env("AUDIO_TTS", "chatterbox"), &text, &env("AUDIO_VOICE", "default"), &lang, None, &f).await.unwrap();
                            eng.stop_worker().await; // haqiqiy foydalanuvchi faylni tashqarida yasaydi — xotira bo'shasin
                            println!("  audio: {} s", mixdown::read_wav(&f).map(|x| x.len() / 24_000).unwrap_or(0));
                        }
                        p.waiting = None;
                    }
                    k => panic!("kutilmagan: {k}"),
                }
                project::save(&base, &p).unwrap();
            }
            Err(e) => panic!("XATO: {e:#}"),
        }
    }
    panic!("tugamadi");
}
