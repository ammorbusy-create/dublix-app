import base64
import hashlib
import hmac
import secrets
import sqlite3
import time
from contextlib import contextmanager

from werkzeug.security import check_password_hash, generate_password_hash

import config

SCHEMA = """
CREATE TABLE IF NOT EXISTS users(
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  tg_id INTEGER UNIQUE NOT NULL,
  tg_username TEXT,
  username TEXT UNIQUE COLLATE NOCASE NOT NULL,
  pw_hash TEXT NOT NULL,
  created_at INTEGER NOT NULL,
  sub_until INTEGER NOT NULL DEFAULT 0,
  plan TEXT,
  banned INTEGER NOT NULL DEFAULT 0
);
CREATE TABLE IF NOT EXISTS sessions(
  token_hash TEXT PRIMARY KEY,
  user_id INTEGER NOT NULL,
  device_id TEXT NOT NULL,
  created_at INTEGER NOT NULL,
  last_seen INTEGER NOT NULL
);
CREATE TABLE IF NOT EXISTS payments(
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  user_id INTEGER NOT NULL,
  plan TEXT NOT NULL,
  amount INTEGER NOT NULL,
  status TEXT NOT NULL DEFAULT 'pending',
  photo_file_id TEXT,
  created_at INTEGER NOT NULL,
  decided_at INTEGER,
  decided_by INTEGER
);
CREATE TABLE IF NOT EXISTS tg_state(
  tg_id INTEGER PRIMARY KEY,
  state TEXT,
  data TEXT
);
CREATE TABLE IF NOT EXISTS login_attempts(
  key TEXT NOT NULL,
  ts INTEGER NOT NULL
);
CREATE INDEX IF NOT EXISTS idx_attempts ON login_attempts(key, ts);
CREATE TABLE IF NOT EXISTS devices(
  user_id INTEGER NOT NULL,
  device_id TEXT NOT NULL,
  first_seen INTEGER NOT NULL,
  last_seen INTEGER NOT NULL,
  PRIMARY KEY(user_id, device_id)
);
CREATE TABLE IF NOT EXISTS bot_users(
  tg_id INTEGER PRIMARY KEY,
  lang TEXT,
  first_seen INTEGER NOT NULL,
  blocked INTEGER NOT NULL DEFAULT 0
);
CREATE TABLE IF NOT EXISTS admins(
  tg_id INTEGER PRIMARY KEY,
  added_by INTEGER,
  added_at INTEGER NOT NULL
);
CREATE TABLE IF NOT EXISTS broadcasts(
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  admin_id INTEGER NOT NULL,
  from_chat INTEGER NOT NULL,
  message_id INTEGER NOT NULL,
  created_at INTEGER NOT NULL,
  cursor INTEGER NOT NULL DEFAULT 0,
  sent INTEGER NOT NULL DEFAULT 0,
  failed INTEGER NOT NULL DEFAULT 0,
  status TEXT NOT NULL DEFAULT 'running'
);
CREATE TABLE IF NOT EXISTS settings(
  key TEXT PRIMARY KEY,
  value TEXT NOT NULL
);
CREATE TABLE IF NOT EXISTS news(
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  text TEXT NOT NULL,
  admin_id INTEGER,
  created_at INTEGER NOT NULL
);
CREATE TABLE IF NOT EXISTS support_msgs(
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  user_id INTEGER NOT NULL,
  sender TEXT NOT NULL,            -- 'user' | 'admin'
  text TEXT NOT NULL,
  admin_id INTEGER,
  created_at INTEGER NOT NULL
);
CREATE INDEX IF NOT EXISTS idx_support_user ON support_msgs(user_id, id);
"""


@contextmanager
def conn():
    c = sqlite3.connect(config.DB_PATH, timeout=15, isolation_level=None)
    c.execute("PRAGMA journal_mode=WAL")
    c.row_factory = sqlite3.Row
    try:
        yield c
        if c.in_transaction:
            c.commit()
    except Exception:
        if c.in_transaction:
            c.rollback()
        raise
    finally:
        c.close()


def init():
    with conn() as c:
        c.executescript(SCHEMA)
        cols = {r["name"] for r in c.execute("PRAGMA table_info(users)")}
        if "pro_until" not in cols:  # eski bazani yangilash
            c.execute("ALTER TABLE users ADD COLUMN pro_until INTEGER NOT NULL DEFAULT 0")


def now():
    return int(time.time())


# ---------- sozlamalar (Telegram admin panelidan o'zgartiriladi) ----------
def get_setting(key, default=None):
    with conn() as c:
        r = c.execute("SELECT value FROM settings WHERE key=?", (key,)).fetchone()
        return r["value"] if r else default


def set_setting(key, value):
    with conn() as c:
        c.execute("INSERT OR REPLACE INTO settings(key,value) VALUES(?,?)", (key, str(value)))


def card_number():
    return get_setting("card_number", config.CARD_NUMBER)


def card_owner():
    return get_setting("card_owner", config.CARD_OWNER)


def support_contact():
    return get_setting("support", config.SUPPORT_CONTACT)


def plan_price(plan_key):
    v = get_setting(f"price_{plan_key}")
    return int(v) if v and v.isdigit() else config.PLANS[plan_key]["price"]


# ---------- foydalanuvchilar ----------
def hash_pw(pw):
    return generate_password_hash(pw, method="pbkdf2:sha256:600000")


def get_user_by_tg(tg_id):
    with conn() as c:
        return c.execute("SELECT * FROM users WHERE tg_id=?", (tg_id,)).fetchone()


def get_user_by_name(username):
    with conn() as c:
        return c.execute("SELECT * FROM users WHERE username=?", (username,)).fetchone()


def create_user(tg_id, tg_username, username, password):
    with conn() as c:
        c.execute(
            "INSERT INTO users(tg_id,tg_username,username,pw_hash,created_at) VALUES(?,?,?,?,?)",
            (tg_id, tg_username, username, hash_pw(password), now()),
        )


def verify_password(user, password):
    stored = str(user["pw_hash"])
    if stored.startswith("pbkdf2_sha256$"):  # Cloudflare davrida o'rnatilgan parollar
        try:
            _, it, salt, h = stored.split("$")
            dk = hashlib.pbkdf2_hmac("sha256", password.encode(), base64.b64decode(salt), int(it))
            return hmac.compare_digest(base64.b64encode(dk).decode(), h)
        except Exception:
            return False
    return check_password_hash(stored, password)


def set_banned(username, banned):
    with conn() as c:
        return c.execute("UPDATE users SET banned=? WHERE username=?", (1 if banned else 0, username)).rowcount


def _extend(c, user_id, plan_key=None, days=None, tier=None):
    """Obunani uzaytiradi (tranzaksiya ichida). Pro — hamma rejimlar, shuning uchun oddiy muddat ham kamida shu qadar uzayadi."""
    days = days if days is not None else config.plan(plan_key)["days"]
    tier = tier or (config.plan(plan_key)["tier"] if plan_key else "basic")
    row = c.execute("SELECT sub_until, pro_until FROM users WHERE id=?", (user_id,)).fetchone()
    if tier == "pro":
        pro = max(row["pro_until"], now()) + days * 86400
        sub = max(row["sub_until"], pro)
    else:
        pro = row["pro_until"]
        sub = max(row["sub_until"], now()) + days * 86400
    c.execute("UPDATE users SET sub_until=?, pro_until=?, plan=? WHERE id=?", (sub, pro, plan_key or ("manual_pro" if tier == "pro" else "manual"), user_id))
    return pro if tier == "pro" else sub


def extend_subscription(user_id, plan_key=None, days=None, tier=None):
    with conn() as c:
        c.execute("BEGIN IMMEDIATE")
        return _extend(c, user_id, plan_key, days, tier)


def tier_of(user):
    t = now()
    if user["pro_until"] > t:
        return "pro"
    if user["sub_until"] > t:
        return "basic"
    return None


# ---------- sessiyalar ----------
def _h(token):
    return hashlib.sha256(token.encode()).hexdigest()


def bind_device(user_id, device_id):
    """Kompyuterni akkauntga bog'laydi. Limitdan oshsa — False (boshqa kompyuter)."""
    with conn() as c:
        c.execute("BEGIN IMMEDIATE")
        if c.execute("SELECT 1 FROM devices WHERE user_id=? AND device_id=?", (user_id, device_id)).fetchone():
            c.execute("UPDATE devices SET last_seen=? WHERE user_id=? AND device_id=?", (now(), user_id, device_id))
            return True
        n = c.execute("SELECT COUNT(*) n FROM devices WHERE user_id=?", (user_id,)).fetchone()["n"]
        if n >= max_devices():
            return False
        c.execute("INSERT INTO devices(user_id,device_id,first_seen,last_seen) VALUES(?,?,?,?)", (user_id, device_id, now(), now()))
        return True


def device_count(user_id):
    with conn() as c:
        return c.execute("SELECT COUNT(*) n FROM devices WHERE user_id=?", (user_id,)).fetchone()["n"]


def reset_devices(user_id):
    with conn() as c:
        c.execute("DELETE FROM devices WHERE user_id=?", (user_id,))
        c.execute("DELETE FROM sessions WHERE user_id=?", (user_id,))


def max_devices():
    v = get_setting("max_devices")
    return int(v) if v and v.isdigit() and int(v) > 0 else config.MAX_DEVICES


def create_session(user_id, device_id):
    token = secrets.token_urlsafe(32)
    with conn() as c:
        c.execute("DELETE FROM sessions WHERE user_id=? AND device_id=?", (user_id, device_id))
        c.execute(
            "INSERT INTO sessions(token_hash,user_id,device_id,created_at,last_seen) VALUES(?,?,?,?,?)",
            (_h(token), user_id, device_id, now(), now()),
        )
    return token


def user_by_token(token, device_id=None):
    """Token egasi. device_id berilsa, sessiya aynan shu kompyuterniki bo'lishi shart."""
    with conn() as c:
        row = c.execute(
            "SELECT u.*, s.device_id AS session_device FROM sessions s JOIN users u ON u.id=s.user_id WHERE s.token_hash=?",
            (_h(token),),
        ).fetchone()
        if row and device_id is not None and row["session_device"] != device_id:
            return None
        if row:
            c.execute("UPDATE sessions SET last_seen=? WHERE token_hash=?", (now(), _h(token)))
        return row


def delete_session(token):
    with conn() as c:
        c.execute("DELETE FROM sessions WHERE token_hash=?", (_h(token),))


# ---------- login urinishlari (brute-force himoyasi) ----------
def too_many_attempts(key, limit=8, window=900):
    with conn() as c:
        c.execute("DELETE FROM login_attempts WHERE ts<?", (now() - window,))
        n = c.execute("SELECT COUNT(*) n FROM login_attempts WHERE key=?", (key,)).fetchone()["n"]
        return n >= limit


def add_attempt(key):
    with conn() as c:
        c.execute("INSERT INTO login_attempts(key,ts) VALUES(?,?)", (key, now()))


def clear_attempts(key):
    with conn() as c:
        c.execute("DELETE FROM login_attempts WHERE key=?", (key,))


# ---------- to'lovlar ----------
def create_payment(user_id, plan_key, file_id):
    with conn() as c:
        cur = c.execute(
            "INSERT INTO payments(user_id,plan,amount,photo_file_id,created_at) VALUES(?,?,?,?,?)",
            (user_id, plan_key, plan_price(plan_key), file_id, now()),
        )
        return cur.lastrowid


def trial_used(user_id):
    with conn() as c:
        return c.execute("SELECT 1 FROM payments WHERE user_id=? AND plan='trial' AND status IN ('pending','approved')",
                         (user_id,)).fetchone() is not None


def create_trial(user_id):
    with conn() as c:
        return c.execute("INSERT INTO payments(user_id,plan,amount,photo_file_id,created_at) VALUES(?,?,?,?,?)",
                         (user_id, "trial", 0, None, now())).lastrowid


def users_count():
    with conn() as c:
        return c.execute("SELECT COUNT(*) n FROM users").fetchone()["n"]


def get_payment(pid):
    with conn() as c:
        return c.execute("SELECT * FROM payments WHERE id=?", (pid,)).fetchone()


def decide_payment(pid, approve, admin_id):
    """Faqat 'pending' holatdagi to'lovni hal qiladi (bir martadan ortiq emas). Qaytaradi: (payment, user_until) yoki None."""
    with conn() as c:
        c.execute("BEGIN IMMEDIATE")
        changed = c.execute(
            "UPDATE payments SET status=?, decided_at=?, decided_by=? WHERE id=? AND status='pending'",
            ("approved" if approve else "rejected", now(), admin_id, pid),
        ).rowcount
        if not changed:
            return None
        p = c.execute("SELECT * FROM payments WHERE id=?", (pid,)).fetchone()
        until = _extend(c, p["user_id"], p["plan"]) if approve else None
    return p, until


def pending_payments():
    with conn() as c:
        return c.execute(
            "SELECT p.*, u.username, u.tg_username FROM payments p JOIN users u ON u.id=p.user_id "
            "WHERE p.status='pending' ORDER BY p.id"
        ).fetchall()


def stats():
    with conn() as c:
        users = c.execute("SELECT COUNT(*) n FROM users").fetchone()["n"]
        active = c.execute("SELECT COUNT(*) n FROM users WHERE sub_until>?", (now(),)).fetchone()["n"]
        # (bot obunachilari: bot_users_count() alohida)
        income = c.execute("SELECT COALESCE(SUM(amount),0) s FROM payments WHERE status='approved'").fetchone()["s"]
        pend = c.execute("SELECT COUNT(*) n FROM payments WHERE status='pending'").fetchone()["n"]
    return users, active, income, pend


# ---------- bot holati ----------
def get_state(tg_id):
    with conn() as c:
        r = c.execute("SELECT state,data FROM tg_state WHERE tg_id=?", (tg_id,)).fetchone()
        return (r["state"], r["data"]) if r else (None, None)


def set_state(tg_id, state, data=None):
    with conn() as c:
        if state is None:
            c.execute("DELETE FROM tg_state WHERE tg_id=?", (tg_id,))
        else:
            c.execute("INSERT OR REPLACE INTO tg_state(tg_id,state,data) VALUES(?,?,?)", (tg_id, state, data))


def pro_count():
    with conn() as c:
        return c.execute("SELECT COUNT(*) n FROM users WHERE pro_until>?", (now(),)).fetchone()["n"]


# ---------- bot foydalanuvchilari (til, reklama) ----------
def touch_bot_user(tg_id):
    with conn() as c:
        c.execute("INSERT OR IGNORE INTO bot_users(tg_id, first_seen) VALUES(?,?)", (tg_id, now()))
        c.execute("UPDATE bot_users SET blocked=0 WHERE tg_id=?", (tg_id,))


def get_lang(tg_id):
    with conn() as c:
        r = c.execute("SELECT lang FROM bot_users WHERE tg_id=?", (tg_id,)).fetchone()
        return r["lang"] if r else None


def set_lang(tg_id, lang):
    touch_bot_user(tg_id)
    with conn() as c:
        c.execute("UPDATE bot_users SET lang=? WHERE tg_id=?", (lang, tg_id))


def bot_users_count():
    with conn() as c:
        return c.execute("SELECT COUNT(*) n FROM bot_users WHERE blocked=0").fetchone()["n"]


def mark_blocked(tg_id):
    with conn() as c:
        c.execute("UPDATE bot_users SET blocked=1 WHERE tg_id=?", (tg_id,))


# ---------- adminlar ----------
def db_admins():
    with conn() as c:
        return [r["tg_id"] for r in c.execute("SELECT tg_id FROM admins ORDER BY added_at")]


def add_admin(tg_id, by):
    with conn() as c:
        c.execute("INSERT OR IGNORE INTO admins(tg_id, added_by, added_at) VALUES(?,?,?)", (tg_id, by, now()))


def remove_admin(tg_id):
    with conn() as c:
        return c.execute("DELETE FROM admins WHERE tg_id=?", (tg_id,)).rowcount


# ---------- xabar tarqatish ----------
def create_broadcast(admin_id, from_chat, message_id):
    with conn() as c:
        return c.execute(
            "INSERT INTO broadcasts(admin_id, from_chat, message_id, created_at) VALUES(?,?,?,?)",
            (admin_id, from_chat, message_id, now()),
        ).lastrowid


def running_broadcast():
    with conn() as c:
        return c.execute("SELECT * FROM broadcasts WHERE status='running' ORDER BY id LIMIT 1").fetchone()


def broadcast_take(bid, limit):
    """Navbatdagi qabul qiluvchilar (tg_id bo'yicha kursor)."""
    with conn() as c:
        b = c.execute("SELECT cursor FROM broadcasts WHERE id=?", (bid,)).fetchone()
        return [r["tg_id"] for r in c.execute(
            "SELECT tg_id FROM bot_users WHERE blocked=0 AND tg_id>? ORDER BY tg_id LIMIT ?", (b["cursor"], limit))]


def broadcast_progress(bid, last_tg, sent, failed, done):
    with conn() as c:
        c.execute(
            "UPDATE broadcasts SET cursor=?, sent=sent+?, failed=failed+?, status=? WHERE id=?",
            (last_tg, sent, failed, "done" if done else "running", bid),
        )
        return c.execute("SELECT * FROM broadcasts WHERE id=?", (bid,)).fetchone()


# ---------- yangiliklar (admin botda yozadi, ilovada ko'rinadi) ----------
NEWS_MAX = 2000


def add_news(text, admin_id):
    with conn() as c:
        return c.execute("INSERT INTO news(text, admin_id, created_at) VALUES(?,?,?)",
                         (text[:NEWS_MAX], admin_id, now())).lastrowid


def list_news(limit=30):
    with conn() as c:
        return c.execute("SELECT id, text, created_at FROM news ORDER BY id DESC LIMIT ?", (limit,)).fetchall()


def delete_news(nid):
    with conn() as c:
        return c.execute("DELETE FROM news WHERE id=?", (nid,)).rowcount


# ---------- support (ilovadan xabar -> admin javobi -> ilovaga) ----------
SUPPORT_MAX = 2000


def add_support(user_id, sender, text, admin_id=None):
    with conn() as c:
        return c.execute("INSERT INTO support_msgs(user_id, sender, text, admin_id, created_at) VALUES(?,?,?,?,?)",
                         (user_id, sender, text[:SUPPORT_MAX], admin_id, now())).lastrowid


def support_thread(user_id, limit=100):
    with conn() as c:
        rows = c.execute("SELECT id, sender, text, created_at FROM support_msgs WHERE user_id=? ORDER BY id DESC LIMIT ?",
                         (user_id, limit)).fetchall()
    return list(reversed(rows))


def support_recent_count(user_id, window=3600):
    """Oxirgi soatda foydalanuvchi yuborgan xabarlar soni (spamdan himoya)."""
    with conn() as c:
        return c.execute("SELECT COUNT(*) n FROM support_msgs WHERE user_id=? AND sender='user' AND created_at>?",
                         (user_id, now() - window)).fetchone()["n"]


def get_user(user_id):
    with conn() as c:
        return c.execute("SELECT * FROM users WHERE id=?", (user_id,)).fetchone()


# ---------- kunlik tozalash (bepul tarifdagi joy uzoq yetsin) ----------
CLEAN_EVERY = 86400
SESSION_TTL = 90 * 86400
SUPPORT_TTL = 365 * 86400


def daily_cleanup(force=False):
    """Kuniga bir marta: eski sessiyalar, eskirgan login urinishlari, bir yildan eski support xabarlari.
    Oyiga bir marta baza ixchamlanadi (VACUUM). Chek rasmlari serverda saqlanmaydi (faqat Telegram file_id)."""
    last = get_setting("last_cleanup")
    if not force and last and last.isdigit() and now() - int(last) < CLEAN_EVERY:
        return False
    set_setting("last_cleanup", now())
    with conn() as c:
        c.execute("DELETE FROM sessions WHERE last_seen<?", (now() - SESSION_TTL,))
        c.execute("DELETE FROM login_attempts WHERE ts<?", (now() - 86400,))
        c.execute("DELETE FROM support_msgs WHERE created_at<?", (now() - SUPPORT_TTL,))
        c.execute("DELETE FROM broadcasts WHERE status='done' AND created_at<?", (now() - 30 * 86400,))
    vac = get_setting("last_vacuum")
    if force or not vac or not vac.isdigit() or now() - int(vac) > 30 * 86400:
        set_setting("last_vacuum", now())
        c2 = sqlite3.connect(config.DB_PATH, timeout=15, isolation_level=None)
        try:
            c2.execute("VACUUM")
        finally:
            c2.close()
    return True
