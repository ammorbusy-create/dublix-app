//! Uch bosqich: SRT (scribe-v2), tarjima (Gemini), TTS (Gemini TTS).
use crate::{align::Word, config, langs, replicate::{self, Client}, srt::Seg};
use anyhow::{anyhow, bail, Result};
use serde_json::{json, Map, Value};
use std::path::Path;

// ---------------------------------------------------------------- SRT
pub struct Transcript {
    pub words: Vec<Word>,
    pub language: Option<String>,
}

pub async fn transcribe(c: &Client, audio: &Path, lang: Option<&str>, diarize: bool) -> Result<Transcript> {
    let schema = c.schema(config::MODEL_STT).await?;
    let mime = match audio.extension().and_then(|e| e.to_str()).unwrap_or("") {
        "flac" => "audio/flac",
        "wav" => "audio/wav",
        _ => "audio/mpeg",
    };
    let url = c.upload(audio, mime).await?;
    let mut input = Map::new();
    let field = schema
        .pick(&["audio", "audio_file", "file", "input_audio", "audio_url", "url"])
        .unwrap_or_else(|| "audio".into());
    input.insert(field, json!(url));
    if let (Some(code), Some(k)) = (lang, schema.pick(&["language_code", "language"])) {
        let opts = schema.enum_values(&k);
        let l = langs::get(code);
        let v = match (l, opts.is_empty()) {
            (Some(l), false) => langs::match_enum(l, &opts),
            _ => Some(code.to_string()),
        };
        if let Some(v) = v {
            input.insert(k, json!(v));
        }
    }
    if let Some(k) = schema.pick(&["timestamps_granularity", "timestamp_granularity"]) {
        input.insert(k, json!("word"));
    }
    if schema.has("diarize") {
        input.insert("diarize".into(), json!(diarize));
    }
    if schema.has("tag_audio_events") {
        input.insert("tag_audio_events".into(), json!(false));
    }
    let mut out = c.run(config::MODEL_STT, Value::Object(input)).await?;
    // natija fayl (URL) bo'lsa, ichini o'qiymiz
    if let Some(u) = out.as_str().filter(|s| s.starts_with("http")).map(String::from) {
        let tmp = audio.with_extension("stt.json");
        c.download(&u, &tmp).await?;
        let s = tokio::fs::read_to_string(&tmp).await?;
        out = serde_json::from_str(&s).unwrap_or(Value::String(s));
    }
    let words = parse_words(&out);
    if words.is_empty() {
        c.note(&format!("SRT: so'z topilmadi. Javob boshi: {}", out.to_string().chars().take(300).collect::<String>()));
        bail!("SRT: so'zlar topilmadi");
    }
    let language = find_str(&out, &["language_code", "language", "detected_language"]);
    let speakers: std::collections::BTreeSet<_> = words.iter().filter_map(|w| w.speaker.clone()).collect();
    c.note(&format!("SRT: {} so'z, til: {}, gapiruvchilar: {}", words.len(), language.as_deref().unwrap_or("?"), speakers.len().max(1)));
    Ok(Transcript { words, language })
}

fn find_str(v: &Value, keys: &[&str]) -> Option<String> {
    match v {
        Value::Object(o) => keys
            .iter()
            .find_map(|k| o.get(*k).and_then(Value::as_str).map(String::from))
            .or_else(|| o.values().find_map(|x| find_str(x, keys))),
        Value::Array(a) => a.iter().find_map(|x| find_str(x, keys)),
        _ => None,
    }
}

fn num(v: Option<&Value>) -> Option<f64> {
    v.and_then(|x| x.as_f64().or_else(|| x.as_str().and_then(|s| s.parse().ok())))
}

/// Har xil formatdagi natijadan so'zlar ro'yxatini chiqaradi.
pub fn parse_words(v: &Value) -> Vec<Word> {
    // 1) "words" massivi (ElevenLabs formati)
    let mut words = Vec::new();
    collect_words(v, &mut words);
    if !words.is_empty() {
        let ms = words.iter().any(|w: &RawWord| w.2 > 50_000.0) && words.iter().all(|w| w.2 > 10.0);
        let k = if ms { 1.0 } else { 1000.0 };
        let mut out: Vec<Word> = words
            .into_iter()
            .map(|(t, a, b, sp)| Word { text: t, start_ms: (a * k).round() as i64, end_ms: (b * k).round() as i64, speaker: sp })
            .collect();
        out.sort_by_key(|w| w.start_ms);
        return out;
    }
    // 2) faqat segmentlar yoki SRT matni: so'zlarni vaqt bo'yicha teng taqsimlaymiz
    let segs: Vec<Seg> = match v {
        Value::String(s) if s.contains("-->") => crate::srt::parse(s),
        _ => {
            let mut s = Vec::new();
            collect_segments(v, &mut s);
            s
        }
    };
    let mut out = Vec::new();
    for g in segs {
        let toks: Vec<&str> = g.text.split_whitespace().collect();
        let total: usize = toks.iter().map(|t| t.chars().count().max(1)).sum();
        let mut acc = 0usize;
        let dur = (g.end_ms - g.start_ms) as f64;
        for t in toks {
            let a = g.start_ms + (dur * acc as f64 / total as f64) as i64;
            acc += t.chars().count().max(1);
            let b = g.start_ms + (dur * acc as f64 / total as f64) as i64;
            out.push(Word { text: t.to_string(), start_ms: a, end_ms: b, speaker: g.speaker.clone() });
        }
    }
    out
}

type RawWord = (String, f64, f64, Option<String>);

fn collect_words(v: &Value, out: &mut Vec<RawWord>) {
    match v {
        Value::Object(o) => {
            if let Some(Value::Array(a)) = o.get("words") {
                for w in a {
                    let typ = w.get("type").and_then(Value::as_str).unwrap_or("word");
                    if typ != "word" {
                        continue;
                    }
                    let text = w.get("text").or_else(|| w.get("word")).and_then(Value::as_str).unwrap_or("").trim();
                    if let (Some(s), Some(e)) = (num(w.get("start")), num(w.get("end"))) {
                        if !text.is_empty() {
                            let sp = w
                                .get("speaker_id")
                                .or_else(|| w.get("speaker"))
                                .and_then(|x| x.as_str().map(String::from).or_else(|| x.as_i64().map(|n| format!("speaker_{n}"))));
                            out.push((text.to_string(), s, e.max(s), sp));
                        }
                    }
                }
                if !out.is_empty() {
                    return;
                }
            }
            for x in o.values() {
                collect_words(x, out);
            }
        }
        Value::Array(a) => a.iter().for_each(|x| collect_words(x, out)),
        _ => {}
    }
}

fn collect_segments(v: &Value, out: &mut Vec<Seg>) {
    match v {
        Value::Object(o) => {
            if let (Some(s), Some(e), Some(t)) = (num(o.get("start")), num(o.get("end")), o.get("text").and_then(Value::as_str)) {
                let speaker = o.get("speaker_id").or_else(|| o.get("speaker")).and_then(|x| x.as_str()).map(String::from);
                out.push(Seg { start_ms: (s * 1000.0) as i64, end_ms: (e * 1000.0) as i64, text: t.trim().into(), speaker });
                return;
            }
            o.values().for_each(|x| collect_segments(x, out));
        }
        Value::Array(a) => a.iter().for_each(|x| collect_segments(x, out)),
        _ => {}
    }
}

/// So'zlardan SRT segmentlari: pauza, gap oxiri yoki uzunlik bo'yicha.
pub fn words_to_segments(words: &[Word]) -> Vec<Seg> {
    const MAX_MS: i64 = 8000;
    const MAX_CHARS: usize = 120;
    const PAUSE_MS: i64 = 600;
    let mut segs = Vec::new();
    let mut cur: Vec<&Word> = Vec::new();
    let flush = |cur: &mut Vec<&Word>, segs: &mut Vec<Seg>| {
        if let (Some(a), Some(b)) = (cur.first(), cur.last()) {
            let text = join_words(cur.iter().map(|w| w.text.as_str()));
            segs.push(Seg { start_ms: a.start_ms, end_ms: b.end_ms.max(a.start_ms + 200), text, speaker: a.speaker.clone() });
        }
        cur.clear();
    };
    for (i, w) in words.iter().enumerate() {
        if let Some(last) = cur.last() {
            let gap = w.start_ms - last.end_ms;
            let dur = w.end_ms - cur[0].start_ms;
            let chars: usize = cur.iter().map(|x| x.text.chars().count() + 1).sum();
            let ends_sentence = last.text.ends_with(['.', '!', '?', '…', '。', '！', '？']);
            let soft = last.text.ends_with([',', ';', ':', '،']);
            let long_enough = last.end_ms - cur[0].start_ms >= 1200;
            if gap >= PAUSE_MS
                || w.speaker != last.speaker
                || (ends_sentence && long_enough)
                || dur > MAX_MS
                || chars > MAX_CHARS
                || (soft && last.end_ms - cur[0].start_ms > 5000)
            {
                flush(&mut cur, &mut segs);
            }
        }
        cur.push(w);
        let _ = i;
    }
    flush(&mut cur, &mut segs);
    segs
}

fn join_words<'a>(it: impl Iterator<Item = &'a str>) -> String {
    let mut s = String::new();
    for w in it {
        let attach = w.starts_with(['.', ',', '!', '?', ';', ':', '…', ')', '%']) || w.starts_with('\'');
        if !s.is_empty() && !attach {
            s.push(' ');
        }
        s.push_str(w);
    }
    s
}

// ---------------------------------------------------------------- Tarjima
pub async fn translate(c: &Client, segs: &[Seg], target: &str, source_lang: Option<&str>) -> Result<Vec<String>> {
    let lang = langs::get(target).ok_or_else(|| anyhow!("til yo'q: {target}"))?;
    let schema = c.schema(config::MODEL_TRANSLATE).await?;
    let mut out = Vec::with_capacity(segs.len());
    // juda uzun bo'lakni 60 segmentlik guruhlarga bo'lamiz
    for chunk in segs.chunks(60) {
        let items: Vec<Value> = chunk
            .iter()
            .enumerate()
            .map(|(i, s)| {
                let sec = (s.end_ms - s.start_ms) as f64 / 1000.0;
                json!({"i": i, "sec": (sec * 10.0).round() / 10.0, "max_chars": ((sec * 15.0).round() as i64).max(4), "text": s.text})
            })
            .collect();
        let src = source_lang.map(|s| format!(" from {s}")).unwrap_or_default();
        let system = format!(
            "You are a professional dubbing translator. Translate subtitle segments{src} into {} ({}). \
Each translated line will be spoken by a voice actor inside the same time slot, so it MUST fit the duration: \
keep it about as long as the original speech, never longer than max_chars characters; shorten wording naturally if needed, \
but keep the meaning. Natural spoken language, no notes, no brackets, no speaker labels. Numbers as words where natural. \
Return ONLY a JSON array of strings with exactly {} items, in the same order.",
            lang.english, lang.native, chunk.len()
        );
        let prompt = serde_json::to_string(&items)?;
        let mut result = None;
        for attempt in 0..3 {
            let mut input = Map::new();
            let pk = schema.pick(&["prompt", "text", "input"]).unwrap_or_else(|| "prompt".into());
            if let Some(sk) = schema.pick(&["system_instruction", "system_prompt", "system"]) {
                input.insert(sk, json!(system));
                input.insert(pk, json!(prompt));
            } else {
                input.insert(pk, json!(format!("{system}\n\nSegments:\n{prompt}")));
            }
            if schema.has("temperature") {
                input.insert("temperature".into(), json!(0.3));
            }
            if let Some(k) = schema.pick(&["max_output_tokens", "max_tokens"]) {
                input.insert(k, json!(16384));
            }
            let text = replicate::output_text(&c.run(config::MODEL_TRANSLATE, Value::Object(input)).await?);
            match parse_json_array(&text) {
                Some(v) if v.len() == chunk.len() => {
                    c.note(&format!("tarjima: {} ta qator tayyor", v.len()));
                    result = Some(v);
                    break;
                }
                got => c.note(&format!(
                    "tarjima: javob formati mos emas ({} qator kutildi, {} keldi), urinish {}/3. Javob boshi: {}",
                    chunk.len(), got.map(|v| v.len()).unwrap_or(0), attempt + 1,
                    text.chars().take(300).collect::<String>().replace('\n', " ")
                )),
            }
            if attempt == 2 {
                bail!("tarjima: javob formati noto'g'ri");
            }
        }
        out.extend(result.unwrap());
    }
    Ok(out)
}

pub fn parse_json_array(text: &str) -> Option<Vec<String>> {
    let t = text.trim();
    let start = t.find('[')?;
    let end = t.rfind(']')?;
    let v: Value = serde_json::from_str(&t[start..=end]).ok()?;
    v.as_array()?
        .iter()
        .map(|x| match x {
            Value::String(s) => Some(s.trim().to_string()),
            Value::Object(o) => o.get("text").and_then(Value::as_str).map(|s| s.trim().to_string()),
            _ => None,
        })
        .collect()
}

// ---------------------------------------------------------------- TTS
pub struct TtsInfo {
    pub voices: Vec<String>,
}

pub async fn tts_info(c: &Client) -> Result<TtsInfo> {
    let schema = c.schema(config::MODEL_TTS).await?;
    let voices = schema.pick(&["voice", "voice_name", "speaker"]).map(|k| schema.enum_values(&k)).unwrap_or_default();
    Ok(TtsInfo { voices })
}

/// Matnni ovozga aylantiradi va natija faylini `dest` ga yozadi (format: model bergan).
pub async fn tts(c: &Client, text: &str, voice: &str, lang_code: &str, dest: &Path) -> Result<()> {
    let schema = c.schema(config::MODEL_TTS).await?;
    let mut input = Map::new();
    let tk = schema.pick(&["text", "prompt", "input", "script"]).unwrap_or_else(|| "text".into());
    input.insert(tk.clone(), json!(text));
    if let Some(k) = schema.pick(&["voice", "voice_name", "speaker"]) {
        input.insert(k, json!(voice));
    }
    if let Some(l) = langs::get(lang_code) {
        if let Some(k) = schema.pick(&["language_code", "language"]) {
            let opts = schema.enum_values(&k);
            let v = if opts.is_empty() { Some(l.bcp47.to_string()) } else { langs::match_enum(l, &opts) };
            if let Some(v) = v {
                input.insert(k, json!(v));
            }
        }
        // matndan alohida uslub maydoni bo'lsa, tabiiy o'qishni so'raymiz
        if let Some(k) = schema.pick(&["style_instructions", "instructions", "style_prompt"]).filter(|k| *k != tk) {
            input.insert(k, json!(format!("Read naturally in {} as a voice-over, clear and steady.", l.english)));
        }
    }
    let out = c.run(config::MODEL_TTS, Value::Object(input)).await?;
    let url = match replicate::first_url(&out) {
        Some(u) => u,
        None => {
            c.note(&format!("TTS: audio URL topilmadi. Javob: {}", out.to_string().chars().take(300).collect::<String>()));
            bail!("TTS: audio URL yo'q");
        }
    };
    c.note(&format!("TTS ({voice}): {} belgi → audio", text.chars().count()));
    c.download(&url, dest).await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn words_elevenlabs_format() {
        let v = json!({"language_code": "eng", "words": [
            {"text": "Hello", "start": 0.1, "end": 0.5, "type": "word"},
            {"text": " ", "start": 0.5, "end": 0.6, "type": "spacing"},
            {"text": "world.", "start": 0.6, "end": 1.4, "type": "word"},
            {"text": "Next", "start": 2.5, "end": 2.9, "type": "word"}]});
        let w = parse_words(&v);
        assert_eq!(w.len(), 3);
        assert_eq!(w[1].end_ms, 1400);
        let s = words_to_segments(&w);
        assert_eq!(s.len(), 2);
        assert_eq!(s[0].text, "Hello world.");
        assert_eq!(find_str(&v, &["language_code"]).unwrap(), "eng");
    }

    #[test]
    fn segments_fallback() {
        let v = json!({"segments": [{"start": 1.0, "end": 3.0, "text": "bir ikki"}]});
        let w = parse_words(&v);
        assert_eq!(w.len(), 2);
        assert_eq!(w[0].start_ms, 1000);
        assert_eq!(w[1].end_ms, 3000);
    }

    #[test]
    fn json_array_from_chatty_output() {
        let t = "Mana:\n```json\n[\"Salom\", {\"text\": \"Xayr\"}]\n```";
        assert_eq!(parse_json_array(t).unwrap(), vec!["Salom", "Xayr"]);
    }
}
