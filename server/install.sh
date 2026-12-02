#!/bin/bash
# Dublix server o'rnatuvchisi (PythonAnywhere Bash konsolida ishga tushiriladi)
set -e
DIR="$HOME/dublix_server"
cd "$DIR"
echo ""
echo "=== Dublix server sozlamalari ==="
read -rsp "1) BotFather bergan bot TOKEN (yozganingiz ko'rinmaydi, keyin Enter): " BOT_TOKEN; echo
read -rp  "2) Sizning Telegram ID raqamingiz (@userinfobot dan): " ADMIN_IDS
read -rp  "3) To'lov kartasi raqami (keyin botda o'zgartirsa bo'ladi): " CARD_NUMBER
read -rp  "4) Karta egasining ismi familiyasi (keyin botda o'zgartirsa bo'ladi): " CARD_OWNER
read -rp  "5) Aloqa: telefon yoki @username (keyin botda o'zgartirsa bo'ladi): " SUPPORT_CONTACT
SECRET=$(python3 -c "import secrets;print(secrets.token_urlsafe(32).replace('-','_'))")
cat > .env <<ENV
BOT_TOKEN=$BOT_TOKEN
ADMIN_IDS=$ADMIN_IDS
WEBHOOK_SECRET=$SECRET
CARD_NUMBER=$CARD_NUMBER
CARD_OWNER=$CARD_OWNER
SUPPORT_CONTACT=$SUPPORT_CONTACT
MAX_DEVICES=2
ENV
chmod 600 .env
WSGI="/var/www/${USER}_pythonanywhere_com_wsgi.py"
if [ -f "$WSGI" ]; then
  printf "import sys\nsys.path.insert(0, '%s')\nfrom app import application\n" "$DIR" > "$WSGI"
  echo "WSGI fayli sozlandi: $WSGI"
else
  echo "DIQQAT: Web ilova hali yaratilmagan. Web bo'limida yarating va bu buyruqni qayta ishga tushiring:  bash ~/dublix_server/install.sh"
fi
echo ""
echo "Tayyor. Endi Web bo'limida yashil 'Reload' tugmasini bosing, keyin shu buyruqni yozing:"
echo "   cd ~/dublix_server && python3 set_webhook.py https://${USER}.pythonanywhere.com"
