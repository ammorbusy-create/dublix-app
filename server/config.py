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
MAX_DEVICES = int(os.environ.get("MAX_DEVICES", "1"))      # bitta akkaunt nechta kompyuterga bog'lanadi
TZ_OFFSET_HOURS = 5                                         # Toshkent

PLANS = {
    "week":    {"title": "1 haftalik", "days": 7,  "price": 20_000},
    "month":   {"title": "1 oylik",    "days": 30, "price": 50_000},
    "quarter": {"title": "3 oylik",    "days": 90, "price": 100_000},
}
