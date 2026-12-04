# Dublix — loyiha holati (yangi chat uchun)

Bu faylni yangi chatdagi Claude birinchi bo'lib o'qisin. Foydalanuvchi bilan **o'zbek tilida** gaplashiladi.

## Nima bu
**Dublix** — Windows va macOS uchun video dublyaj desktop ilovasi (Tauri 2: Rust yadro + vanilla JS interfeys).
Foydalanuvchi o'z **Replicate API kaliti** bilan ishlaydi; obuna Telegram bot orqali sotiladi.
Dizayn: oq-qora, minimal (ElevenLabs uslubida, lekin nusxa emas), interfeys tillari: o'zbek / rus / ingliz.

## Repolar va havolalar
- Kod (private): `engineerammor/dublix`
- Yuklab olish (public): `engineerammor/dublix-releases` → **https://github.com/engineerammor/dublix-releases/releases/latest**
- Server (bot + API): **https://ammorby.pythonanywhere.com** (PythonAnywhere bepul, web app + webhook)
- Telegram bot: **@dublix_uz_bot** · Yangiliklar kanali: https://t.me/+ZQJXvVtell8xNTQ6
- Joriy versiya: **v0.2.2** (yangi kesish usuli) — public sahifada (uchala platforma, public sahifada)

## Tuzilma
```
app/                 Desktop ilova
  ui/                index.html, app.js, i18n.js (uz/ru/en), styles.css
  src-tauri/src/     pipeline.rs (dublyaj jarayoni), models.rs (Replicate modellari), replicate.rs (HTTP, 429, log),
                     separator.rs (MDX-Net ONNX vokal ajratish), timing.rs/timeline.rs (50/50 qoida), align.rs,
                     split.rs (~5 daq partlar), manual.rs (qo'lda rejim prompti), auth.rs (login, qurilma ID),
                     app.rs (Tauri buyruqlari, har akkaunt alohida papka), selftest.rs (--selftest)
  scripts/           prepare-assets.mjs (ffmpeg, yt-dlp, ONNX Runtime 1.23.2, Kim_Vocal_2 modeli), build-mac.sh
server/              Flask API + Telegram bot (bot.py, db.py, app.py), testlar: server/tests
.github/workflows/   release.yml (build), publish.yml (public'ga ko'chirish), release-notes.md
assets/              ikonka (SVG), telegram/ (bot avatarlari)
```

## So'nggi o'zgarishlar (v0.2.2 va server)
- **TTS kesish (align.rs):** so'zlar TARTIB bo'yicha moslanadi (Levenshtein o'xshashlik >= 0.6); kesish chegarasi ikki gap
  orasidagi ENG UZUN pauzada; scribe tashlab ketgan chetdagi so'zlar uchun joy qoldiriladi; zaxira 80/100 ms.
  Scribe'ga AYNAN kesiladigan WAV FLAC qilib yuboriladi. Kesilgan bo'lakdan jimlik olinmaydi. Sun'iy sinovda
  so'z o'rtasidan kesish 81% -> 0.6%. Fon bo'laklari ulanishida 10 ms silliqlash, yumshoq cheklagich (soft_limit),
  partlar uzluksiz PCM audio bilan birlashtiriladi (eski versiyada part ulanishida jimlik bor edi).
- **Server:** PythonAnywhere bepul proksisi tez-tez 503 beradi -> bot javobining oxirgisi Telegram webhook JAVOBI ichida
  qaytariladi (proksisiz); Telegram.call 503 da qayta urinadi; /api/check Telegram'ga hech narsa yubormaydi; token loglarda
  `redact()` bilan yashiriladi. Bot tokeni chatda ochilib qolgani uchun foydalanuvchiga /revoke qilish aytilgan.
- Har akkauntning loyihalari/kaliti alohida; loyiha `log.txt` + jonli Replicate holati; 15 daqiqalik prediction chegarasi.
- CI: build branch push -> uchala platforma -> private Release + `RELEASE_TOKEN` bilan public `dublix-releases` (ishlaydi).
  Public nusxalash qadamidagi `ls` xatosi tuzatilgan. Faqat qayta joylash: `git push origin main:publish`.

## CLOUDFLARE'GA KO'CHISH (foydalanuvchi tasdiqlagan, keyingi chatda bajariladi)
Sabab: PythonAnywhere bepul proksisi tez-tez 503 beradi, 3 oylik uzaytirish kerak. Foydalanuvchi Cloudflare akkaunti ochgan;
API tokeni (Workers Edit + D1 Edit) "Dublix" muhitida Network secret sifatida (host api.cloudflare.com, Authorization: Bearer ...).
Reja:
1. `server/` dagi Flask bot + API ni Cloudflare Worker (JS/TS, `wrangler`) + D1 (SQLite) ga ko'chirish — xatti-harakat AYNAN bir xil:
   bot (uz/ru, akkaunt, tariflar oddiy/PRO, chek -> admin tasdiqlash, admin panel: karta/aloqa/kanal/narxlar/kompyuter soni,
   👮 adminlar, 📣 xabar tarqatish), API: /api/login, /api/check (X-Device-Id, tier), /api/logout, /api/ping, /tg/<secret> webhook.
   Webhook javobi ichida qaytarish usuli shart emas (Workers'da proksi yo'q), lekin zarari yo'q.
2. Xabar tarqatish: Cron Trigger (har daqiqa) bilan.
3. Parol: Workers bepul tarifida CPU 10 ms — PBKDF2 iteratsiyasini moslash (masalan 50–100k, WebCrypto); eski 600k werkzeug
   xeshlari tekshirilmaydi -> botga "Parolni yangilash" tugmasi. Akkauntlar kam (sinov) — foydalanuvchidan so'rash: noldan yoki ko'chirish.
4. Server sirlari (BOT_TOKEN, ADMIN_IDS, WEBHOOK_SECRET, karta) — `wrangler secret put` bilan; BOT_TOKEN ni foydalanuvchi o'zi kiritadi
   (chatga yozdirmaslik). setWebhook -> yangi Worker URL.
5. Ilovada `DUBLIX_API_BASE` (release.yml env va config.rs) ni yangi Worker manziliga o'zgartirib yangi versiya chiqarish.
6. PythonAnywhere faqat yangi versiya chiqqandan KEYIN o'chiriladi.
Testlar: server/tests dagi stsenariylarni Worker uchun ham yozish (miniflare/vitest yoki oddiy fetch testlari).

## Oldingi taklif: tarjima narxini kamaytirish
Foydalanuvchining haqiqiy Replicate cheki (google/gemini-3.1-pro, ~20 daqiqalik video): input 11 884 token ($2/M) = $0.02,
output 63 774 token ($12/M) = $0.77 -> jami $0.79. Output'ning ~50k tokeni "thinking". 1 soat ~ $2.40.
Taklif qilingan (foydalanuvchi hali "qil" demagan — avval tasdiqlatish):
1. Gemini 3.1 Pro uchun fikrlash darajasini pasaytirish (sxemada thinking_level/thinking_budget bo'lsa) -> ~4x arzon.
2. Sozlamalarda "Tarjima modeli" tanlovi: Gemini 3.1 Pro / Gemini 3 Flash (~20x arzon) / GPT-5 mini / Claude Sonnet 5.5.
   models.rs translate() model nomini parametr qilib olsin (hozir config::MODEL_TRANSLATE).
3. Har loyihada haqiqiy xarajat: Replicate prediction `metrics` (input/output token) -> loyiha sahifasida $ ko'rinsin.
Eslatma: bu sessiyadagi Replicate ulanish tokeni ishlamaydi (401) — narxlarni foydalanuvchi replicate.com'dan beradi.

## Dublyaj usuli (foydalanuvchiniki — o'zgartirilmaydi)
1. To'liq SRT: `elevenlabs/scribe-v2` (so'z vaqtlari). 2. Video >6 daq bo'lsa ~5 daqiqalik partlar, kesish SRT segmenti oxirida.
3. Har part navbat bilan: tarjima (`google/gemini-3.1-pro`, vaqtga mos) → TTS (`google/gemini-3.8-flash-tts`, to'liq matn) →
   TTS'ni qayta scribe-v2 (so'z vaqtlari) → segmentlarga kesish → `f = TTS/slot`: 0.5<f≤1.5 faqat audio; aks holda
   maqsad=(slot+TTS)/2, audio ham video ham shunga (50/50) → fon (MDX-Net) + ovoz + video yig'ish (FFmpeg). 4. Partlar ulanadi.

## Rejimlar
- **Avtomatik** — bitta ovoz. **Qo'lda** — tarjima prompti (ChatGPT/Gemini/Claude) va TTS (AI Studio/ElevenLabs) foydalanuvchi qiladi.
- **PRO: har bir gapiruvchi o'z ovozida** (scribe diarize, har speakerga ovoz, navbat bilan TTS). Har rejimda "Fon ovozi saqlansinmi?".
- Tariflar (botda o'zgartiriladi): Oddiy 20k/hafta, 50k/oy, 100k/3oy; PRO 50k/hafta, 200k/oy. Oddiy = 1–2 rejim, PRO = hammasi.

## Muhim qarorlar
- Akkaunt birinchi kirgan kompyuterga bog'lanadi (apparat ID); admin botda `/reset_device username`.
- Har akkauntning loyihalari va Replicate kaliti alohida (`users/<username>/`).
- Web/telefon versiya **qilinmaydi** (foydalanuvchi qarori) — faqat kompyuter.
- Mac'da hardened runtime o'chirilgan (yt-dlp/ONNX kutubxonalari uchun). Ilovalar imzolanmagan — o'rnatish yo'riqnomasi release-notes.md da.

## Yangi versiya chiqarish (Claude qiladi)
1. `app/src-tauri/tauri.conf.json`, `Cargo.toml`, `package.json` da versiyani oshirish → `main` ga commit/push.
2. `git push origin main:build` → GitHub uchala platformani yig'adi (Windows/Intel'da selftest), private Release'ga va
   `RELEASE_TOKEN` orqali public `dublix-releases` ga joylaydi. Commit xabarida `[win]` — faqat Windows.
3. Faqat qayta joylash: `git push origin main:publish`.
- Build xatosi bo'lsa log **Issue** bo'lib ochiladi (Actions API sessiyadan yopiq — Issue/check-runs orqali kuzatiladi).
- GitHub bepul daqiqalari: Mac daqiqasi 10× — keraksiz build qilmaslik, o'zgarishlarni yig'ib bitta versiyada chiqarish.
- Server yangilash: `server/PYTHONANYWHERE_YANGILASH.txt` dagi bitta buyruq (PythonAnywhere Bash konsolida).

## Sinov
- Rust: `cd app/src-tauri && cargo test --lib` (32 test). Server: `cd server && python -m pytest -q tests` (12 test).
- E2E (soxta Replicate bilan): `app/src-tauri/examples/e2e.rs` (MODE=auto|manual|pro).

## Keyingi ish: taqdimot videosi
Maqsad: Dublix'ni ko'rsatadigan demo/reklama video (GitHub README, Telegram kanal uchun) — "oldin/keyin" dublyaj namunasi,
ilova interfeysi, 3 rejim. Ilova ekran rasmlari kerak bo'lsa: `app/ui` ni soxta `window.__TAURI__` bilan brauzerda ochib
Playwright bilan suratga olish mumkin (avval shunday qilingan).
