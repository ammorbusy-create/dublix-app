# Dublix — loyiha holati (yangi chat uchun)

Bu faylni yangi chatdagi Claude birinchi bo'lib o'qisin. Foydalanuvchi bilan **o'zbek tilida** gaplashiladi.

## Nima bu
**Dublix** — Windows va macOS uchun video dublyaj desktop ilovasi (Tauri 2: Rust yadro + vanilla JS interfeys).
Foydalanuvchi o'z **Replicate API kaliti** bilan ishlaydi; obuna Telegram bot orqali sotiladi.
Dizayn: oq-qora, minimal (ElevenLabs uslubida, lekin nusxa emas), interfeys tillari: o'zbek / rus / ingliz.

## Repolar va havolalar
- Kod (private): `engineerammor/dublix`
- Yuklab olish (public): `engineerammor/dublix-releases` → **https://github.com/engineerammor/dublix-releases/releases/latest**
- Server (bot + API + baza): **https://ammorby.pythonanywhere.com** (`server/`, PythonAnywhere) — asosiy.
  Zaxira manzil: https://dublix-api.dublix.workers.dev — `cloud/src/proxy.js` faqat /api/* ni PythonAnywhere'ga uzatadi (RELAY_KEY bilan).
  Ilova ikkala manzilni navbat bilan sinaydi (config.rs: vergul bilan). `cloud/src/index.js` (D1 versiyasi) — arxiv.
- Telegram bot: **@dublix_uz_bot** · Yangiliklar kanali: https://t.me/+ZQJXvVtell8xNTQ6
- Joriy versiya: **v0.2.3** (Cloudflare server)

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

## v0.2.3: ko'p provayder (eng so'nggi)
- `engines.rs`: bosqich bo'yicha xizmat. Loyiha maydonlari `stt` (local|elevenlabs|fal|replicate), `translator`
  ("<xizmat>:<oila>" yoki "manual"), `tts` (google:gemini|elevenlabs:v4|fal:eleven|replicate:eleven|replicate:gemini).
  Model nomlari ish vaqtida ro'yxatdan topiladi (eng yangi versiya). Fikrlash darajasi hamma joyda "medium".
  Narx: 36k kirish + 45k/120k chiqish token/soat (fal narxlari OpenRouter ro'yxatidan).
- `net.rs`: umumiy HTTP, xato kodlari KEY_INVALID:/NO_CREDIT:/NO_KEY:/RATE_LIMIT. Kalitlar: `replicate:<akk>`, `key:<xizmat>:<akk>`.
- `whisper.rs`: whisper.cpp v1.9.6 `whisper-cli` sidecar (CI'da manbadan yig'iladi, `.cache/whisper-bin` keshlanadi),
  model ggml-large-v3-q5_0 (~1.08 GB, HF'dan birinchi ishlatilganda), asl videoda Silero VAD. Re-SRT ham shu tanlangan STT.
- `align.rs`: `phonetic()` (kirill/turk/lotin -> bitta ko'rinish) + `snap_to_silence()` (kesish chetini ±200 ms sukutga).
- Ovoz tanlash: auto va pro rejimda SRT'dan keyin kutadi ("voices"), asl ovoz namunasi barcha rejimlarda. PRO uchun STT bulutda
  bo'lishi shart (diarizatsiya). Qo'lda tarjima varianti auto/pro'da: tarjima kutiladi, keyin avtomatik davom.
- Subtitr: har part `subs.json` -> yakuniy `<nom>_dublix.srt`, foydalanuvchiga alohida fayl (`save_srt`). Videoga yozilmaydi
  (foydalanuvchi shunday so'ragan).
- Sinov: `examples/e2e.rs` (MODE/STT/TRANSLATOR/TTS env), soxta serverlar DUBLIX_<XIZMAT>_BASE orqali (faqat debug/e2e profil).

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

## CLOUDFLARE (yangi server) — `cloud/`
- Worker `dublix-api` + D1 `dublix` joylangan: **https://dublix-api.dublix.workers.dev** (cron har daqiqa: xabar tarqatish +
  webhook'ni avtomatik o'rnatish — BOT_TOKEN kiritilgach/almashtirilgach o'zi setWebhook qiladi).
- `src/index.js` — server/ (Flask) bot va API ning aynan ko'chirmasi. `src/data.js` — matnlar/tariflar (bot.py dan).
  Parol: PBKDF2-SHA256 20k (WebCrypto). Eski werkzeug xeshli akkaunt -> login `password_reset_required`, botda `/password`.
- Sirlar: WEBHOOK_SECRET (Claude qo'ygan), BOT_TOKEN va ADMIN_IDS — foydalanuvchi Cloudflare dashboard'da kiritadi
  (Workers -> dublix-api -> Settings -> Variables and Secrets). Karta/aloqa — botdagi admin paneldan.
- Joylash: `cd cloud && CLOUDFLARE_API_TOKEN=dummy CLOUDFLARE_ACCOUNT_ID=<id> npx wrangler deploy` (proksi haqiqiy tokenni qo'yadi).
  Sessiyadan workers.dev ga to'g'ridan-to'g'ri so'rov yopiq (proksi 403) — tekshirishni foydalanuvchi brauzerda qiladi.
- Sinov: `cd cloud && node test/e2e.mjs` (soxta Telegram + wrangler dev, barcha stsenariylar).
- Qolgan: ilovada API manzilini (config.rs + release.yml `DUBLIX_API_BASE`) yangi Worker'ga o'tkazib yangi versiya;
  PythonAnywhere faqat shundan KEYIN o'chiriladi.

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
