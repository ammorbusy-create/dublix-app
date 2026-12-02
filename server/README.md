# Dublix server (Telegram bot + API)

PythonAnywhere **bepul** tarifida ishlaydi. Bot webhook rejimida, shuning uchun doimiy ishlaydigan jarayon kerak emas.

## O'rnatish (PythonAnywhere)
1. **@BotFather** da bot yarating, tokenni oling. O'z Telegram ID'ingizni **@userinfobot** dan bilib oling.
2. PythonAnywhere'da **Bash console** oching:
   ```bash
   git clone https://github.com/SIZNING_NOM/dublix.git   # private repo bo'lsa, token bilan
   cd dublix/server
   python3 -m venv ~/venv && source ~/venv/bin/activate
   pip install -r requirements.txt
   cp .env.example .env && nano .env      # qiymatlarni to'ldiring
   ```
3. **Web** bo'limi → *Add a new web app* → **Manual configuration** → Python 3.x.
   - *Source code*: `/home/USERNAME/dublix/server`
   - *Virtualenv*: `/home/USERNAME/venv`
   - *WSGI configuration file* ichini shunday qiling:
     ```python
     import sys
     sys.path.insert(0, '/home/USERNAME/dublix/server')
     from app import application
     ```
   - **Reload** tugmasini bosing. `https://USERNAME.pythonanywhere.com/api/ping` → `{"ok":true}` chiqishi kerak.
4. Webhook'ni ulang (bir marta):
   ```bash
   cd ~/dublix/server && source ~/venv/bin/activate
   python set_webhook.py https://USERNAME.pythonanywhere.com
   ```
   `{"ok": true ...}` chiqsa tayyor. Botga `/start` yozib ko'ring.

## Admin buyruqlari (faqat ADMIN_IDS)
`/pending` kutilayotgan cheklar · `/stats` statistika · `/user <username>` · `/grant <username> <kun>` qo'lda obuna · `/ban <username>` · `/unban <username>`

Chek kelganda sizga rasm va ✅/❌ tugmalari keladi.

## Eslatmalar
- Bepul PythonAnywhere ilovasi har 3 oyda bir marta **Web** sahifasida "Run until 3 months from today" tugmasi bilan uzaytirilishi kerak.
- Baza `dublix.db` faylida. Vaqti-vaqti bilan nusxa oling (`cp dublix.db ~/backup-$(date +%F).db`).
- Parollar hash (PBKDF2) qilib saqlanadi, tokenlar ham hash bilan.

## Sinash
```bash
pip install pytest && python -m pytest -q tests
```
