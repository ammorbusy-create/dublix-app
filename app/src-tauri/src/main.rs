// Release'da Windows konsol oynasi ochilmasin
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use dublix_lib::app::{self, AppState};
use tauri::Manager;

fn main() {
    // CI tekshiruvi: oynasiz ishga tushadi
    let args: Vec<String> = std::env::args().collect();
    if let Some(i) = args.iter().position(|a| a == "--selftest") {
        let out = args.get(i + 1).cloned().unwrap_or_else(|| "selftest.txt".into());
        std::process::exit(dublix_lib::selftest::run(std::path::Path::new(&out)));
    }
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
        .setup(|a| {
            let base = a.path().app_local_data_dir()?;
            std::fs::create_dir_all(&base)?;
            if let Ok(users) = std::fs::read_dir(base.join("users")) {
                for u in users.flatten() {
                    app::recover(&u.path());
                }
            }
            a.manage(AppState {
                secrets: dublix_lib::auth::Secrets::new(&base),
                base,
                running: std::sync::Mutex::new(None),
            });
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            app::auth_status, app::login, app::logout, app::app_info,
            app::models_status, app::install_model, app::cancel_install, app::remove_model, app::bench_models,
            app::list_news, app::list_plans, app::support_thread, app::support_send,
            app::list_langs, app::list_voices, app::preview_voice, app::save_srt,
            app::list_projects, app::get_project, app::create_project, app::start_project,
            app::cancel_project, app::running_project, app::delete_project, app::export_file,
            app::manual_info, app::submit_translation, app::submit_audio, app::submit_voices,
            app::open_url, app::open_path, app::reveal_path, app::pick_file, app::save_file, app::open_log, app::read_log,
        ])
        .run(tauri::generate_context!())
        .expect("Dublix ishga tushmadi");
}
