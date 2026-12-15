//! Microsoft Edge "o'qib berish" TTS (bepul, internet kerak, kalit kerak emas).
//! Protokol `edge-tts` 7.4.2 (Python) bilan bir xil: WebSocket, SSML, mp3 24 kHz; Sec-MS-GEC v2 tokeni.
use anyhow::{anyhow, bail, Result};
use futures_util::{SinkExt, StreamExt};
use serde::{Deserialize, Serialize};
use std::path::Path;
use std::time::Duration;
use tokio_tungstenite::tungstenite::{client::IntoClientRequest, http::HeaderValue, Message};

pub const TRUSTED_CLIENT_TOKEN: &str = "6A5AA1D4EAFF4E9FB37E23D68491D6F4";
const BASE: &str = "speech.platform.bing.com/consumer/speech/synthesize/readaloud";
const CHROMIUM_FULL: &str = "143.0.3650.75";
const CHROMIUM_MAJOR: &str = "143";
const WIN_EPOCH: i64 = 11_644_473_600;

fn user_agent() -> String {
    format!("Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/{CHROMIUM_MAJOR}.0.0.0 Safari/537.36 Edg/{CHROMIUM_MAJOR}.0.0.0")
}
fn gec_version() -> String {
    format!("2-{CHROMIUM_FULL}")
}

// ------------------------------------------------------------------ Sec-MS-GEC v2 (edge_tts/drm.py dan aynan)
const SHA256_INITIAL: [u32; 8] = [0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c, 0x1f83d9ab, 0x5be0cd19];
const SHA256_STATE: [u32; 8] = [0xfd9fbea2, 0x91243ce7, 0xbe499094, 0xcd2e1e0a, 0x6c006f49, 0x4bd35ab, 0xfeb0a7e4, 0x3effbd2];
const SHA256_SCHEDULE: [u32; 14] = [0xeb24bf9e, 0x1558691f, 0xa0c09ee2, 0xcfa32ba, 0xa622ee8c, 0xd1dd9491, 0xc0dd25a0, 0xf9e70ab6, 0xf0c31573, 0x7058ce4e, 0x7188e606, 0xe5ab33, 0xd258b060, 0x72766564];
const K: [u32; 64] = [
    0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4, 0xab1c5ed5, 0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3,
    0x72be5d74, 0x80deb1fe, 0x9bdc06a7, 0xc19bf174, 0xe49b69c1, 0xefbe4786, 0xfc19dc6, 0x240ca1cc, 0x2de92c6f, 0x4a7484aa, 0x5cb0a9dc, 0x76f988da,
    0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7, 0xc6e00bf3, 0xd5a79147, 0x6ca6351, 0x14292967, 0x27b70a85, 0x2e1b2138, 0x4d2c6dfc, 0x53380d13,
    0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85, 0xa2bfe8a1, 0xa81a664b, 0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070,
    0x19a4c116, 0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3, 0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208,
    0x90befffa, 0xa4506ceb, 0xbef9a3f7, 0xc67178f2,
];
const SHA256_ADJUSTMENT: u32 = 0xc9dc06a7;
const SIGMA0_ADJ: u32 = 0x59c0b80;
const SIGMA1_ADJ: u32 = 0xb92c0;
const CS64_COEFFICIENTS: [(u32, u32); 14] = [
    (0xe82e91b1, 0xb32700d0), (0x44de24c6, 0x88dff51d), (0x3beb65bc, 0x29514038), (0xc89c5933, 0xb328cbdf), (0x8d1ec211, 0xd405b4d5),
    (0x314ef5d5, 0x26e55f3c), (0xe92491b1, 0x607801c6), (0xf0a5b9d5, 0x82b2c1fb), (0x6064cf3, 0xfa51a3da), (0xda79fa60, 0x207cc464),
    (0xbed20560, 0x3c3c74f3), (0x89f9c9f8, 0xd2d14b61), (0x35fa38c6, 0xbb04a2c1), (0xcb49e3c6, 0xc5626167),
];
const CS64_FACTOR: u32 = 0x82893933;
const CS64_ADJ0: u32 = 0xf2f90b1a;
const CS64_ADJ1: u32 = 0xb1a0000;

fn s0(x: u32) -> u32 {
    x.rotate_right(7) ^ x.rotate_right(18) ^ (x >> 3)
}
fn s1(x: u32) -> u32 {
    x.rotate_right(17) ^ x.rotate_right(19) ^ (x >> 10)
}
fn rol16(x: u32) -> u32 {
    x.rotate_left(16)
}

/// SHA-256 raundlari `first`..64 (qo'shishsiz, ishchi registrlar qaytadi).
fn rounds(state: [u32; 8], w: &[u32], first: usize) -> [u32; 8] {
    let mut consts = K;
    if first == 14 {
        consts[14] = SHA256_ADJUSTMENT;
    }
    let [mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut h] = state;
    for i in first..64 {
        let t1 = h
            .wrapping_add(e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25))
            .wrapping_add(g ^ (e & (f ^ g)))
            .wrapping_add(consts[i])
            .wrapping_add(w[i]);
        let t2 = (a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22)).wrapping_add((a & b) | (c & (a | b)));
        h = g;
        g = f;
        f = e;
        e = d.wrapping_add(t1);
        d = c;
        c = b;
        b = a;
        a = t1.wrapping_add(t2);
    }
    [a, b, c, d, e, f, g, h]
}

fn expand(w: &mut Vec<u32>, first: usize) {
    for i in first..64 {
        let v = s1(w[i - 2]).wrapping_add(w[i - 7]).wrapping_add(s0(w[i - 15])).wrapping_add(w[i - 16]);
        w.push(v);
    }
}

fn sha_init(d7: &[u8]) -> [u32; 8] {
    let mut w: Vec<u32> = vec![0; 14];
    w.push(u32::from_be_bytes([0, d7[0], d7[1], d7[2]]));
    w.push(u32::from_be_bytes([d7[3], d7[4], d7[5], d7[6]]));
    for i in 16..30 {
        let mut v = SHA256_SCHEDULE[i - 16];
        if i - 2 >= 14 {
            v = v.wrapping_add(if i == 16 { s1(w[i - 2]) ^ SIGMA1_ADJ } else { s1(w[i - 2]) });
        }
        if i - 7 >= 14 {
            v = v.wrapping_add(w[i - 7]);
        }
        if i - 15 >= 14 {
            v = v.wrapping_add(if i == 29 { s0(w[i - 15]) ^ SIGMA0_ADJ } else { s0(w[i - 15]) });
        }
        w.push(v);
    }
    let w30 = s1(w[28]).wrapping_add(w[23]).wrapping_add(s0(w[15])).wrapping_add(w[14]).wrapping_add(SHA256_ADJUSTMENT).wrapping_sub(K[14]);
    w.push(w30);
    expand(&mut w, 31);
    let work = rounds(SHA256_STATE, &w, 14);
    let mut out = [0u32; 8];
    for i in 0..8 {
        out[i] = SHA256_INITIAL[i].wrapping_add(work[i]);
    }
    out
}

fn sha_digest(data: &[u8]) -> [u8; 32] {
    let length = 57 + data.len();
    let mut padded = data[7..].to_vec();
    padded.push(0x80);
    let zeros = (55i64 - length as i64).rem_euclid(64) as usize;
    padded.extend(std::iter::repeat_n(0u8, zeros));
    padded.extend(((length * 8) as u64).to_be_bytes());
    let mut state = sha_init(&data[..7]);
    for block in padded.chunks(64) {
        let mut w: Vec<u32> = block.chunks(4).map(|c| u32::from_be_bytes([c[0], c[1], c[2], c[3]])).collect();
        expand(&mut w, 16);
        let work = rounds(state, &w, 0);
        for i in 0..8 {
            state[i] = state[i].wrapping_add(work[i]);
        }
    }
    let mut out = [0u8; 32];
    for i in 0..8 {
        out[i * 4..i * 4 + 4].copy_from_slice(&state[i].to_be_bytes());
    }
    out
}

fn words_le4_even(data: &[u8]) -> Vec<u32> {
    let mut p = data.to_vec();
    while p.len() % 4 != 0 {
        p.push(0);
    }
    let mut w: Vec<u32> = p.chunks(4).map(|c| u32::from_le_bytes([c[0], c[1], c[2], c[3]])).collect();
    if w.len() % 2 == 1 {
        w.push(0);
    }
    w
}

fn cs64(data: &[u8], digest: &[u8; 32]) -> (u32, u32) {
    let key_a = u32::from_le_bytes([digest[0], digest[1], digest[2], digest[3]]) | 1;
    let key_b = u32::from_le_bytes([digest[4], digest[5], digest[6], digest[7]]) | 1;
    let factors = [key_a.wrapping_mul(CS64_FACTOR), key_b.wrapping_mul(CS64_FACTOR)];
    let mut terms: Vec<u32> = CS64_COEFFICIENTS.iter().enumerate().map(|(i, (c, _))| c.wrapping_mul(factors[i % 2])).collect();
    let mut offsets: Vec<u32> = CS64_COEFFICIENTS.iter().map(|(_, o)| *o).collect();
    let mut input = vec![0u8];
    input.extend_from_slice(data);
    for (i, word) in words_le4_even(&input).into_iter().enumerate() {
        let even = i % 2 == 0;
        let mut term = word.wrapping_mul(if even { key_a } else { key_b });
        let mut off = rol16(word).wrapping_mul(if even { 0xEF0569FB } else { 0xC31713DB });
        if i == 0 {
            term = term.wrapping_add(CS64_ADJ0.wrapping_mul(factors[0]));
            off = off.wrapping_add(CS64_ADJ1);
        }
        terms.push(term);
        offsets.push(off);
    }
    let (mut swap_acc, mut swap_last, mut state, mut acc) = (0u32, 0u32, 0u32, 0u32);
    let mut i = 0;
    while i + 1 < terms.len() {
        let (x, y) = (terms[i], terms[i + 1]);
        let t = rol16(offsets[i].wrapping_add(x));
        let q = t.wrapping_mul(0x76F50F34);
        swap_acc = swap_acc.wrapping_add(rol16(q).wrapping_mul(0xC3EFEA97).wrapping_add(q));
        let t = rol16(offsets[i + 1].wrapping_add(y));
        let q = t.wrapping_mul(0x1881CE3C);
        swap_last = rol16(q).wrapping_mul(0x35BD1EC9).wrapping_add(q);
        swap_acc = swap_acc.wrapping_add(swap_last);

        state = state.wrapping_mul(key_a).wrapping_add(x);
        state = rol16(state).wrapping_mul(0xCF98B111);
        state = rol16(state).wrapping_mul(0x87085B9F);
        state = rol16(state).wrapping_mul(0x12CEB96D);
        state = rol16(state).wrapping_mul(0x257E1D83);
        acc = acc.wrapping_add(state);
        let mut t = state.wrapping_mul(key_b).wrapping_add(y);
        t = rol16(t).wrapping_mul(0xA27416F5);
        t = rol16(t).wrapping_mul(0xD38396FF);
        state = rol16(rol16(t).wrapping_mul(0x7C932B89)).wrapping_mul(0xBFA49F69);
        acc = acc.wrapping_add(state);
        i += 2;
    }
    (swap_last ^ state, swap_acc ^ acc)
}

/// Sec-MS-GEC tokeni ("<16 hex>-<64 hex>"), vaqt 5 daqiqaga yaxlitlanadi.
pub fn sec_ms_gec(unix_secs: f64) -> String {
    let mut secs = unix_secs.floor() as i64 + WIN_EPOCH;
    secs -= secs.rem_euclid(300);
    let s = format!("{}{}", secs as i128 * 10_000_000, TRUSTED_CLIENT_TOKEN);
    let digest = sha_digest(s.as_bytes());
    let (a, b) = cs64(s.as_bytes(), &digest);
    let mut c = a.to_le_bytes().to_vec();
    c.extend(b.to_le_bytes());
    format!("{}-{}", hex::encode_upper(c), hex::encode_upper(digest))
}

fn now_secs() -> f64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs_f64()).unwrap_or(0.0) + skew()
}

// Kompyuter soati noto'g'ri bo'lsa server vaqtiga moslashtiramiz
static SKEW: std::sync::Mutex<f64> = std::sync::Mutex::new(0.0);
fn skew() -> f64 {
    *SKEW.lock().unwrap()
}

fn muid() -> String {
    uuid::Uuid::new_v4().simple().to_string().to_uppercase()
}

// ------------------------------------------------------------------ ovozlar
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Voice {
    #[serde(rename = "ShortName")]
    pub short_name: String,
    #[serde(rename = "Gender", default)]
    pub gender: String,
    #[serde(rename = "Locale", default)]
    pub locale: String,
    #[serde(rename = "FriendlyName", default)]
    pub friendly: String,
}

pub async fn voices() -> Result<Vec<Voice>> {
    let url = format!("https://{BASE}/voices/list?trustedclienttoken={TRUSTED_CLIENT_TOKEN}&Sec-MS-GEC={}&Sec-MS-GEC-Version={}", sec_ms_gec(now_secs()), gec_version());
    let http = reqwest::Client::builder().timeout(Duration::from_secs(30)).build()?;
    let r = http
        .get(&url)
        .header("User-Agent", user_agent())
        .header("Accept", "*/*")
        .header("Accept-Language", "en-US,en;q=0.9")
        .header("Cookie", format!("muid={};", muid()))
        .send()
        .await
        .map_err(|e| anyhow!("EDGE_OFFLINE: {e}"))?;
    if !r.status().is_success() {
        bail!("EDGE_HTTP:{}", r.status());
    }
    Ok(r.json().await?)
}

// ------------------------------------------------------------------ sintez
fn xml_escape(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;").replace('\'', "&apos;")
}

/// Matnni ~3000 baytlik bo'laklarga bo'lish (qator/gap chegarasida).
fn split_text(text: &str, max: usize) -> Vec<String> {
    let mut out = vec![];
    let mut cur = String::new();
    for line in text.split_inclusive(['\n', '.', '!', '?']) {
        if !cur.is_empty() && cur.len() + line.len() > max {
            out.push(std::mem::take(&mut cur));
        }
        if line.len() > max {
            // juda uzun gap: so'z chegarasida
            for w in line.split_inclusive(' ') {
                if !cur.is_empty() && cur.len() + w.len() > max {
                    out.push(std::mem::take(&mut cur));
                }
                cur.push_str(w);
            }
        } else {
            cur.push_str(line);
        }
    }
    if !cur.trim().is_empty() {
        out.push(cur);
    }
    out.into_iter().filter(|s| !s.trim().is_empty()).collect()
}

fn js_date() -> String {
    // "Mon Dec 15 2026 10:00:00 GMT+0000 (Coordinated Universal Time)"
    let t = now_secs() as i64;
    let days = t.div_euclid(86400);
    let secs = t.rem_euclid(86400);
    let (y, m, d) = civil_from_days(days);
    let wd = ["Thu", "Fri", "Sat", "Sun", "Mon", "Tue", "Wed"][days.rem_euclid(7) as usize];
    let mon = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"][(m - 1) as usize];
    format!("{wd} {mon} {d:02} {y} {:02}:{:02}:{:02} GMT+0000 (Coordinated Universal Time)", secs / 3600, secs / 60 % 60, secs % 60)
}

fn civil_from_days(z: i64) -> (i64, i64, i64) {
    let z = z + 719468;
    let era = z.div_euclid(146097);
    let doe = z - era * 146097;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    (if m <= 2 { y + 1 } else { y }, m, d)
}

async fn synth_one(text: &str, voice: &str, rate: &str) -> Result<Vec<u8>> {
    let url = format!(
        "wss://{BASE}/edge/v1?TrustedClientToken={TRUSTED_CLIENT_TOKEN}&ConnectionId={}&Sec-MS-GEC={}&Sec-MS-GEC-Version={}",
        uuid::Uuid::new_v4().simple(),
        sec_ms_gec(now_secs()),
        gec_version()
    );
    let mut req = url.into_client_request()?;
    let h = req.headers_mut();
    h.insert("Pragma", HeaderValue::from_static("no-cache"));
    h.insert("Cache-Control", HeaderValue::from_static("no-cache"));
    h.insert("Origin", HeaderValue::from_static("chrome-extension://jdiccldimpdaibmpdkjnbmckianbfold"));
    h.insert("User-Agent", HeaderValue::from_str(&user_agent())?);
    h.insert("Accept-Language", HeaderValue::from_static("en-US,en;q=0.9"));
    h.insert("Cookie", HeaderValue::from_str(&format!("muid={};", muid()))?);
    let (mut ws, resp) = match tokio::time::timeout(Duration::from_secs(30), tokio_tungstenite::connect_async(req)).await {
        Err(_) => bail!("EDGE_OFFLINE: ulanish vaqti tugadi"),
        Ok(Err(tokio_tungstenite::tungstenite::Error::Http(r))) => {
            // 403: soat farqi bo'lishi mumkin — server vaqtiga moslashamiz
            if let Some(date) = r.headers().get("Date").and_then(|d| d.to_str().ok()).and_then(parse_http_date) {
                let real = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs_f64()).unwrap_or(0.0);
                *SKEW.lock().unwrap() = date - real;
            }
            bail!("EDGE_HTTP:{}", r.status());
        }
        Ok(Err(e)) => bail!("EDGE_OFFLINE: {e}"),
        Ok(Ok(x)) => x,
    };
    let _ = resp;
    let cfg = format!(
        "X-Timestamp:{}\r\nContent-Type:application/json; charset=utf-8\r\nPath:speech.config\r\n\r\n{{\"context\":{{\"synthesis\":{{\"audio\":{{\"metadataoptions\":{{\"sentenceBoundaryEnabled\":\"false\",\"wordBoundaryEnabled\":\"false\"}},\"outputFormat\":\"audio-24khz-48kbitrate-mono-mp3\"}}}}}}}}\r\n",
        js_date()
    );
    ws.send(Message::Text(cfg.into())).await?;
    let ssml = format!(
        "<speak version='1.0' xmlns='http://www.w3.org/2001/10/synthesis' xml:lang='en-US'><voice name='{}'><prosody pitch='+0Hz' rate='{rate}' volume='+0%'>{}</prosody></voice></speak>",
        xml_escape(voice),
        xml_escape(text)
    );
    let msg = format!(
        "X-RequestId:{}\r\nContent-Type:application/ssml+xml\r\nX-Timestamp:{}Z\r\nPath:ssml\r\n\r\n{ssml}",
        uuid::Uuid::new_v4().simple(),
        js_date()
    );
    ws.send(Message::Text(msg.into())).await?;
    let mut audio = vec![];
    let mut ended = false;
    loop {
        let next = tokio::time::timeout(Duration::from_secs(60), ws.next()).await.map_err(|_| anyhow!("EDGE_OFFLINE: javob kelmadi"))?;
        let Some(m) = next else { break };
        match m? {
            Message::Text(t) => {
                if t.contains("Path:turn.end") {
                    ended = true;
                    break;
                }
            }
            Message::Binary(b) => {
                if b.len() < 2 {
                    continue;
                }
                let hl = u16::from_be_bytes([b[0], b[1]]) as usize;
                if hl + 2 > b.len() {
                    continue;
                }
                let head = String::from_utf8_lossy(&b[2..2 + hl]);
                if head.contains("Path:audio") && head.contains("Content-Type:audio/mpeg") {
                    audio.extend_from_slice(&b[2 + hl..]);
                }
            }
            Message::Close(_) => break,
            _ => {}
        }
    }
    let _ = ws.close(None).await;
    if !ended || audio.is_empty() {
        bail!("EDGE_NO_AUDIO");
    }
    Ok(audio)
}

fn parse_http_date(s: &str) -> Option<f64> {
    // "Tue, 15 Dec 2026 10:00:00 GMT"
    let p: Vec<&str> = s.split_whitespace().collect();
    if p.len() < 5 {
        return None;
    }
    let d: i64 = p[1].parse().ok()?;
    let m = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"].iter().position(|x| *x == p[2])? as i64 + 1;
    let y: i64 = p[3].parse().ok()?;
    let hms: Vec<i64> = p[4].split(':').filter_map(|x| x.parse().ok()).collect();
    if hms.len() != 3 {
        return None;
    }
    let (yy, mm) = if m <= 2 { (y - 1, m + 9) } else { (y, m - 3) };
    let era = yy.div_euclid(400);
    let yoe = yy - era * 400;
    let doy = (153 * mm + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    let days = era * 146097 + doe - 719468;
    Some((days * 86400 + hms[0] * 3600 + hms[1] * 60 + hms[2]) as f64)
}

/// Matn -> mp3 fayl. Uzun matn bo'laklarga bo'linadi, mp3 bo'laklari ketma-ket ulanadi.
pub async fn synthesize(text: &str, voice: &str, dest: &Path) -> Result<()> {
    let mut all = vec![];
    for chunk in split_text(text, 3000) {
        let mut last = None;
        let mut got = None;
        for attempt in 0..3u64 {
            match synth_one(&chunk, voice, "+0%").await {
                Ok(a) => {
                    got = Some(a);
                    break;
                }
                Err(e) => {
                    last = Some(e);
                    tokio::time::sleep(Duration::from_millis(800 * (attempt + 1))).await;
                }
            }
        }
        match got {
            Some(a) => all.extend(a),
            None => return Err(last.unwrap()),
        }
    }
    tokio::fs::write(dest, all).await?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn token_matches_python_edge_tts() {
        // edge_tts.drm.generate_sec_ms_gec_v2(ts) natijalari (7.4.2)
        assert_eq!(sec_ms_gec(1700000000.0), "2CD23A2CA0B2595A-F3C846C370E05F9CC83ACC5F995C5F5D87A4D0F14CE8936A0F902E64099E38A2");
        assert_eq!(sec_ms_gec(1765800000.0), "B9B5447115B4FD1A-6BB36279F5B3D1B53F84F786AF05C81A86909ABE30E695496BBE88FFAE2E3E83");
        assert_eq!(sec_ms_gec(1800000123.5), "99E54519B490BE5C-E162DB0977FBDCB9B86DD8148BF1BCDC3C0303176CE39852A42B415935C20654");
    }

    #[test]
    fn dates() {
        assert_eq!(civil_from_days(0), (1970, 1, 1));
        assert_eq!(parse_http_date("Thu, 01 Jan 1970 00:01:00 GMT"), Some(60.0));
        assert_eq!(parse_http_date("Tue, 15 Dec 2026 10:00:00 GMT"), Some(1797328800.0));
    }

    #[test]
    fn splits_long_text() {
        let t = "Salom. ".repeat(1000);
        let parts = split_text(&t, 3000);
        assert!(parts.len() >= 3 && parts.iter().all(|p| p.len() <= 3000));
        assert_eq!(parts.concat(), t);
    }
}
