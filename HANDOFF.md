# Dublix — loyiha holati (yangi chat uchun)

Bu faylni yangi chatdagi Claude birinchi bo'lib o'qisin. Foydalanuvchi bilan **o'zbek tilida** gaplashiladi.

## Nima bu
**Dublix** — Windows va macOS uchun video dublyaj desktop ilovasi (Tauri 2: Rust yadro + vanilla JS interfeys).
**v0.3.0 dan boshlab hammasi foydalanuvchi kompyuterida** — API kalitlari yo'q (Replicate/ElevenLabs/fal/Google kodi olib tashlangan).
Obuna Telegram bot orqali sotiladi. Dizayn: oq-qora, minimal, interfeys tillari: o'zbek / rus / ingliz.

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

## REJA: Web versiya (telefonlar uchun) — Modal serverda (2026-12-18, Ammor qarori)
Eski «web/telefon qilinmaydi» qarori O'ZGARDI. Kompyuter ilovasi o'z holicha qoladi; qo'shimcha web versiya:
- **Sayt:** dublix.vercel.app (o'sha manzil — Google Search Console ulangan; `google3a00b69f27901041.html`,
  verification tegi, SEO matnlari, sitemap/robots SAQLANADI). Bosh sahifa yangi dizayn: yuqorida «Dublyaj qilish»
  (web, `/app` — telefon va PC brauzerda), pastda «Kompyuter ilovasi» (Windows/Mac yuklab olish). Avval Ammor'ga
  ko'rsatiladi, keyin push.
- **Webda:** faqat video FAYL (link/yt-dlp yo'q), faqat **Edge TTS**, **Qo'lda rejim 3 turi bilan** (bitta audio /
  har gapiruvchiga fayl / bitta + klon Seed-VC). Tarjima qo'lda (prompt → ChatGPT va b.).
- **Server: Modal.com** (Starter: $30/oy kredit, 250 konteyner + 10 GPU). Har foydalanuvchiga alohida konteyner,
  faqat ish paytida yonadi (scale-to-zero, memory snapshot, `modal deploy`).
  - CPU konteyner: Whisper large-v3, MDX (fon/vokal), diarizatsiya, Edge, ffmpeg. Dublyaj kodi = ilovadagi Rust
    pipeline (interfeyssiz Linux dastur) — 50/50, align/timing/timeline/split, ffmpeg O'ZGARMAYDI.
  - GPU (T4) faqat qo'lda rejim 3-turi tanlanganda, faqat Seed-VC qadami uchun. 10 tadan ortig'i navbatda
    (Modal o'zi kutadi); saytda «Navbatdasiz, oldingizda N kishi».
  - Tarjimani kutish paytida server o'chadi, loyiha Modal Volume'da.
- **Cloudflare Worker** (`cloud/`): web uchun kirish/obuna, ish boshlash, holat, daqiqa balansi. Modal kaliti
  telefonga hech qachon tushmaydi.
- **Tariflar alohida:** ilova — kuniga 10 000 so'm cheksiz; web — daqiqa paketlari (narx sinovdan keyin).
- **Bosqichlar:** 1) Modal akkaunt (Ammor) + `modal setup` Ammor Mac'ida (brauzerda tasdiq, token chatga yozilmaydi)
  → 5 daqiqalik videoda narx/vaqt o'lchash; 2) Worker web API; 3) sayt + `/app`; 4) botda web paketlari.

## v0.4.5 (eng so'nggi)
- **STS: Seed-VC** (v1 `seed-uvit-whisper-small-wavenet`, 22 kHz, Whisper-small kodlovchi → ko'p tilli, uzunlik aynan saqlanadi). Chatterbox VC olib tashlandi.
  - Seed-VC kodi GPL-3.0 — ilova bilan birga kelmaydi: o'rnatishda `dublix-releases` → `models-v1` → `seedvc-code-51383ef.zip`
    (`scripts/models/seedvc_pack.sh`, workflow `models-seedvc.yml`, branch `models-seedvc`). `<models>/seed-vc/code` ga ochiladi.
  - `worker/seedvc_engine.py` (GPL-3.0) — inference.py asosida; diffuziya qadamlari: cuda 25 / mps 15 / cpu 10; MPS xato bersa CPU.
  - Qo'shimcha paketlar: munch, einops, matplotlib (numpy<2 saqlanadi). Og'irliklar HF keshida (~1.85 GB).
  - Eski loyihadagi `vc: "chatterbox-vc"` → `engines::vc_id` / `Project::migrate` → `seed-vc`.
- **Silero to'liq olib tashlandi** (model, worker, ovozlar, UI). `tts: "silero"` loyihalar → `edge`, ovozlar qayta tanlanadi. `cleanup_removed` fayllarni o'chiradi. (Whisper VAD — `silero-vad.bin` — boshqa narsa, qoladi.)
- **Whisper takror halqasi** (uzun video, 3–4-partlarda bitta gap qaytarilardi): `-mc 0` + `whisper::drop_repeats` (3–40 so'zli gap ketma-ket ≥3 marta → bittasi qoladi).
- Sinov: 60 lib test; e2e Edge + Seed-VC (dialog.mp4, 17.84 s → 17.84 s).

## v0.4.4
- Qo'lda audio 3 turi (`Project.upload_split`, `upload_per_speaker()`): bitta / har gapiruvchiga alohida fayl
  (`manual_audio_<speaker>.*`, matn `manual_info.by_speaker`, gapiruvchilar `translated_with_speakers` — translated.srt
  belgini saqlamaydi, source_segs.json dan) / bitta + klon (vc). Kesish o'sha `cut_audio` + 50/50.
- O'zbekcha Chatterbox (UAzimov) OLIB TASHLANDI (Ammor qarori); `cleanup_removed` eski fayllarni o'chiradi.
  models-v1 relizidagi t3_uz fayllari endi ishlatilmaydi.
- `media::exact_fps` (23.98 -> 24000/1001). ffmpeg/50-50 o'zgarmagan (Ammor: "ffmpeg yaxshi ishlayapti").

## v0.4.0: toza ovozdan SRT, yangi ovozlar
- **SRT oldidan vokal ajratish** (`pipeline::clean_voice_for_stt`): butun audio 5 daqiqalik bo'laklarda (2 s ustma-ust,
  silliq o'tish) MDX bilan ajratiladi → Whisper/diarizatsiya faqat vokalni eshitadi (balandlik −1 dBFS gacha ko'tariladi).
  Fon `work/background_full.wav` ga yoziladi, partlar undan aniq kesib oladi (formula o'sha: fon = aralash − vokal).
  Tarjima/TTS/kesish/50-50/joylash tegilmagan. 0 dB SNR sinovda eski usul vaqtlarni buzgan, yangisi toza videodek.
- **SRT 3 varianti** (`whisper::VARIANTS`): whisper (q5) / whisper-q8 / whisper-f16; o'rnatilganlarning eng kuchlisi ishlatiladi;
  talab "whisper" = istalgan variant. q8 rasmiy omborda yo'q → `models` branch workflow (`.github/workflows/models.yml`) yasaydi.
- **Yangi TTS:** `chatterbox` + uz → `chatterbox-uz` (UAzimov LoRA, `scripts/models/merge_uz.py` bilan birlashtirilgan, models-v1 relizda);
  `silero` (v5_cis_base_nostress, faqat MIT ovozlari, `engines::SILERO_VOICES`); `kokoro` (ONNX int8; kokoro-onnx paketi numpy>=2 talab
  qilgani uchun inference worker ichiga ko'chirilgan; phonemizer-fork + espeakng-loader — GPL-3, foydalanuvchi venv'iga o'rnatiladi).
- **UI'da model nomlari yo'q** — faqat vazifa, sifat, RAM, CPU/GPU tezligi. Mualliflar: `worker/THIRD_PARTY_LICENSES.txt`.
- Modellar kartasida «Eshitib ko'rish» (til → ovoz → ▶); namuna `voices/` ga bir marta yoziladi.
- Kutilmoqda: qozoq/qirg'iz/tojik Chatterbox (Tohirju/chatterbox-mtl-central-asian — gated, Ammor kirish so'raydi).

## v0.3.0: to'liq lokal
- **Bitta rejim — "Oddiy dublyaj"** (`mode: "simple"`). Tarjima doim qo'lda: prompt + ChatGPT/Gemini/DeepSeek/Claude havolalari.
  Loyiha maydonlari: `tts` = `edge` | `chatterbox` | `upload` (foydalanuvchi audio yuklaydi), `vc` = `none` | `chatterbox-vc`,
  `diarize` (bool), `speakers_n` (0 = avto), `voices` (speaker -> Edge ovoz nomi yoki Chatterbox `clone`/`default`).
  Eski (bulut) loyihalar `is_legacy()` -> `LEGACY_PROJECT` xatosi.
- **localmodels.rs** — "Sozlamalar -> Modellar": `whisper` (1.08 GB), `diarization` (sherpa-onnx v1.13.6 dasturi + pyannote seg 3.0 +
  3D-Speaker ERes2Net, GitHub relizlaridan, ~90 MB), `edge` (yuklash yo'q), `engine` (uv 0.11.32 -> Python 3.11 + torch 2.6.0 +
  chatterbox-tts 0.1.7, NVIDIA bo'lsa cu124, Mac'da MPS, qolganida CPU), `chatterbox-multi` (~3.2 GB), `chatterbox-vc` (~1.1 GB).
  O'rnatilgani: `models_dir/engine/ok/<id>` belgilari. Yuklanmagan model -> `MODEL_MISSING:<id>` (UI modal: "Modellarga o'tish").
  "Tezlikni o'lchash": `worker/bench.wav` (6.5 s) ustida har bir model RTF -> `models_dir/benchmark.json`; UI 1 soatlik video vaqtini hisoblaydi.
- **diarize.rs** — sherpa-onnx `offline-speaker-diarization` (threshold 0.9 yoki `--clustering.num-clusters`), so'zlarga speaker qo'yiladi.
- **edge.rs** — Edge TTS Rust'da (WebSocket, Sec-MS-GEC **v2** tokeni `edge-tts` 7.4.2 dan aynan ko'chirilgan, test Python natijalari bilan solishtiradi).
  Microsoft o'zgartirsa: Dvigatel o'rnatilgan bo'lsa Python `edge-tts` ga avtomatik o'tadi. Ovozlar ro'yxati `models_dir/edge_voices.json` da keshlanadi.
- **worker.rs + worker/dublix_worker.py** — Dvigatel: bitta Python jarayon, stdin/stdout JSON qatorlar (`tts`, `vc`, `edge`, `fetch`, `bench`).
  Paketda `resources/worker/` ga tushadi. Chatterbox Multilingual 23 til (o'zbekcha YO'Q). Seed-VC qo'shilmadi: transformers versiyasi
  Chatterbox bilan to'qnashadi (4.46 vs 5.2), Chatterbox VC esa uzunlikni aniq saqlaydi.
- **Klon / STS sxemasi (foydalanuvchi aytgan, B varianti):** har bir gapiruvchi uchun toza namuna (`build_references`: eng uzun 1.5–12 s
  gaplaridan ~12 s, MDX bilan vokal ajratilgan) -> o'sha speakerning gaplari bitta trek -> Chatterbox klon TTS **yoki** TTS + Chatterbox VC
  -> **natijaviy trek qayta SRT** -> `align.rs` bilan kesish -> o'sha 50/50 va joyiga qo'yish. `upload` + VC: avval kesiladi, keyin speaker
  bo'yicha yig'ilib VC, qayta SRT va kesish.
- **"SRT olish"** (`pipeline::final_srt`): tayyor video qayta Whisper, matn — tarjimadan, `align::cut_points` + `place_subtitles`.
- **Server:** `/api/plans` (narxlar botdagi admin paneldan), `/api/news` (botda "📰 Ilovaga yangilik qo'shish"), `/api/support`
  (ilova xabari -> adminlarga "✍️ Javob berish" tugmasi -> javob ilovada va botda). `db.daily_cleanup()` kuniga 1 marta (eski sessiyalar,
  1 yildan eski support xabarlari, oyiga VACUUM). Chek rasmlari serverda saqlanmaydi — faqat Telegram `file_id`.
- **Sinov:** `cargo test --lib` (60+ test). Haqiqiy modellar bilan: `examples/models.rs` (ilovaning o'z o'rnatuvchisi),
  `examples/e2e.rs` (TTS/VC/DIARIZE/VOICE/LANG env). Server: `python -m pytest -q tests` (20 test).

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

## Dublyaj usuli (foydalanuvchiniki — o'zgartirilmaydi, "sintaksis" juda nozik!)
1. To'liq SRT: Whisper large-v3 (+ diarizatsiya). 2. Video >6 daq bo'lsa ~5 daqiqalik partlar, kesish SRT segmenti oxirida.
3. Har part navbat bilan: tarjima (foydalanuvchi, vaqtga mos) → TTS (to'liq matn) → [klon/VC] → TTS'ni qayta SRT (so'z vaqtlari) →
   segmentlarga kesish → `f = TTS/slot`: 0.5<f≤1.5 faqat audio; aks holda maqsad=(slot+TTS)/2, audio ham video ham shunga (50/50) →
   fon (MDX-Net) + ovoz + video yig'ish (FFmpeg). 4. Partlar ulanadi. `align.rs`, `timing.rs`, `timeline.rs`, `split.rs` ga tegmang.

## Rejimlar
- Faqat **Oddiy dublyaj** (v0.3.0). Tariflar botda o'zgartiriladi va ilovada `/api/plans` orqali ko'rinadi. Hamkorlik (reklama) dasturi — kerak emas (foydalanuvchi qarori).
- Silero'ning notijorat (CC-NC) ovozlari (v4_uz dilnavoz, v5_cis_ext, v5_turkic) pullik ilovaga QO'YILMAYDI (Claude rad etgan). Faqat MIT/Apache modellar.

## Muhim qarorlar
- Akkaunt birinchi kirgan kompyuterga bog'lanadi (apparat ID); admin botda `/reset_device username`.
- Har akkauntning loyihalari va Replicate kaliti alohida (`users/<username>/`).
- Web/telefon versiya: 2026-12-18 dan REJADA (yuqoridagi «Web versiya» bo'limi). Mahalliy telefon ilovasi qilinmaydi.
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

## Keyingi ish: taqdimot / reklama videolari (yangi chatda)
Holat: eng so'nggi reliz **v0.4.2** (2026-12-17). Eski video (2026-12-04, v0.2.5) eskirgan: unda Avtomatik/Qo'lda/PRO
rejimlari va bulut (Replicate) bor edi — endi yo'q.

Hozirgi ilovada videoda ko'rsatiladiganlar:
- Bitta rejim «Oddiy dublyaj»: fayl yoki link → til → gapiruvchilarni ajratish → ovoz modeli → tarjimani o'zi
  (prompt → ChatGPT / Gemini / DeepSeek / Claude) → qolgani avtomatik (SRT, vokal/fon, TTS, vaqtga moslash, yig'ish).
- Hammasi foydalanuvchi kompyuterida, API kalit kerak emas. Shovqinli videoda ham aniq SRT (avval vokal ajratiladi).
- Ovozlar: Onlayn ovozlar (70+ til), Klonlovchi ovoz (asl ovozni klonlaydi, 23 til), Tez ovozlar
  (Markaziy Osiyo / Yevropa, internetsiz), Ovozni o'tkazish (STS). Har bir ovozni ▶ eshitib ko'rish.
- Sozlamalar → Modellar: yuklab olish, RAM, CPU/GPU tezligi, «Tezlikni o'lchash». UI'da model NOMLARI yo'q (ataylab).
- «SRT olish», Yangiliklar, Tariflar (botdan), Yordam (javob ilovada).
- Tillar: o'zbek, qozoq, qirg'iz, tojik, rus, ingliz va b.

Qanday yasaladi (oldingi safar shunday qilingan):
- Ilova UI'si (`app/ui`) brauzerda soxta `window.__TAURI__` (mock.js) bilan ochiladi va Playwright bilan suratga/videoga
  olinadi; demo akkaunt, shaxsiy ma'lumot ko'rinmaydi. UI bundle: `node -e 'require("esbuild").build({entryPoints:["ui/app.js"],
  outfile:"dist/app.js",bundle:true,format:"iife"})'` (app papkasida), keyin dist/index_test.html ga mock.js qo'shiladi.
  Mock buyruqlari: app_info, list_langs (chatterbox/silero/kokoro bayroqlari), models_status, list_projects, get_project,
  list_voices, preview_voice, read_log, list_news, list_plans, support_thread, auth_status, running_project.
- Diktor: ElevenLabs MCP, ovoz «Akmal» voice_id xYNr7ASOv9x4zO9QtMy8, model eleven_v4; musiqa eleven_music_v2_5,
  SFX eleven_text_to_sound_v2, rasm gpt-image-2.5-sunburst. Oldingi flow: yd0CPxKaaH6CUJqQehnS. Rasmdagi o'zbekcha
  matn PIL bilan ustidan chiziladi (generatsiya emas).
- Ammor'ning Mac'i remote-devices orqali (ulangan papkalar: ~/DubCatStudio, ~/Projects/dublix; Documents ruxsat bilan).
  Oldingi natijalar Documents'da: Dublix_shorts.mp4 (9:16), Dublix_long.mp4 (16:9), Dublix_subtitr.srt, muqovalar.
- Uslub: oq-qora, toza, zamonaviy (sayt kabi), o'zbekcha subtitr, Reels/Shorts uchun ≤3 daqiqa.
  Oxirida: kompyuteri yo'qlarga «o'zimiz dublyaj qilib beramiz», bot @dublix_uz_bot, sayt dublix.vercel.app.
  Narx: ilovaga obuna kuniga 10 000 so'm (24 soat cheksiz) — videoda aytish/aytmasligini Ammor'dan so'rang.
- Saytga: website/index.html dagi `const YOUTUBE = ""` ga YouTube ID qo'yiladi.
