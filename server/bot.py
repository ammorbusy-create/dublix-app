"""Telegram bot (webhook rejimi). Barcha matnlar o'zbekcha (lotin)."""
import json
import re
from datetime import datetime, timedelta, timezone

import requests

import config
import db

USERNAME_RE = re.compile(r"^[A-Za-z0-9_]{3,20}$")

BTN_REG = "🆕 Akkaunt ochish"
BTN_BUY = "💎 Obuna sotib olish"
BTN_ME = "👤 Mening akkauntim"
BTN_HELP = "❓ Yordam"
BTN_ADMIN = "⚙️ Admin panel"

# admin panelida o'zgartiriladigan sozlamalar: kalit -> (nomi, so'rov matni)
ADMIN_FIELDS = {
    "card_number": ("💳 Karta raqami", "Yangi karta raqamini yozing (masalan 8600 1234 5678 9012):"),
    "card_owner": ("👤 Karta egasi", "Karta egasining ism-familiyasini yozing:"),
    "support": ("📞 Aloqa (telefon yoki @username)", "Foydalanuvchilar bog'lanadigan telefon raqam yoki @username yozing:"),
    "price_week": ("💰 1 haftalik narx", "1 haftalik obuna narxini so'mda yozing (faqat raqam, masalan 20000):"),
    "price_month": ("💰 1 oylik narx", "1 oylik obuna narxini so'mda yozing (faqat raqam, masalan 50000):"),
    "price_quarter": ("💰 3 oylik narx", "3 oylik obuna narxini so'mda yozing (faqat raqam, masalan 100000):"),
    "max_devices": ("💻 Kompyuterlar soni (1 akkaunt)", "Bitta akkaunt nechta kompyuterda ishlay olsin? Raqam yozing (masalan 1):"),
}


class Telegram:
    def call(self, method, **params):
        try:
            r = requests.post(
                f"https://api.telegram.org/bot{config.BOT_TOKEN}/{method}", json=params, timeout=15
            )
            return r.json()
        except Exception as e:  # tarmoq xatosi botni yiqitmasin
            print("telegram xato:", method, e)
            return {"ok": False}


def fmt_dt(ts):
    tz = timezone(timedelta(hours=config.TZ_OFFSET_HOURS))
    return datetime.fromtimestamp(ts, tz).strftime("%d.%m.%Y %H:%M")


def money(n):
    return f"{n:,}".replace(",", " ") + " so'm"


def main_menu(admin=False):
    rows = [[{"text": BTN_REG}, {"text": BTN_BUY}], [{"text": BTN_ME}, {"text": BTN_HELP}]]
    if admin:
        rows.append([{"text": BTN_ADMIN}])
    return {"keyboard": rows, "resize_keyboard": True}


def plans_kb():
    rows = [
        [{"text": f"{p['title']} — {money(db.plan_price(k))}", "callback_data": f"plan:{k}"}]
        for k, p in config.PLANS.items()
    ]
    return {"inline_keyboard": rows}


def admin_text():
    lines = ["⚙️ <b>Admin panel</b>\n", "Hozirgi sozlamalar:"]
    lines.append(f"💳 Karta: <code>{db.card_number()}</code>")
    lines.append(f"👤 Egasi: {db.card_owner()}")
    lines.append(f"📞 Aloqa: {db.support_contact()}")
    lines.append(f"💻 1 akkaunt = {db.max_devices()} ta kompyuter")
    for k, p in config.PLANS.items():
        lines.append(f"💰 {p['title']}: {money(db.plan_price(k))}")
    u, a, inc, pend = db.stats()
    lines.append(f"\n📊 Foydalanuvchilar: {u} · Faol obuna: {a}\nKutilayotgan cheklar: {pend} · Tushum: {money(inc)}")
    lines.append("\nO'zgartirish uchun tugmani bosing 👇")
    return "\n".join(lines)


def admin_kb():
    rows = [[{"text": name, "callback_data": f"adm:{k}"}] for k, (name, _) in ADMIN_FIELDS.items()]
    rows.append([{"text": "🧾 Kutilayotgan cheklar", "callback_data": "adm_pending"}])
    return {"inline_keyboard": rows}


class Bot:
    def __init__(self, tg=None):
        self.tg = tg or Telegram()

    # ---------- yordamchi ----------
    def say(self, chat, text, kb=None):
        p = {"chat_id": chat, "text": text, "parse_mode": "HTML"}
        if kb == "menu":
            kb = main_menu(self.is_admin(chat))
        if kb:
            p["reply_markup"] = kb
        return self.tg.call("sendMessage", **p)

    def is_admin(self, tg_id):
        return tg_id in config.ADMIN_IDS

    # ---------- kirish nuqtasi ----------
    def handle(self, update):
        if "callback_query" in update:
            return self.on_callback(update["callback_query"])
        msg = update.get("message")
        if not msg or msg.get("chat", {}).get("type") != "private":
            return
        uid = msg["from"]["id"]
        chat = msg["chat"]["id"]
        text = (msg.get("text") or "").strip()

        if text.startswith("/"):
            return self.on_command(msg, uid, chat, text)
        if text == BTN_ADMIN and self.is_admin(uid):
            db.set_state(uid, None)
            return self.say(chat, admin_text(), admin_kb())
        if text in (BTN_REG, BTN_BUY, BTN_ME, BTN_HELP):
            db.set_state(uid, None)
            return {BTN_REG: self.start_register, BTN_BUY: self.start_buy, BTN_ME: self.show_me, BTN_HELP: self.show_help}[
                text
            ](msg, uid, chat)

        state, data = db.get_state(uid)
        if state == "reg_username":
            return self.reg_username(msg, uid, chat, text)
        if state == "reg_password":
            return self.reg_password(msg, uid, chat, text, data)
        if state == "pay_wait_photo":
            return self.pay_photo(msg, uid, chat, data)
        if state == "admin_set" and self.is_admin(uid):
            return self.admin_set(uid, chat, data, text)
        self.say(chat, "Menyudan kerakli bo'limni tanlang 👇", "menu")

    # ---------- buyruqlar ----------
    def on_command(self, msg, uid, chat, text):
        cmd, *args = text.split()
        cmd = cmd.split("@")[0].lower()
        if cmd == "/start":
            db.set_state(uid, None)
            return self.say(
                chat,
                "👋 <b>Dublix</b> botiga xush kelibsiz!\n\n"
                "Bu yerda akkaunt ochasiz, obuna sotib olasiz va ilovaga shu akkaunt bilan kirasiz.",
                "menu",
            )
        if cmd == "/cancel":
            db.set_state(uid, None)
            return self.say(chat, "Bekor qilindi.", "menu")
        if self.is_admin(uid):
            if cmd == "/admin":
                db.set_state(uid, None)
                return self.say(chat, admin_text(), admin_kb())
            if cmd == "/pending":
                return self.admin_pending(chat)
            if cmd == "/stats":
                u, a, inc, pend = db.stats()
                return self.say(
                    chat,
                    f"📊 Foydalanuvchilar: <b>{u}</b>\nFaol obunalar: <b>{a}</b>\n"
                    f"Kutilayotgan to'lovlar: <b>{pend}</b>\nTasdiqlangan tushum: <b>{money(inc)}</b>",
                )
            if cmd == "/grant" and len(args) == 2 and args[1].isdigit():
                u = db.get_user_by_name(args[0])
                if not u:
                    return self.say(chat, "Bunday username topilmadi.")
                until = db.extend_subscription(u["id"], None, int(args[1]))
                self.say(u["tg_id"], f"🎁 Hisobingizga {args[1]} kun obuna qo'shildi.\nAmal qilish: <b>{fmt_dt(until)}</b>")
                return self.say(chat, f"✅ {u['username']}: obuna {fmt_dt(until)} gacha.")
            if cmd == "/reset_device" and len(args) == 1:
                u = db.get_user_by_name(args[0])
                if not u:
                    return self.say(chat, "Bunday username topilmadi.")
                db.reset_devices(u["id"])
                self.say(u["tg_id"], "🔄 Akkauntingiz kompyuterdan uzildi. Endi yangi kompyuterda kirishingiz mumkin.")
                return self.say(chat, f"✅ {u['username']}: kompyuter bog'lanishi tozalandi. Keyingi kirgan kompyuterga bog'lanadi.")
            if cmd in ("/ban", "/unban") and len(args) == 1:
                n = db.set_banned(args[0], cmd == "/ban")
                return self.say(chat, "Bajarildi." if n else "Bunday username topilmadi.")
            if cmd == "/user" and len(args) == 1:
                u = db.get_user_by_name(args[0])
                if not u:
                    return self.say(chat, "Topilmadi.")
                return self.say(
                    chat,
                    f"<b>{u['username']}</b> (tg: {u['tg_id']})\nObuna: "
                    f"{fmt_dt(u['sub_until']) if u['sub_until'] > db.now() else 'yo‘q'}\nBlok: {'ha' if u['banned'] else 'yo‘q'}\n"
                    f"Kompyuter: {db.device_count(u['id'])}/{db.max_devices()}",
                )
        self.say(chat, "Menyudan tanlang 👇", "menu")

    # ---------- ro'yxatdan o'tish ----------
    def start_register(self, msg, uid, chat):
        u = db.get_user_by_tg(uid)
        if u:
            return self.say(chat, f"Sizda akkaunt bor: <b>{u['username']}</b>\nIlovaga shu bilan kiring.", "menu")
        db.set_state(uid, "reg_username")
        self.say(
            chat,
            "Username o'ylab toping.\n<i>3–20 belgi: lotin harflari, raqam va _ </i>\n\nBekor qilish: /cancel",
        )

    def reg_username(self, msg, uid, chat, text):
        if not USERNAME_RE.match(text):
            return self.say(chat, "❌ Noto'g'ri format. Faqat lotin harflari, raqam va _ (3–20 belgi). Qayta yozing:")
        if db.get_user_by_name(text):
            return self.say(chat, "❌ Bu username band. Boshqasini yozing:")
        db.set_state(uid, "reg_password", text)
        self.say(chat, f"Username: <b>{text}</b> ✅\n\nEndi parol o'ylab toping (kamida 6 belgi):")

    def reg_password(self, msg, uid, chat, text, username):
        self.tg.call("deleteMessage", chat_id=chat, message_id=msg["message_id"])  # parol chatda qolmasin
        if len(text) < 6 or len(text) > 64:
            return self.say(chat, "❌ Parol 6–64 belgi bo'lishi kerak. Qayta yozing:")
        try:
            db.create_user(uid, msg["from"].get("username"), username, text)
        except Exception:
            db.set_state(uid, None)
            return self.say(chat, "❌ Akkaunt ochib bo'lmadi (username band bo'lib qolgan bo'lishi mumkin). Qaytadan urinib ko'ring.", "menu")
        db.set_state(uid, None)
        self.say(
            chat,
            f"✅ Akkaunt ochildi!\n\nUsername: <b>{username}</b>\n"
            "Parol xavfsizlik uchun chatdan o'chirildi, uni eslab qoling.\n\n"
            "Endi <b>💎 Obuna sotib olish</b> bo'limiga o'ting.",
            "menu",
        )

    # ---------- obuna ----------
    def start_buy(self, msg, uid, chat):
        if not db.get_user_by_tg(uid):
            return self.say(chat, "Avval akkaunt oching: <b>🆕 Akkaunt ochish</b>", "menu")
        self.say(chat, "Tarifni tanlang (hammasida VIP dublyaj bor):", plans_kb())

    def on_callback(self, cb):
        uid = cb["from"]["id"]
        chat = cb["message"]["chat"]["id"]
        data = cb.get("data", "")
        self.tg.call("answerCallbackQuery", callback_query_id=cb["id"])

        if data.startswith("plan:"):
            key = data[5:]
            user = db.get_user_by_tg(uid)
            if key not in config.PLANS or not user:
                return
            plan = config.PLANS[key]
            db.set_state(uid, "pay_wait_photo", key)
            return self.say(
                chat,
                f"💎 <b>{plan['title']}</b> — <b>{money(db.plan_price(key))}</b>\n\n"
                f"Quyidagi kartaga pul o'tkazing:\n<code>{db.card_number()}</code>\n{db.card_owner()}\n\n"
                "To'lovdan keyin <b>chek skrinshotini shu yerga yuboring</b> 📸\n"
                "Hisobingiz 5 soat ichida faollashtiriladi.\n\nBekor qilish: /cancel",
            )

        if data.startswith("adm:") and self.is_admin(uid):
            key = data[4:]
            if key in ADMIN_FIELDS:
                db.set_state(uid, "admin_set", key)
                return self.say(chat, ADMIN_FIELDS[key][1] + "\n\nBekor qilish: /cancel")
            return
        if data == "adm_pending" and self.is_admin(uid):
            return self.admin_pending(chat)

        if data.startswith(("ok:", "no:")) and self.is_admin(uid):
            approve = data.startswith("ok:")
            res = db.decide_payment(int(data[3:]), approve, uid)
            if not res:
                return self.say(chat, "Bu to'lov allaqachon ko'rib chiqilgan.")
            p, until = res
            with db.conn() as c:
                u = c.execute("SELECT * FROM users WHERE id=?", (p["user_id"],)).fetchone()
            mark = "✅ TASDIQLANDI" if approve else "❌ RAD ETILDI"
            self.tg.call(
                "editMessageCaption",
                chat_id=chat,
                message_id=cb["message"]["message_id"],
                caption=f"{mark}\n#{p['id']} · {u['username']} · {config.PLANS[p['plan']]['title']} · {money(p['amount'])}",
            )
            if approve:
                self.say(
                    u["tg_id"],
                    f"✅ To'lov tasdiqlandi!\nObuna <b>{fmt_dt(until)}</b> gacha faol.\nIlovaga kirib, dublyajni boshlashingiz mumkin.",
                    "menu",
                )
            else:
                self.say(
                    u["tg_id"],
                    "❌ To'lovingiz tasdiqlanmadi (pul tushmagan).\n"
                    f"Qayta chek yuborish uchun «{BTN_BUY}» ni bosing yoki {db.support_contact()} ga yozing.",
                    "menu",
                )

    def pay_photo(self, msg, uid, chat, plan_key):
        file_id = None
        if msg.get("photo"):
            file_id = msg["photo"][-1]["file_id"]
        elif msg.get("document", {}).get("mime_type", "").startswith("image/"):
            file_id = msg["document"]["file_id"]
        if not file_id:
            return self.say(chat, "Iltimos, chek <b>skrinshotini (rasm)</b> yuboring yoki /cancel.")
        user = db.get_user_by_tg(uid)
        if not user or plan_key not in config.PLANS:
            db.set_state(uid, None)
            return self.say(chat, "Xatolik. Qaytadan boshlang.", "menu")
        pid = db.create_payment(user["id"], plan_key, file_id)
        db.set_state(uid, None)
        self.say(
            chat,
            "✅ Chek qabul qilindi.\nHisobingiz <b>5 soat ichida</b> faollashtiriladi. Natija haqida xabar beramiz.",
            "menu",
        )
        plan = config.PLANS[plan_key]
        for admin in config.ADMIN_IDS:
            self.tg.call(
                "sendPhoto",
                chat_id=admin,
                photo=file_id,
                caption=f"💳 To'lov #{pid}\nUser: {user['username']} (@{user['tg_username'] or '-'})\n"
                f"Tarif: {plan['title']} · {money(db.plan_price(plan_key))}",
                reply_markup={
                    "inline_keyboard": [
                        [{"text": "✅ Tasdiqlash", "callback_data": f"ok:{pid}"},
                         {"text": "❌ Rad etish", "callback_data": f"no:{pid}"}]
                    ]
                },
            )

    def admin_set(self, uid, chat, key, text):
        value = text.strip()
        if key == "max_devices":
            if not value.isdigit() or not (1 <= int(value) <= 10):
                return self.say(chat, "❌ 1 dan 10 gacha raqam yozing yoki /cancel:")
        elif key.startswith("price_"):
            digits = value.replace(" ", "").replace(",", "").replace(".", "")
            if not digits.isdigit() or not (1000 <= int(digits) <= 100_000_000):
                return self.say(chat, "❌ Faqat raqam yozing (masalan 50000). Qayta yozing yoki /cancel:")
            value = str(int(digits))
        elif key == "card_number":
            digits = value.replace(" ", "")
            if not digits.isdigit() or not (12 <= len(digits) <= 19):
                return self.say(chat, "❌ Karta raqami 12–19 ta raqamdan iborat bo'lishi kerak. Qayta yozing yoki /cancel:")
            value = " ".join(digits[i:i + 4] for i in range(0, len(digits), 4))
        elif not (1 <= len(value) <= 100):
            return self.say(chat, "❌ 1–100 belgi bo'lishi kerak. Qayta yozing yoki /cancel:")
        db.set_setting(key, value)
        db.set_state(uid, None)
        self.say(chat, f"✅ Saqlandi: {ADMIN_FIELDS[key][0]}", "menu")
        return self.say(chat, admin_text(), admin_kb())

    def admin_pending(self, chat):
        rows = db.pending_payments()
        if not rows:
            return self.say(chat, "Kutilayotgan to'lov yo'q ✅")
        for p in rows:
            self.tg.call(
                "sendPhoto",
                chat_id=chat,
                photo=p["photo_file_id"],
                caption=f"💳 #{p['id']} · {p['username']} · {config.PLANS[p['plan']]['title']} · {money(p['amount'])}",
                reply_markup={"inline_keyboard": [[
                    {"text": "✅ Tasdiqlash", "callback_data": f"ok:{p['id']}"},
                    {"text": "❌ Rad etish", "callback_data": f"no:{p['id']}"}]]},
            )

    # ---------- akkaunt / yordam ----------
    def show_me(self, msg, uid, chat):
        u = db.get_user_by_tg(uid)
        if not u:
            return self.say(chat, "Sizda akkaunt yo'q. <b>🆕 Akkaunt ochish</b> ni bosing.", "menu")
        if u["sub_until"] > db.now():
            sub = f"✅ faol, <b>{fmt_dt(u['sub_until'])}</b> gacha"
        else:
            sub = "❌ yo'q"
        pc = "✅ bog'langan" if db.device_count(u["id"]) else "hali bog'lanmagan (birinchi kirgan kompyuterga bog'lanadi)"
        self.say(chat, f"👤 Username: <b>{u['username']}</b>\nObuna: {sub}\n💻 Kompyuter: {pc}\n\n"
                       f"Kompyuterni almashtirsangiz, {db.support_contact()} ga yozing.", "menu")

    def show_help(self, msg, uid, chat):
        self.say(
            chat,
            "1️⃣ Akkaunt oching\n2️⃣ Obuna sotib oling va chek yuboring\n3️⃣ Ilovaga username va parol bilan kiring\n\n"
            f"Savol bo'lsa: {db.support_contact()}",
            "menu",
        )
