// To'liq jarayon sinovi (GUI'siz):
//   MODE=auto|manual|pro KEEP_BG=0|1 STT=local|elevenlabs|fal|replicate TRANSLATOR=google:gemini-pro|manual|... TTS=google:gemini|...
//   cargo run --profile e2e --example e2e -- <base_dir> <video> <ort_lib> <model>
// Foydalanuvchi o'rnida avtomatik javob beradi (ovoz tanlash, tarjima, audio).
use dublix_lib::{engines::Engines, manual, pipeline, project, srt};
use std::sync::{atomic::AtomicBool, Arc};

#[tokio::main]
async fn main() {
    let a: Vec<String> = std::env::args().collect();
    let base = std::path::PathBuf::from(&a[1]);
    let mode = std::env::var("MODE").unwrap_or_else(|_| "auto".into());
    let env = |k: &str, d: &str| std::env::var(k).unwrap_or_else(|_| d.into());
    let (stt, translator, tts) = (env("STT", "local"), env("TRANSLATOR", "google:gemini-pro"), env("TTS", "google:gemini"));
    let p = project::Project {
        id: "e2e".into(), name: "Sinov video".into(), created_at: 0, source_kind: "file".into(), source: a[2].clone(),
        media_path: None, target_lang: "uz".into(), voice: String::new(),
        keep_background: std::env::var("KEEP_BG").map(|v| v != "0").unwrap_or(true),
        mode: mode.clone(), voices: Default::default(), speakers: vec![], waiting: None,
        source_lang: None, duration_ms: 0, status: project::Status::Draft, stage: String::new(), progress: 0.0,
        error: None, parts: vec![], output: None, stt, translator, tts: tts.clone(),
    };
    if project::load(&base, "e2e").is_err() {
        project::save(&base, &p).unwrap();
    }
    let keys = ["replicate", "google", "deepseek", "elevenlabs", "fal"].iter().map(|p| (p.to_string(), format!("test-key-{p}:x"))).collect();
    let models_dir = std::path::PathBuf::from(env("MODELS_DIR", "/nonexistent"));
    let eng = Engines::new(keys, models_dir, std::path::PathBuf::from(env("RES_DIR", "/nonexistent"))).with_log(|m| eprintln!("    LOG {m}"));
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
    let t = std::time::Instant::now();
    for round in 0..40 {
        match pipeline::run(&ctx, "e2e").await {
            Ok(()) => {
                let out = project::load(&base, "e2e").unwrap().output.unwrap();
                let srt_file = std::path::Path::new(&out).with_extension("srt");
                let subs = srt::parse(&std::fs::read_to_string(&srt_file).expect("subtitr fayli yo'q"));
                assert!(!subs.is_empty() && subs.windows(2).all(|w| w[0].start_ms <= w[1].start_ms), "subtitr tartibi");
                println!("SUBTITR: {} qator, oxirgisi {} ms", subs.len(), subs.last().unwrap().end_ms);
                println!("OK {:.1}s (raund {round}) -> {:?}", t.elapsed().as_secs_f32(), out);
                return;
            }
            Err(e) if pipeline::friendly_error(&e) == pipeline::WAITING => {
                let mut p = project::load(&base, "e2e").unwrap();
                let w = p.waiting.clone().unwrap();
                println!("KUTILMOQDA: {} part={:?}", w.kind, w.part);
                match w.kind.as_str() {
                    "voices" => {
                        let pool: Vec<String> = eng.voices(&tts).await.unwrap().into_iter().map(|v| v.id).collect();
                        let pool: Vec<String> = pool.into_iter().filter(|v| ["Kore", "Puck", "Charon", "v_ali", "v_lola", "Rachel", "George"].contains(&v.as_str())).collect();
                        assert!(!pool.is_empty());
                        if mode != "pro" {
                            assert_eq!(p.speakers.len(), 1, "avtomatik rejimda bitta ovoz");
                        }
                        for (i, s) in p.speakers.iter().enumerate() {
                            assert!(s.sample.as_ref().map(|f| std::path::Path::new(f).exists()).unwrap_or(false), "namuna yo'q: {}", s.id);
                            println!("  {} — {} qator, {:.1}s, namuna bor", s.id, s.lines, s.seconds);
                            p.voices.insert(s.id.clone(), pool[i % pool.len()].clone());
                        }
                        project::save(&base, &p).unwrap();
                    }
                    "translation" => {
                        let part = w.part.unwrap();
                        let segs = pipeline::part_segments(&base, "e2e", part).unwrap();
                        let prompt = manual::translation_prompt("uz", &segs);
                        assert!(prompt.contains(&format!("Translate these {} video dubbing lines", segs.len())), "{prompt}");
                        // "AI javobi": har qator katta harf, ataylab ``` va izoh bilan
                        let mut answer = String::from("Mana tarjima:\n```\n");
                        for (i, s) in segs.iter().enumerate() {
                            answer.push_str(&format!("{} | {{1.0s}} {}\n", i + 1, s.text.to_uppercase()));
                        }
                        answer.push_str("```");
                        let texts = manual::parse_translation(&answer, segs.len()).unwrap();
                        let tr: Vec<srt::Seg> = segs.iter().zip(texts)
                            .map(|(s, t)| srt::Seg { start_ms: s.start_ms, end_ms: s.end_ms, text: t, speaker: s.speaker.clone() }).collect();
                        let d = pipeline::part_dir(&base, "e2e", part);
                        std::fs::write(d.join("translated.srt"), srt::format(&tr)).unwrap();
                    }
                    "audio" => {
                        // foydalanuvchi tashqi TTS'da yasagan audio: TTS matnini (soxta) TTS'ga beramiz
                        let part = w.part.unwrap();
                        let d = pipeline::part_dir(&base, "e2e", part);
                        let tr = srt::parse(&std::fs::read_to_string(d.join("translated.srt")).unwrap());
                        let text = manual::tts_text(&tr);
                        assert!(!text.contains('|') && !text.contains("{"), "TTS matnida raqam/vaqt qolmasin");
                        eng.tts(&tts, &text, &eng.voices(&tts).await.unwrap()[0].id, "uz", &d.join("manual_audio.audio")).await.unwrap();
                        assert!(p.speakers.first().and_then(|s| s.sample.clone()).is_some(), "qo'lda rejimda ham asl ovoz namunasi bo'lsin");
                    }
                    k => panic!("noma'lum kutish: {k}"),
                }
            }
            Err(e) => {
                println!("XATO: {:#}", e);
                std::process::exit(1);
            }
        }
    }
    panic!("juda ko'p raund");
}
static START: once_cell::sync::Lazy<std::time::Instant> = once_cell::sync::Lazy::new(std::time::Instant::now);
