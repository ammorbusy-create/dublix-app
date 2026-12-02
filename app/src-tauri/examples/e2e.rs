// To'liq jarayon sinovi (GUI'siz): cargo run --profile e2e --example e2e -- <base_dir> <video> <ort_lib> <model>
use dublix_lib::{pipeline, project, replicate::Client};
use std::sync::{atomic::AtomicBool, Arc};

#[tokio::main]
async fn main() {
    let a: Vec<String> = std::env::args().collect();
    let base = std::path::PathBuf::from(&a[1]);
    let p = project::Project {
        id: "e2e".into(), name: "Sinov video".into(), created_at: 0, source_kind: "file".into(), source: a[2].clone(),
        media_path: None, target_lang: "uz".into(), voice: "Kore".into(), keep_background: std::env::var("KEEP_BG").map(|v| v != "0").unwrap_or(true), source_lang: None, duration_ms: 0,
        status: project::Status::Draft, stage: String::new(), progress: 0.0, error: None, parts: vec![], output: None,
    };
    if project::load(&base, "e2e").is_err() {
        project::save(&base, &p).unwrap();
    }
    let last = Arc::new(std::sync::Mutex::new(String::new()));
    let l2 = last.clone();
    let ctx = pipeline::Ctx {
        base: base.clone(), runtime_lib: a[3].clone().into(), model: a[4].clone().into(), client: Client::new("test-key"),
        cancel: Arc::new(AtomicBool::new(false)),
        emit: Arc::new(move |v| {
            let s = format!("{} {:.0}%", v["stage"].as_str().unwrap_or(""), v["progress"].as_f64().unwrap_or(0.0) * 100.0);
            let mut g = l2.lock().unwrap();
            if *g != s && (v.get("parts").is_some() || !g.starts_with(v["stage"].as_str().unwrap_or("?"))) {
                eprintln!("[{:>6.1}s] {s}", START.elapsed().as_secs_f32());
            }
            *g = s;
        }),
    };
    let t = std::time::Instant::now();
    match pipeline::run(&ctx, "e2e").await {
        Ok(()) => println!("OK {:.1}s -> {:?}", t.elapsed().as_secs_f32(), project::load(&base, "e2e").unwrap().output),
        Err(e) => {
            println!("XATO: {}", pipeline::friendly_error(&e));
            std::process::exit(1);
        }
    }
}
static START: once_cell::sync::Lazy<std::time::Instant> = once_cell::sync::Lazy::new(std::time::Instant::now);
