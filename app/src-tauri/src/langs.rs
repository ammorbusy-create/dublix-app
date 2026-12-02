//! Dublyaj tillari: Markaziy Osiyo + boshqa keng tarqalgan tillar. (kod, BCP-47, inglizcha nom, o'z nomi)
pub struct Lang {
    pub code: &'static str,
    pub bcp47: &'static str,
    pub english: &'static str,
    pub native: &'static str,
}

macro_rules! l {
    ($c:expr, $b:expr, $e:expr, $n:expr) => {
        Lang { code: $c, bcp47: $b, english: $e, native: $n }
    };
}

pub const LANGS: &[Lang] = &[
    // Markaziy Osiyo
    l!("uz", "uz-UZ", "Uzbek", "O‘zbekcha"),
    l!("kk", "kk-KZ", "Kazakh", "Қазақша"),
    l!("ky", "ky-KG", "Kyrgyz", "Кыргызча"),
    l!("tg", "tg-TJ", "Tajik", "Тоҷикӣ"),
    l!("tk", "tk-TM", "Turkmen", "Türkmençe"),
    l!("kaa", "kaa-UZ", "Karakalpak", "Qaraqalpaqsha"),
    l!("ru", "ru-RU", "Russian", "Русский"),
    // Boshqalar
    l!("en", "en-US", "English", "English"),
    l!("tr", "tr-TR", "Turkish", "Türkçe"),
    l!("az", "az-AZ", "Azerbaijani", "Azərbaycanca"),
    l!("fa", "fa-IR", "Persian", "فارسی"),
    l!("ar", "ar-EG", "Arabic", "العربية"),
    l!("ur", "ur-PK", "Urdu", "اردو"),
    l!("hi", "hi-IN", "Hindi", "हिन्दी"),
    l!("bn", "bn-BD", "Bengali", "বাংলা"),
    l!("zh", "cmn-CN", "Chinese (Mandarin)", "中文"),
    l!("ja", "ja-JP", "Japanese", "日本語"),
    l!("ko", "ko-KR", "Korean", "한국어"),
    l!("id", "id-ID", "Indonesian", "Bahasa Indonesia"),
    l!("ms", "ms-MY", "Malay", "Bahasa Melayu"),
    l!("vi", "vi-VN", "Vietnamese", "Tiếng Việt"),
    l!("th", "th-TH", "Thai", "ไทย"),
    l!("de", "de-DE", "German", "Deutsch"),
    l!("fr", "fr-FR", "French", "Français"),
    l!("es", "es-ES", "Spanish", "Español"),
    l!("it", "it-IT", "Italian", "Italiano"),
    l!("pt", "pt-BR", "Portuguese", "Português"),
    l!("nl", "nl-NL", "Dutch", "Nederlands"),
    l!("pl", "pl-PL", "Polish", "Polski"),
    l!("uk", "uk-UA", "Ukrainian", "Українська"),
    l!("ro", "ro-RO", "Romanian", "Română"),
    l!("cs", "cs-CZ", "Czech", "Čeština"),
    l!("el", "el-GR", "Greek", "Ελληνικά"),
    l!("he", "he-IL", "Hebrew", "עברית"),
    l!("ka", "ka-GE", "Georgian", "ქართული"),
    l!("hy", "hy-AM", "Armenian", "Հայերեն"),
    l!("mn", "mn-MN", "Mongolian", "Монгол"),
    l!("ta", "ta-IN", "Tamil", "தமிழ்"),
    l!("te", "te-IN", "Telugu", "తెలుగు"),
    l!("mr", "mr-IN", "Marathi", "मराठी"),
    l!("sv", "sv-SE", "Swedish", "Svenska"),
    l!("fi", "fi-FI", "Finnish", "Suomi"),
    l!("hu", "hu-HU", "Hungarian", "Magyar"),
];

pub fn get(code: &str) -> Option<&'static Lang> {
    LANGS.iter().find(|l| l.code == code)
}

/// Sxemadagi enum ro'yxatidan mos keladigan qiymatni topadi (masalan "uz-UZ", "uz", "Uzbek").
pub fn match_enum(l: &Lang, options: &[String]) -> Option<String> {
    let lc = |s: &str| s.to_lowercase();
    let cands = [l.bcp47, l.code, l.english];
    for c in cands {
        if let Some(o) = options.iter().find(|o| lc(o) == lc(c)) {
            return Some(o.clone());
        }
    }
    options
        .iter()
        .find(|o| lc(o).starts_with(&format!("{}-", l.code)) || lc(o).starts_with(&format!("{}_", l.code)))
        .cloned()
}

/// Gemini TTS ovozlari (sxemada ro'yxat bo'lmasa shu ishlatiladi): nom, jins (f/m), uslub.
pub const VOICES: &[(&str, char, &str)] = &[
    ("Zephyr", 'f', "bright"), ("Puck", 'm', "upbeat"), ("Charon", 'm', "informative"),
    ("Kore", 'f', "firm"), ("Fenrir", 'm', "excitable"), ("Leda", 'f', "youthful"),
    ("Orus", 'm', "firm"), ("Aoede", 'f', "breezy"), ("Callirrhoe", 'f', "easygoing"),
    ("Autonoe", 'f', "bright"), ("Enceladus", 'm', "breathy"), ("Iapetus", 'm', "clear"),
    ("Umbriel", 'm', "easygoing"), ("Algieba", 'm', "smooth"), ("Despina", 'f', "smooth"),
    ("Erinome", 'f', "clear"), ("Algenib", 'm', "gravelly"), ("Rasalgethi", 'm', "informative"),
    ("Laomedeia", 'f', "upbeat"), ("Achernar", 'f', "soft"), ("Alnilam", 'm', "firm"),
    ("Schedar", 'm', "even"), ("Gacrux", 'f', "mature"), ("Pulcherrima", 'f', "forward"),
    ("Achird", 'm', "friendly"), ("Zubenelgenubi", 'm', "casual"), ("Vindemiatrix", 'f', "gentle"),
    ("Sadachbia", 'm', "lively"), ("Sadaltager", 'm', "knowledgeable"), ("Sulafat", 'f', "warm"),
];

/// Ovoz namunasini eshitish uchun gap.
pub fn sample_sentence(code: &str) -> &'static str {
    match code {
        "uz" => "Assalomu alaykum! Men Dublix ovoziman. Videongizni shu ovoz bilan dublyaj qilaman.",
        "ru" => "Здравствуйте! Я голос Dublix. Я озвучу ваше видео этим голосом.",
        "kk" => "Сәлеметсіз бе! Мен Dublix дауысымын. Видеоңызды осы дауыспен дыбыстаймын.",
        "ky" => "Саламатсызбы! Мен Dublix үнүмүн. Видеоңузду ушул үн менен которуп берем.",
        "tg" => "Салом! Ман овози Dublix ҳастам. Видеои шуморо бо ҳамин овоз дубляж мекунам.",
        "tk" => "Salam! Men Dublix sesi. Wideoňyzy şu ses bilen dublýaž ederin.",
        "kaa" => "Assalawma áleykum! Men Dublix dawısıman. Videońızdı usı dawıs penen dublyaj etemen.",
        "tr" => "Merhaba! Ben Dublix sesiyim. Videonuzu bu sesle seslendireceğim.",
        "az" => "Salam! Mən Dublix səsiyəm. Videonuzu bu səslə dublyaj edəcəyəm.",
        "de" => "Hallo! Ich bin die Stimme von Dublix. Ich synchronisiere Ihr Video mit dieser Stimme.",
        "fr" => "Bonjour ! Je suis la voix de Dublix. Je vais doubler votre vidéo avec cette voix.",
        "es" => "¡Hola! Soy la voz de Dublix. Voy a doblar tu video con esta voz.",
        "uk" => "Вітаю! Я голос Dublix. Я озвучу ваше відео цим голосом.",
        _ => "Hello! I am the Dublix voice. I will dub your video with this voice.",
    }
}
