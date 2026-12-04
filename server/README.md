# Dublix server (Telegram bot + API)

PythonAnywhere **bepul** tarifida ishlaydi. Bot webhook rejimida, shuning uchun doimiy ishlaydigan jarayon kerak emas.

## O'rnatish (PythonAnywhere)
1. **@BotFather** da bot yarating, tokenni oling. O'z Telegram ID'ingizni **@userinfobot** dan bilib oling.
2. PythonAnywhere'da **Bash console** oching:
   ```bash
   git clone https://github.com/ammorbusy-create/dublix.git   # private repo bo'lsa, token bilan
   cd dublix/server
   python3 -m venv ~/venv && source ~/venv/bin/activate
   pip install -r requirements.txt
   cp .env.example .env && nano .env      # qiymatlarni to'ldiring
   ```
3. **Web** bo'limi → *Add a new web app* → **Manual configuration** → Python 3.x.
   - *Source code*: `/home/ammorby/dublix/server`
   - *Virtualenv*: `/home/ammorby/venv`
   - *WSGI configuration file* ichini shunday qiling:
     ```python
     import sys
     sys.path.insert(0, '/home/ammorby/dublix/server')
     from app import application
     ```
   - **Reload** tugmasini bosing. `https://ammorby.pythonanywhere.com/api/ping` → `{"ok":true}` chiqishi kerak.
4. Webhook'ni ulang (bir marta):
   ```bash
   cd ~/dublix/server && source ~/venv/bin/activate
   python set_webhook.py https://ammorby.pythonanywhere.com
   ```
   `{"ok": true ...}` chiqsa tayyor. Botga `/start` yozib ko'ring.

## Admin panel (faqat ADMIN_IDS)
Botda **⚙️ Admin panel** tugmasi bor (yoki `/admin`). U yerdan quyidagilarni o'zgartirasiz:
- 💳 karta raqami, 👤 karta egasi, 📞 aloqa (telefon yoki @username)
- 💰 1 haftalik / 1 oylik / 3 oylik narx

O'zgarish darhol ishlaydi, serverga kirish shart emas. Panelda statistika va kutilayotgan cheklar ham ko'rinadi.

Qo'shimcha buyruqlar: `/pending` kutilayotgan cheklar · `/stats` · `/user <username>` · `/grant <username> <kun>` qo'lda obuna · `/ban <username>` · `/unban <username>`

Chek kelganda sizga rasm va ✅/❌ tugmalari keladi.

## Eslatmalar
- Bepul PythonAnywhere ilovasi har 3 oyda bir marta **Web** sahifasida "Run until 3 months from today" tugmasi bilan uzaytirilishi kerak.
- Baza `dublix.db` faylida. Vaqti-vaqti bilan nusxa oling (`cp dublix.db ~/backup-$(date +%F).db`).
- Parollar hash (PBKDF2) qilib saqlanadi, tokenlar ham hash bilan.

## Sinash
```bash
pip install pytest && python -m pytest -q tests
```
