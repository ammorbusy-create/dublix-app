// Modellarni ilovaning o'z kodi bilan o'rnatish/tekshirish (GUI'siz):
//   cargo run --example models -- <models_dir> <res_dir> install whisper diarization engine chatterbox-vc ...
//   cargo run --example models -- <models_dir> <res_dir> status
use dublix_lib::localmodels;
use std::sync::{atomic::AtomicBool, Arc};

#[tokio::main]
async fn main() {
    let a: Vec<String> = std::env::args().collect();
    let (md, res) = (std::path::PathBuf::from(&a[1]), std::path::PathBuf::from(&a[2]));
    match a[3].as_str() {
        "install" => {
            for id in &a[4..] {
                let t = std::time::Instant::now();
                let last = Arc::new(std::sync::Mutex::new(String::new()));
                let l2 = last.clone();
                let p: localmodels::Progress = Arc::new(move |step: &str, d: u64, tot: u64| {
                    let s = format!("{step} {}/{} MB", d >> 20, tot >> 20);
                    let mut g = l2.lock().unwrap();
                    if *g != s && (tot == 0 || d % (64 << 20) < (1 << 20)) {
                        eprintln!("  {s}");
                        *g = s;
                    }
                });
                match localmodels::install(&md, &res, id, Arc::new(AtomicBool::new(false)), p).await {
                    Ok(()) => println!("OK {id} ({:.0} s)", t.elapsed().as_secs_f32()),
                    Err(e) => {
                        println!("FAIL {id}: {e:#}");
                        std::process::exit(1);
                    }
                }
            }
        }
        _ => println!("{}", serde_json::to_string_pretty(&localmodels::status(&md)).unwrap()),
    }
}
