"""Bir marta ishga tushiring:  python set_webhook.py https://SIZNING_USERNAME.pythonanywhere.com"""
import sys

import requests

import config

if len(sys.argv) != 2:
    sys.exit("Foydalanish: python set_webhook.py https://username.pythonanywhere.com")
url = f"{sys.argv[1].rstrip('/')}/tg/{config.WEBHOOK_SECRET}"
r = requests.post(
    f"https://api.telegram.org/bot{config.BOT_TOKEN}/setWebhook",
    json={"url": url, "secret_token": config.WEBHOOK_SECRET, "allowed_updates": ["message", "callback_query"]},
    timeout=20,
)
print(r.json())
