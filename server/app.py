"""Dublix server: ilova API'si + Telegram webhook. PythonAnywhere'da WSGI orqali ishlaydi."""
import hmac

from flask import Flask, jsonify, request

import config
import db
import bot as bot_module
from bot import Bot

app = Flask(__name__)
app.config["MAX_CONTENT_LENGTH"] = 64 * 1024
db.init()
bot = Bot()


def _client_key():
    # Zaxira manzil (Cloudflare) orqali kelgan so'rov: haqiqiy IP'ni X-Client-IP da beradi (kalit bilan tasdiqlanadi)
    key = config.RELAY_KEY
    if key and hmac.compare_digest(request.headers.get("X-Relay-Key", ""), key):
        return "r:" + request.headers.get("X-Client-IP", "?")
    # PythonAnywhere proksisi haqiqiy IP'ni X-Real-IP da beradi (X-Forwarded-For ni mijoz soxtalashtira oladi)
    return request.headers.get("X-Real-IP") or request.remote_addr or "?"


def _bearer():
    h = request.headers.get("Authorization", "")
    return h[7:] if h.startswith("Bearer ") else ""


@app.get("/api/ping")
def ping():
    return jsonify(ok=True)


@app.post("/api/login")
def login():
    j = request.get_json(silent=True) or {}
    username = str(j.get("username", "")).strip()
    password = str(j.get("password", ""))
    device = str(j.get("device_id", "")).strip()[:128]
    if len(device) < 16:
        return jsonify(ok=False, error="old_app"), 426
    keys = [f"ip:{_client_key()}", f"u:{username.lower()}"]
    if any(db.too_many_attempts(k) for k in keys):
        return jsonify(ok=False, error="too_many_attempts"), 429
    user = db.get_user_by_name(username) if username else None
    if not user or not db.verify_password(user, password):
        for k in keys:
            db.add_attempt(k)
        return jsonify(ok=False, error="bad_credentials"), 401
    if user["banned"]:
        return jsonify(ok=False, error="banned"), 403
    for k in keys:
        db.clear_attempts(k)
    if not db.bind_device(user["id"], device):
        notify_admins(f"⚠️ <b>{user['username']}</b> boshqa kompyuterdan kirishga urindi (rad etildi).\n"
                      f"Agar kompyuterini almashtirgan bo'lsa: <code>/reset_device {user['username']}</code>")
        return jsonify(ok=False, error="device_limit"), 403
    token = db.create_session(user["id"], device)
    return jsonify(ok=True, token=token, username=user["username"], **_sub(user))


def notify_admins(text):
    for a in config.ADMIN_IDS:
        try:
            bot.say(a, text)
        except Exception as e:
            print("admin xabari:", e)


def _sub(user):
    tier = db.tier_of(user)
    return {"active": tier is not None, "tier": tier, "expires_at": user["sub_until"],
            "pro_expires_at": user["pro_until"], "plan": user["plan"]}


def _pump():
    """Xabar tarqatish navbatidan bir qismini yuborish (bot faol bo'lmasa ham davom etsin) + kunlik tozalash."""
    try:
        bot.pump()
    except Exception as e:
        print("pump xatosi:", bot_module.redact(repr(e)))
    try:
        db.daily_cleanup()
    except Exception as e:
        print("tozalash xatosi:", repr(e))


def _auth_user():
    """Ilova so'rovining egasi (token + shu kompyuter). Bo'lmasa None."""
    user = db.user_by_token(_bearer(), request.headers.get("X-Device-Id", ""))
    if not user or user["banned"]:
        return None
    return user


@app.get("/api/plans")
def plans():
    """Ilovadagi tariflar: narxlar botdagi admin paneldan o'zgartiriladi, ilova shu yerdan o'qiydi."""
    out = []
    for k, p in config.PLANS.items():
        out.append({"id": k, "days": p["days"], "price": db.plan_price(k),
                    "title": {"uz": p["title"]["uz"], "ru": p["title"].get("ru", p["title"]["uz"])}})
    return jsonify(plans=out, currency="UZS", bot_url=config.BOT_URL, support=db.support_contact())


@app.get("/api/news")
def news():
    rows = db.list_news(30)
    return jsonify(news=[{"id": r["id"], "text": r["text"], "created_at": r["created_at"]} for r in rows])


@app.get("/api/support")
def support_get():
    user = _auth_user()
    if not user:
        return jsonify(ok=False, error="invalid_token"), 401
    rows = db.support_thread(user["id"])
    return jsonify(ok=True, messages=[dict(id=r["id"], sender=r["sender"], text=r["text"], created_at=r["created_at"]) for r in rows])


@app.post("/api/support")
def support_post():
    user = _auth_user()
    if not user:
        return jsonify(ok=False, error="invalid_token"), 401
    j = request.get_json(silent=True) or {}
    text = str(j.get("text", "")).strip()
    if not (1 <= len(text) <= db.SUPPORT_MAX):
        return jsonify(ok=False, error="bad_text"), 400
    if db.support_recent_count(user["id"]) >= 20:
        return jsonify(ok=False, error="too_many_messages"), 429
    mid = db.add_support(user["id"], "user", text)
    try:
        bot.support_to_admins(user, mid, text)
    except Exception as e:
        print("support xabari:", bot_module.redact(repr(e)))
    return jsonify(ok=True, id=mid)


@app.post("/api/check")
def check():
    """Ilova dublyajni boshlashdan oldin har safar shuni chaqiradi."""
    user = db.user_by_token(_bearer(), request.headers.get("X-Device-Id", ""))
    if not user:
        return jsonify(allowed=False, reason="invalid_token"), 401
    if user["banned"]:
        return jsonify(allowed=False, reason="banned"), 403
    sub = _sub(user)
    if not sub["active"]:
        return jsonify(allowed=False, reason="expired", username=user["username"], **sub)
    return jsonify(allowed=True, username=user["username"], **sub)


@app.post("/api/logout")
def logout():
    db.delete_session(_bearer())
    return jsonify(ok=True)


@app.post("/tg/<secret>")
def telegram_webhook(secret):
    if not hmac.compare_digest(secret, config.WEBHOOK_SECRET):
        return "", 404
    hdr = request.headers.get("X-Telegram-Bot-Api-Secret-Token", "")
    if not hmac.compare_digest(hdr, config.WEBHOOK_SECRET):
        return "", 403
    update = request.get_json(silent=True) or {}
    reply = None
    try:
        reply = bot.handle_webhook(update)
    except Exception as e:  # Telegram qayta-qayta yubormasligi uchun har doim 200
        print("bot xatosi:", bot_module.redact(repr(e)))
    _pump()
    return jsonify(reply) if reply else "ok"


import site_pages  # noqa: E402
app.register_blueprint(site_pages.bp)

application = app  # PythonAnywhere WSGI uchun
