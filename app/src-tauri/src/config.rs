//! Build paytida beriladigan sozlamalar (GitHub Actions: repository variables).
pub const API_BASE: &str = match option_env!("DUBLIX_API_BASE") {
    Some(v) => v,
    None => "https://ammorby.pythonanywhere.com,https://dublix-api.dublix.workers.dev",
};
pub const BOT_URL: &str = match option_env!("DUBLIX_BOT_URL") {
    Some(v) => v,
    None => "https://t.me/dublix_uz_bot",
};

pub const MODEL_STT: &str = "elevenlabs/scribe-v2";
pub const MODEL_TRANSLATE: &str = "google/gemini-3.1-pro";
pub const MODEL_TTS: &str = "google/gemini-3.8-flash-tts";
