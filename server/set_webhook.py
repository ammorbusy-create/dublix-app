"""Bir marta ishga tushiring:  python3 set_webhook.py https://SIZNING_USERNAME.pythonanywhere.com"""
import sys
import time

import requests

import config
from bot import redact

if len(sys.argv) != 2:
    sys.exit("Foydalanish: python3 set_webhook.py https://username.pythonanywhere.com")
url = f"{sys.argv[1].rstrip('/')}/tg/{config.WEBHOOK_SECRET}"
for attempt in range(5):
    try:
        r = requests.post(
            f"https://api.telegram.org/bot{config.BOT_TOKEN}/setWebhook",
            json={"url": url, "secret_token": config.WEBHOOK_SECRET, "allowed_updates": ["message", "callback_query"],
                  "drop_pending_updates": False},
            timeout=(5, 15),
        )
        print(r.json())
        break
    except Exception as e:  # PythonAnywhere proksisi vaqtincha ishlamasa — qayta urinamiz (token ko'rsatilmaydi)
        print(f"urinish {attempt + 1}/5: {redact(e)}")
        time.sleep(3)
else:
    print("Telegram'ga ulanib bo'lmadi (PythonAnywhere proksisi). Bir necha daqiqadan keyin qayta urinib ko'ring.")
