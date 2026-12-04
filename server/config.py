"""Sozlamalar. Qiymatlar muhit o'zgaruvchilaridan yoki server/.env faylidan o'qiladi."""
import os
from pathlib import Path


def _load_env_file():
    p = Path(__file__).with_name(".env")
    if not p.exists():
        return
    for line in p.read_text(encoding="utf-8").splitlines():
        line = line.strip()
        if not line or line.startswith("#") or "=" not in line:
            continue
        k, v = line.split("=", 1)
        os.environ.setdefault(k.strip(), v.strip().strip('"').strip("'"))


_load_env_file()


def _ids(s):
    return {int(x) for x in s.replace(" ", "").split(",") if x.strip().lstrip("-").isdigit()}


BOT_TOKEN = os.environ.get("BOT_TOKEN", "")
ADMIN_IDS = _ids(os.environ.get("ADMIN_IDS", ""))          # Telegram ID'laringiz, vergul bilan
WEBHOOK_SECRET = os.environ.get("WEBHOOK_SECRET", "change-me-long-random")
DB_PATH = os.environ.get("DB_PATH", str(Path(__file__).with_name("dublix.db")))
CARD_NUMBER = os.environ.get("CARD_NUMBER", "0000 0000 0000 0000")
CARD_OWNER = os.environ.get("CARD_OWNER", "ISM FAMILIYA")
SUPPORT_CONTACT = os.environ.get("SUPPORT_CONTACT", "@admin")
RELAY_KEY = os.environ.get("RELAY_KEY", "")                # zaxira manzil (Cloudflare) kaliti
MAX_DEVICES = int(os.environ.get("MAX_DEVICES", "1"))      # bitta akkaunt nechta kompyuterga bog'lanadi
TZ_OFFSET_HOURS = 5                                         # Toshkent

SITE_URL = os.environ.get("SITE_URL", "https://ammorby.pythonanywhere.com")
BOT_URL = os.environ.get("BOT_URL", "https://t.me/dublix_uz_bot")
GOOGLE_VERIFY = os.environ.get("GOOGLE_VERIFY", "")       # Search Console "HTML tag" kodi (ixtiyoriy)
CHANNEL_URL = os.environ.get("CHANNEL_URL", "https://t.me/+ZQJXvVtell8xNTQ6")

# Bitta turdagi obuna: hamma tariflar barcha rejimlarni ochadi (tier "pro")
PLANS = {
    "day":     {"days": 1,  "price": 10_000,  "tier": "pro", "title": {"uz": "1 kunlik", "ru": "1 день"}},
    "week":    {"days": 7,  "price": 20_000,  "tier": "pro", "title": {"uz": "1 haftalik", "ru": "1 неделя"}},
    "month":   {"days": 30, "price": 50_000,  "tier": "pro", "title": {"uz": "1 oylik", "ru": "1 месяц"}},
    "quarter": {"days": 90, "price": 100_000, "tier": "pro", "title": {"uz": "3 oylik", "ru": "3 месяца"}},
}
# Bepul sinov: admin tasdiqlaydi, har akkauntga 1 marta
TRIAL = {"days": 1, "price": 0, "tier": "pro", "title": {"uz": "🎁 Bepul sinov (1 kun)", "ru": "🎁 Бесплатный тест (1 день)"}}


def plan(key):
    return TRIAL if key == "trial" else PLANS[key]


def plan_title(key, lang="uz"):
    return plan(key)["title"].get(lang) or plan(key)["title"]["uz"]
