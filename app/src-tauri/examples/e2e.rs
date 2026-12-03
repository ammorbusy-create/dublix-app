// To'liq jarayon sinovi (GUI'siz):
//   MODE=auto|manual|pro KEEP_BG=0|1 cargo run --profile e2e --example e2e -- <base_dir> <video> <ort_lib> <model>
// Qo'lda va Pro rejimlarda foydalanuvchi o'rnida avtomatik javob beradi (ovoz tanlash, tarjima, audio).
use dublix_lib::{manual, models, pipeline, project, replicate::Client, srt};
use std::sync::{atomic::AtomicBool, Arc};

#[tokio::main]
async fn main() {
    let a: Vec<String> = std::env::args().collect();
    let base = std::path::PathBuf::from(&a[1]);
    let mode = std::env::var("MODE").unwrap_or_else(|_| "auto".into());
    let p = project::Project {
        id: "e2e".into(), name: "Sinov video".into(), created_at: 0, source_kind: "file".into(), source: a[2].clone(),
        media_path: None, target_lang: "uz".into(), voice: if mode == "auto" { "Kore".into() } else { String::new() },
        keep_background: std::env::var("KEEP_BG").map(|v| v != "0").unwrap_or(true),
        mode: mode.clone(), voices: Default::default(), speakers: vec![], waiting: None,
        source_lang: None, duration_ms: 0, status: project::Status::Draft, stage: String::new(), progress: 0.0,
        error: None, parts: vec![], output: None,
    };
    if project::load(&base, "e2e").is_err() {
        project::save(&base, &p).unwrap();
    }
    let client = Client::new("test-key").with_log(|m| eprintln!("    LOG {m}"));
    let ctx = pipeline::Ctx {
        base: base.clone(), runtime_lib: a[3].clone().into(), model: a[4].clone().into(), client: client.clone(),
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
                println!("OK {:.1}s (raund {round}) -> {:?}", t.elapsed().as_secs_f32(), project::load(&base, "e2e").unwrap().output);
                return;
            }
            Err(e) if pipeline::friendly_error(&e) == pipeline::WAITING => {
                let mut p = project::load(&base, "e2e").unwrap();
                let w = p.waiting.clone().unwrap();
                println!("KUTILMOQDA: {} part={:?}", w.kind, w.part);
                match w.kind.as_str() {
                    "voices" => {
                        let pool = ["Kore", "Puck", "Charon"];
                        for (i, s) in p.speakers.iter().enumerate() {
                            assert!(s.sample.as_ref().map(|f| std::path::Path::new(f).exists()).unwrap_or(false), "namuna yo'q: {}", s.id);
                            println!("  {} — {} qator, {:.1}s, namuna bor", s.id, s.lines, s.seconds);
                            p.voices.insert(s.id.clone(), pool[i % pool.len()].into());
                        }
                        project::save(&base, &p).unwrap();
                    }
                    "translation" => {
                        let part = w.part.unwrap();
                        let segs = pipeline::part_segments(&base, "e2e", part).unwrap();
                        let prompt = manual::translation_prompt("uz", &segs);
                        assert!(prompt.contains(&format!("Quyidagi {} ta qatorni", segs.len())));
                        // "AI javobi": har qator katta harf, ataylab ``` va izoh bilan
                        let mut answer = String::from("Mana tarjima:\n```\n");
                        for (i, s) in segs.iter().enumerate() {
                            answer.push_str(&format!("{} | {{1.0s}} {}\n", i + 1, s.text.to_uppercase()));
                        }
                        answer.push_str("```");
                        let texts = manual::parse_translation(&answer, segs.len()).unwrap();
                        let tr: Vec<srt::Seg> = segs.iter().zip(texts)
                            .map(|(s, t)| srt::Seg { start_ms: s.start_ms, end_ms: s.end_ms, text: t, speaker: None }).collect();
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
                        models::tts(&client, &text, "Puck", "uz", &d.join("manual_audio.mp3")).await.unwrap();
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
