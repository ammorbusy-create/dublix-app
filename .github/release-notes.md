## 🆕 Yangi (v0.2.5)
- Server bilan aloqa uzilib-uzilib ishlaganda ilova qayta urinadi; dublyaj "Serverga ulanib bo‘lmadi" deb to‘xtamaydi.
- VPN yoki tizim proksi ishlatilgan kompyuterlarda "Internet yo‘q" xatosi tuzatildi.
- **Har bir bosqich uchun xizmat tanlash:** SRT, tarjima va ovoz — Google AI Studio, ElevenLabs, fal.ai, DeepSeek yoki Replicate.
- **Bepul lokal SRT:** Whisper large-v3 kompyuterda ishlaydi (model ~1 GB, bir marta yuklanadi).
- **Tarjima modellari ro'yxati** — har birida *1 soat video ≈ $X* narxi. Yoki **qo'lda tarjima** (qisqa prompt, istalgan AI).
- **Ovoz tanlash** barcha rejimlarda: avval asl ovozni eshitasiz, keyin mos ovozni tanlab tinglaysiz.
- **Qo'lda rejim butunlay bepul** — hech qanday kalit kerak emas.
- **Subtitr:** tayyor videoning tarjima subtitri (SRT fayl) alohida yuklab olinadi.

---

## ⬇️ Qaysi faylni yuklab olaman? / Какой файл скачать? / Which file?

| Kompyuter / Компьютер / Computer | Fayl / Файл / File |
|---|---|
| **Windows 10 / 11** | `Dublix_..._x64-setup.exe` |
| **Mac — Apple M1 / M2 / M3 / M4** | `Dublix_..._aarch64.dmg` |
| **Mac — Intel** | `Dublix_..._x64.dmg` |

Mac'ingiz qaysi ekanini bilish: ** → About This Mac** → *Chip: Apple M…* bo'lsa `aarch64`, *Processor: Intel* bo'lsa `x64`.

---

## 🇺🇿 O'rnatish va xavfsizlik ogohlantirishlari

Dublix pullik "kod imzolash" sertifikati bilan imzolanmagan, shuning uchun Windows va Mac **birinchi marta** ogohlantirish ko'rsatadi. Bu odatiy holat — quyidagicha o'tasiz (faqat bir marta).

### Windows
1. **Brauzer ogohlantirishi** (Chrome/Edge: *"odatda yuklab olinmaydi"*): **⋯ → Saqlash (Keep) → Baribir saqlash (Keep anyway)**.
2. `Dublix_..._x64-setup.exe` ni oching. **"Windows protected your PC"** (Windows Defender SmartScreen) chiqsa: **More info (Подробнее)** → **Run anyway (Выполнить в любом случае)**.
3. O'rnatuvchi administrator parolini so'ramaydi, ilova `%LOCALAPPDATA%\Dublix` ga o'rnatiladi va Start menyusida paydo bo'ladi.
4. *Kamdan-kam:* antivirus `yt-dlp.exe` ni shubhali deb o'chirsa — **Windows Security → Virus & threat protection → Protection history** → shu yozuv → **Allow on device (Разрешить на устройстве)**.

### Mac
1. `.dmg` ni oching va **Dublix** ni **Applications** papkasiga torting.
2. Applications'da Dublix'ni oching. **"Apple could not verify…"** chiqsa → **Done (Готово)**.
3. ** → System Settings → Privacy & Security** → pastga tushing → *"Dublix was blocked…"* yonida **Open Anyway (Всё равно открыть)** → parol yoki Touch ID → **Open**.
   - macOS 13–14 da: Dublix ustida **o'ng tugma → Open → Open** ham yetadi.
4. **Tezroq yo'l (yoki "damaged / повреждено" deb chiqsa):** Terminal'ni oching va yozing:
   ```
   xattr -dr com.apple.quarantine /Applications/Dublix.app
   ```

### Boshlash
1. Telegram bot **@dublix_uz_bot** — akkaunt va obuna
2. Ilovaga username va parol bilan kiring (akkaunt shu kompyuterga bog'lanadi)
3. **Sozlamalar → Xizmatlar**: kerakli xizmat kalitini kiriting (masalan, [Google AI Studio](https://aistudio.google.com/apikey) — bepul). Qo'lda rejim uchun kalit shart emas.
4. **Yangi loyiha** → rejim → video → til → **Dublyajni boshlash**

📢 Yangiliklar: https://t.me/+ZQJXvVtell8xNTQ6

---

## 🇷🇺 Установка и предупреждения безопасности

Dublix не подписан платным сертификатом, поэтому Windows и Mac **при первом запуске** покажут предупреждение. Это нормально — пройти его нужно один раз.

**Windows:** браузер: **⋯ → Сохранить → Всё равно сохранить**. Запустите `x64-setup.exe`; при **«Система Windows защитила ваш компьютер»** → **Подробнее** → **Выполнить в любом случае**. Права администратора не нужны. Если антивирус удалил `yt-dlp.exe`: **Безопасность Windows → Защита от вирусов и угроз → Журнал защиты** → **Разрешить на устройстве**.

**Mac:** перетащите Dublix в **Программы** и откройте. При «Apple не удалось проверить…» → **Готово** → ** → Системные настройки → Конфиденциальность и безопасность** → **Всё равно открыть**. Либо в Терминале: `xattr -dr com.apple.quarantine /Applications/Dublix.app` (это же помогает при «повреждено»).

**Начало:** бот **@dublix_uz_bot** → вход в приложение → Настройки → Сервисы (ключ нужного сервиса, напр. Google AI Studio — бесплатно; для ручного режима не нужен) → Новый проект.

---

## 🇬🇧 Installation & security warnings

Dublix is not signed with a paid code-signing certificate, so Windows and macOS show a warning **the first time**. This is expected — you only do this once.

**Windows:** in the browser choose **⋯ → Keep → Keep anyway**. Run `x64-setup.exe`; on **"Windows protected your PC"** click **More info → Run anyway**. No admin rights needed. If an antivirus removes `yt-dlp.exe`: **Windows Security → Virus & threat protection → Protection history → Allow on device**.

**Mac:** drag Dublix to **Applications** and open it. On "Apple could not verify…" click **Done**, then ** → System Settings → Privacy & Security → Open Anyway**. Or in Terminal: `xattr -dr com.apple.quarantine /Applications/Dublix.app` (also fixes "is damaged").

**Get started:** **@dublix_uz_bot** → sign in → Settings → Services (key of the service you want, e.g. Google AI Studio — free; manual mode needs none) → New project.
