//! Build paytida beriladigan sozlamalar (GitHub Actions: repository variables).
pub const API_BASE: &str = match option_env!("DUBLIX_API_BASE") {
    Some(v) => v,
    None => "https://ammorby.pythonanywhere.com",
};
pub const BOT_URL: &str = match option_env!("DUBLIX_BOT_URL") {
    Some(v) => v,
    None => "https://t.me/dublix_uz_bot",
};
