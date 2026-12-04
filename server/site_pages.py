"""Dublix veb-sayti (bosh sahifa, yuklab olish, Google uchun robots/sitemap). Server bilan bitta PythonAnywhere ilovasida."""
import html
import re
import threading
import time

import requests
from flask import Blueprint, Response, redirect, request

import config
import db

bp = Blueprint("site", __name__)

SITE = config.SITE_URL.rstrip("/")
RELEASES = "ammorbusy-create/dublix-releases"
# GitHub javob bermasa — oxirgi ma'lum versiya
FALLBACK = {
    "windows": f"https://github.com/{RELEASES}/releases/latest",
    "mac-arm": f"https://github.com/{RELEASES}/releases/latest",
    "mac-intel": f"https://github.com/{RELEASES}/releases/latest",
}
_cache = {"at": 0, "data": None}
_lock = threading.Lock()


def latest():
    """Oxirgi reliz: {version, windows:{url,size}, mac-arm:{...}, mac-intel:{...}} (10 daqiqa keshda)."""
    with _lock:
        if _cache["data"] and time.time() - _cache["at"] < 600:
            return _cache["data"]
    data = None
    try:
        r = requests.get(f"https://api.github.com/repos/{RELEASES}/releases/latest", timeout=(4, 8),
                         headers={"Accept": "application/vnd.github+json"})
        if r.ok:
            j = r.json()
            data = {"version": j.get("tag_name", "").lstrip("v")}
            for a in j.get("assets", []):
                n = a["name"]
                key = "windows" if n.endswith(".exe") else "mac-arm" if n.endswith("aarch64.dmg") else "mac-intel" if n.endswith("x64.dmg") else None
                if key:
                    data[key] = {"url": a["browser_download_url"], "size": a["size"]}
    except Exception:
        data = None
    with _lock:
        if data:
            _cache.update(at=time.time(), data=data)
        return _cache["data"] or {"version": ""}


T = {
    "uz": {
        "lang": "uz", "other": "ru", "other_name": "Русский", "path": "/",
        "title": "Dublix — videolarni o'zbek tiliga avtomatik dublyaj qilish dasturi",
        "desc": "Dublix: YouTube va kompyuterdagi videolarni o'zbek tiliga avtomatik tarjima qilib, tabiiy o'zbekcha ovoz bilan dublyaj qiladi. "
                "Fon musiqasi saqlanadi, ovoz vaqtga moslashadi. Windows va macOS uchun. Bepul sinov bor.",
        "nav": ["Imkoniyatlar", "Qanday ishlaydi", "Narxlar", "Savollar"],
        "download": "Yuklab olish",
        "badge": "Windows va macOS uchun",
        "h1": "Har qanday videoni <span>o'zbek tilida</span> gapirtiring",
        "lead": "Dublix videoni tinglaydi, o'zbekchaga tarjima qiladi va tabiiy ovoz bilan qayta ovozlantiradi. "
                "Fon musiqasi va shovqinlar saqlanadi, har bir gap o'z vaqtiga tushadi.",
        "cta2": "Telegram bot",
        "for": "uchun yuklab olish",
        "other_os": "Boshqa tizimlar",
        "feat_t": "Imkoniyatlar",
        "feats": [
            ("🎙️", "Tabiiy o'zbekcha ovoz", "Zamonaviy sun'iy intellekt ovozlari: robot emas, odamdek gapiradi. Ovozni oldindan eshitib tanlaysiz."),
            ("🌐", "Aqlli tarjima", "Ingliz, rus, turk, koreys va boshqa tillardan. Tarjima gap uzunligiga moslab qilinadi."),
            ("⏱️", "Vaqtga moslash", "Har bir gap original videodagi joyiga tushadi, lab harakati bilan uyg'un."),
            ("🎵", "Fon saqlanadi", "Musiqa va atrofdagi tovushlar ajratib olinadi va dublyajga qayta qo'shiladi."),
            ("👥", "Har kim o'z ovozida", "Videoda bir necha kishi gapirsa, har biriga alohida ovoz beriladi."),
            ("📝", "Subtitr fayli", "Tayyor o'zbekcha subtitr (SRT) alohida fayl qilib beriladi."),
        ],
        "how_t": "Qanday ishlaydi",
        "how": [
            ("Akkaunt oching", "Telegram botimizda bir daqiqada akkaunt oching."),
            ("Obuna yoki bepul sinov", "Tarifni tanlang yoki 1 kunlik bepul sinovni so'rang."),
            ("Video qo'shing", "Dasturga YouTube havolasi yoki fayl qo'shing, natijani oling."),
        ],
        "price_t": "Narxlar", "price_sub": "Hamma tariflarda barcha imkoniyatlar ochiq.",
        "trial": "Bepul sinov", "trial_d": "1 kun · admin tasdiqlaydi", "free": "Bepul", "buy": "Botda olish",
        "dl_t": "Yuklab olish", "dl_sub": "O'zingizning kompyuteringizga mos versiyani tanlang.",
        "os": {"windows": ("Windows", "Windows 10 va 11 · 64-bit"), "mac-arm": ("macOS · Apple Silicon", "M1, M2, M3, M4 protsessorli Mac"),
               "mac-intel": ("macOS · Intel", "Intel protsessorli Mac")},
        "ver": "Versiya",
        "faq_t": "Ko'p beriladigan savollar",
        "faq": [
            ("Dublix qaysi tillardan tarjima qiladi?", "Ingliz, rus, turk, koreys, xitoy, arab, nemis va boshqa ko'plab tillardan o'zbek tiliga."),
            ("Qanday videolar bilan ishlaydi?", "YouTube va boshqa saytlardagi havolalar hamda kompyuterdagi MP4, MOV, MKV fayllar bilan."),
            ("Bepul sinab ko'rsa bo'ladimi?", "Ha. Botda akkaunt ochib, 1 kunlik bepul sinovni so'rang. Qo'lda tarjima rejimi esa umuman bepul."),
            ("Kompyuter kuchli bo'lishi kerakmi?", "Yo'q. Asosiy ish bulutli xizmatlarda bajariladi. Oddiy noutbuk ham yetarli."),
            ("To'lov qanday qilinadi?", "Botda tarifni tanlab, kartaga o'tkazasiz va chek rasmini yuborasiz. Obuna tez orada faollashadi."),
        ],
        "foot": "Videolarni o'zbek tiliga dublyaj qilish dasturi",
        "mac_note": "Mac'da birinchi ochishda: faylni o'ng tugma bilan bosing → «Open».",
        "money": "so'm", "days": {1: "1 kunlik", 7: "1 haftalik", 30: "1 oylik", 90: "3 oylik"},
    },
    "ru": {
        "lang": "ru", "other": "uz", "other_name": "O'zbekcha", "path": "/ru",
        "title": "Dublix — программа для автоматического дубляжа видео на узбекский язык",
        "desc": "Dublix автоматически переводит видео с YouTube и компьютера на узбекский язык и озвучивает естественным голосом. "
                "Фоновая музыка сохраняется, речь подгоняется по времени. Для Windows и macOS. Есть бесплатный тест.",
        "nav": ["Возможности", "Как это работает", "Цены", "Вопросы"],
        "download": "Скачать",
        "badge": "Для Windows и macOS",
        "h1": "Любое видео — <span>на узбекском языке</span>",
        "lead": "Dublix слушает видео, переводит на узбекский и озвучивает естественным голосом. "
                "Музыка и фоновые звуки сохраняются, каждая фраза попадает в своё время.",
        "cta2": "Telegram-бот",
        "for": "— скачать",
        "other_os": "Другие системы",
        "feat_t": "Возможности",
        "feats": [
            ("🎙️", "Естественный голос", "Современные ИИ-голоса звучат как живой человек. Голос можно прослушать и выбрать."),
            ("🌐", "Умный перевод", "С английского, русского, турецкого, корейского и других языков, с учётом длины фраз."),
            ("⏱️", "Точно по времени", "Каждая фраза ложится на своё место в оригинальном видео."),
            ("🎵", "Фон сохраняется", "Музыка и окружающие звуки отделяются и возвращаются в дубляж."),
            ("👥", "Каждому свой голос", "Если в видео говорят несколько человек, у каждого будет свой голос."),
            ("📝", "Файл субтитров", "Готовые узбекские субтитры (SRT) отдельным файлом."),
        ],
        "how_t": "Как это работает",
        "how": [
            ("Создайте аккаунт", "В нашем Telegram-боте за минуту."),
            ("Подписка или тест", "Выберите тариф или запросите бесплатный тест на 1 день."),
            ("Добавьте видео", "Ссылку YouTube или файл — и получите результат."),
        ],
        "price_t": "Цены", "price_sub": "Во всех тарифах доступны все возможности.",
        "trial": "Бесплатный тест", "trial_d": "1 день · подтверждает админ", "free": "Бесплатно", "buy": "Купить в боте",
        "dl_t": "Скачать", "dl_sub": "Выберите версию для своего компьютера.",
        "os": {"windows": ("Windows", "Windows 10 и 11 · 64-bit"), "mac-arm": ("macOS · Apple Silicon", "Mac на M1, M2, M3, M4"),
               "mac-intel": ("macOS · Intel", "Mac на процессоре Intel")},
        "ver": "Версия",
        "faq_t": "Частые вопросы",
        "faq": [
            ("С каких языков переводит Dublix?", "С английского, русского, турецкого, корейского, китайского, арабского, немецкого и многих других — на узбекский."),
            ("С какими видео работает?", "Со ссылками YouTube и других сайтов, а также с файлами MP4, MOV, MKV на компьютере."),
            ("Можно попробовать бесплатно?", "Да. Создайте аккаунт в боте и запросите тест на 1 день. Ручной режим перевода полностью бесплатный."),
            ("Нужен мощный компьютер?", "Нет. Основная работа выполняется в облачных сервисах, подойдёт обычный ноутбук."),
            ("Как оплатить?", "В боте выберите тариф, переведите на карту и отправьте фото чека. Подписка активируется в ближайшее время."),
        ],
        "foot": "Программа для дубляжа видео на узбекский язык",
        "mac_note": "При первом запуске на Mac: нажмите на файл правой кнопкой → «Open».",
        "money": "сум", "days": {1: "1 день", 7: "1 неделя", 30: "1 месяц", 90: "3 месяца"},
    },
}

CSS = """
*{box-sizing:border-box;margin:0;padding:0}
:root{--bg:#fff;--bg2:#fafafa;--line:#e7e7e9;--fg:#0a0a0a;--fg2:#52525b;--fg3:#8e8e96;--acc:#000;--accfg:#fff;--r:16px}
@media(prefers-color-scheme:dark){:root{--bg:#0b0b0c;--bg2:#121214;--line:#232327;--fg:#fafafa;--fg2:#b4b4bb;--fg3:#7b7b84;--acc:#fff;--accfg:#000}}
html{scroll-behavior:smooth}
body{font-family:-apple-system,BlinkMacSystemFont,"Segoe UI",Inter,Roboto,Helvetica,Arial,sans-serif;background:var(--bg);color:var(--fg);line-height:1.55;-webkit-font-smoothing:antialiased}
a{color:inherit;text-decoration:none}
.wrap{max-width:1120px;margin:0 auto;padding:0 24px}
header{position:sticky;top:0;z-index:10;background:color-mix(in srgb,var(--bg) 82%,transparent);backdrop-filter:blur(14px);border-bottom:1px solid var(--line)}
.bar{display:flex;align-items:center;gap:28px;height:64px}
.logo{display:flex;align-items:center;gap:10px;font-weight:700;font-size:19px;letter-spacing:-.02em}
.logo svg{width:30px;height:30px}
nav{display:flex;gap:22px;margin-left:auto;font-size:15px;color:var(--fg2)}
nav a:hover{color:var(--fg)}
.lang{font-size:14px;color:var(--fg3);border:1px solid var(--line);padding:6px 12px;border-radius:999px}
.btn{display:inline-flex;align-items:center;gap:10px;justify-content:center;padding:14px 22px;border-radius:12px;font-weight:600;font-size:16px;border:1px solid var(--line);transition:transform .15s,opacity .15s}
.btn:hover{transform:translateY(-1px)}
.btn.main{background:var(--acc);color:var(--accfg);border-color:var(--acc)}
.btn.sm{padding:9px 16px;font-size:14px;border-radius:10px}
.hero{padding:96px 0 72px;text-align:center;position:relative;overflow:hidden}
.hero:before{content:"";position:absolute;inset:-40% -10% auto;height:620px;background:radial-gradient(closest-side,color-mix(in srgb,var(--fg) 9%,transparent),transparent);z-index:-1}
.badge{display:inline-block;font-size:13px;color:var(--fg2);border:1px solid var(--line);border-radius:999px;padding:6px 14px;margin-bottom:26px}
h1{font-size:clamp(38px,6.4vw,72px);line-height:1.04;letter-spacing:-.035em;font-weight:800;max-width:900px;margin:0 auto}
h1 span{background:linear-gradient(90deg,var(--fg),var(--fg3));-webkit-background-clip:text;background-clip:text;color:transparent}
.lead{font-size:clamp(17px,2vw,20px);color:var(--fg2);max-width:680px;margin:24px auto 36px}
.ctas{display:flex;gap:12px;justify-content:center;flex-wrap:wrap}
.small{font-size:13px;color:var(--fg3);margin-top:16px}
.small a{text-decoration:underline}
.demo{margin:64px auto 0;max-width:880px;border:1px solid var(--line);border-radius:22px;background:var(--bg2);padding:26px;text-align:left;box-shadow:0 30px 80px -30px rgba(0,0,0,.25)}
.track{display:grid;grid-template-columns:110px 1fr;gap:14px;align-items:center;margin:12px 0;font-size:14px;color:var(--fg2)}
.wave{height:38px;border-radius:10px;background:repeating-linear-gradient(90deg,var(--fg) 0 3px,transparent 3px 7px);mask:linear-gradient(90deg,#000 0 18%,transparent 18% 22%,#000 22% 47%,transparent 47% 53%,#000 53% 80%,transparent 80% 84%,#000 84%);opacity:.75}
.wave.b{opacity:.3;mask:none;background:repeating-linear-gradient(90deg,var(--fg) 0 2px,transparent 2px 9px)}
.sub{border:1px dashed var(--line);border-radius:10px;padding:9px 12px;color:var(--fg)}
section{padding:88px 0;border-top:1px solid var(--line)}
h2{font-size:clamp(30px,4vw,44px);letter-spacing:-.03em;line-height:1.1;text-align:center}
.sec-sub{text-align:center;color:var(--fg2);margin:12px auto 44px;max-width:560px}
.grid{display:grid;grid-template-columns:repeat(3,1fr);gap:18px;margin-top:44px}
.card{border:1px solid var(--line);border-radius:var(--r);padding:26px;background:var(--bg2)}
.card .ic{font-size:26px;margin-bottom:14px}
.card h3{font-size:18px;margin-bottom:8px;letter-spacing:-.01em}
.card p{color:var(--fg2);font-size:15px}
.step{display:flex;flex-direction:column;gap:8px}
.num{width:38px;height:38px;border-radius:50%;background:var(--acc);color:var(--accfg);display:grid;place-items:center;font-weight:700;margin-bottom:8px}
.prices{display:grid;grid-template-columns:repeat(auto-fit,minmax(190px,1fr));gap:16px}
.price{border:1px solid var(--line);border-radius:var(--r);padding:26px;display:flex;flex-direction:column;gap:6px;background:var(--bg2)}
.price.hl{border-color:var(--fg)}
.price .t{color:var(--fg2);font-size:15px}
.price .v{font-size:30px;font-weight:800;letter-spacing:-.03em}
.price .v small{font-size:15px;font-weight:500;color:var(--fg3)}
.price .btn{margin-top:14px}
.dl{display:grid;grid-template-columns:repeat(3,1fr);gap:16px}
.dl a{border:1px solid var(--line);border-radius:var(--r);padding:26px;display:flex;flex-direction:column;gap:6px;background:var(--bg2);transition:border-color .15s,transform .15s}
.dl a:hover{border-color:var(--fg);transform:translateY(-2px)}
.dl b{font-size:18px}
.dl span{color:var(--fg2);font-size:14px}
.dl em{font-style:normal;color:var(--fg3);font-size:13px;margin-top:10px}
.note{text-align:center;color:var(--fg3);font-size:13px;margin-top:22px}
details{border:1px solid var(--line);border-radius:14px;padding:18px 22px;margin:10px auto;max-width:760px;background:var(--bg2)}
summary{cursor:pointer;font-weight:600;list-style:none;display:flex;justify-content:space-between;gap:12px}
summary:after{content:"+";color:var(--fg3);font-size:20px;line-height:1}
details[open] summary:after{content:"–"}
details p{color:var(--fg2);margin-top:10px}
footer{border-top:1px solid var(--line);padding:40px 0;color:var(--fg3);font-size:14px}
footer .wrap{display:flex;justify-content:space-between;gap:16px;flex-wrap:wrap}
@media(max-width:860px){nav{display:none}.grid,.dl{grid-template-columns:1fr}.hero{padding:64px 0 48px}.track{grid-template-columns:80px 1fr}}
"""

LOGO = ('<svg viewBox="0 0 1024 1024" aria-hidden="true"><rect width="1024" height="1024" rx="228" fill="currentColor"/>'
        '<path fill="var(--bg)" fill-rule="evenodd" d="M296 260 H476 A252 252 0 0 1 476 764 H296 Z M386 350 H476 A162 162 0 0 1 476 674 H386 Z"/></svg>')

DETECT = """<script>
(function(){var ua=navigator.userAgent,b=document.getElementById('main-dl'),l=document.getElementById('main-os');if(!b)return;
var os='windows';if(/Mac/.test(ua)){os='mac-arm';try{var c=document.createElement('canvas').getContext('webgl');var r=c&&c.getParameter(c.getExtension('WEBGL_debug_renderer_info').UNMASKED_RENDERER_WEBGL);if(r&&/Intel/.test(r))os='mac-intel'}catch(e){}}
b.href='/download/'+os;l.textContent=b.getAttribute('data-'+os);})();
</script>"""


def _fmt_money(n, t):
    return f"{n:,}".replace(",", " ") + " " + t["money"]


def page(code):
    t = T[code]
    e = html.escape
    rel = latest()
    ver = rel.get("version") or ""
    url = SITE + t["path"]
    other_url = SITE + T[t["other"]]["path"]
    bot = config.BOT_URL

    feats = "".join(f'<div class="card"><div class="ic">{i}</div><h3>{e(a)}</h3><p>{e(b)}</p></div>' for i, a, b in t["feats"])
    how = "".join(f'<div class="card step"><div class="num">{n}</div><h3>{e(a)}</h3><p>{e(b)}</p></div>'
                  for n, (a, b) in enumerate(t["how"], 1))
    prices = [f'<div class="price"><div class="t">{e(t["trial"])}</div><div class="v">{e(t["free"])}</div>'
              f'<div class="t">{e(t["trial_d"])}</div><a class="btn sm" href="{e(bot)}" rel="nofollow">{e(t["buy"])}</a></div>']
    for k, p in config.PLANS.items():
        hl = " hl" if k == "month" else ""
        prices.append(f'<div class="price{hl}"><div class="t">{e(t["days"].get(p["days"], config.plan_title(k, code)))}</div>'
                      f'<div class="v">{e(_fmt_money(db.plan_price(k), t))}</div>'
                      f'<a class="btn sm{" main" if hl else ""}" href="{e(bot)}" rel="nofollow">{e(t["buy"])}</a></div>')
    dls = ""
    for key, (name, sub) in t["os"].items():
        a = rel.get(key) or {}
        size = f' · {a["size"] / 1e6:.0f} MB' if a.get("size") else ""
        dls += f'<a href="/download/{key}"><b>{e(name)}</b><span>{e(sub)}</span><em>{e(t["ver"])} {e(ver)}{size}</em></a>'
    faq = "".join(f"<details><summary>{e(q)}</summary><p>{e(a)}</p></details>" for q, a in t["faq"])

    import json
    ld = [
        {"@context": "https://schema.org", "@type": "SoftwareApplication", "name": "Dublix", "url": url,
         "applicationCategory": "MultimediaApplication", "operatingSystem": "Windows, macOS", "inLanguage": code,
         "description": t["desc"], "softwareVersion": ver or None,
         "offers": {"@type": "Offer", "price": str(db.plan_price("month")), "priceCurrency": "UZS"}},
        {"@context": "https://schema.org", "@type": "FAQPage",
         "mainEntity": [{"@type": "Question", "name": q, "acceptedAnswer": {"@type": "Answer", "text": a}} for q, a in t["faq"]]},
    ]
    nav = t["nav"]
    return f"""<!doctype html>
<html lang="{code}">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width,initial-scale=1">
<title>{e(t["title"])}</title>
<meta name="description" content="{e(t["desc"])}">
<link rel="canonical" href="{url}">
<link rel="alternate" hreflang="{code}" href="{url}">
<link rel="alternate" hreflang="{t["other"]}" href="{other_url}">
<link rel="alternate" hreflang="x-default" href="{SITE}/">
<link rel="icon" href="/favicon.svg" type="image/svg+xml">
<meta name="theme-color" content="#000000">
<meta property="og:type" content="website">
<meta property="og:site_name" content="Dublix">
<meta property="og:title" content="{e(t["title"])}">
<meta property="og:description" content="{e(t["desc"])}">
<meta property="og:url" content="{url}">
<meta property="og:image" content="{SITE}/og.svg">
<meta name="twitter:card" content="summary_large_image">
{f'<meta name="google-site-verification" content="{e(config.GOOGLE_VERIFY)}">' if config.GOOGLE_VERIFY else ""}
<script type="application/ld+json">{json.dumps(ld, ensure_ascii=False)}</script>
<style>{CSS}</style>
</head>
<body>
<header><div class="wrap bar">
<a class="logo" href="{t["path"]}">{LOGO}Dublix</a>
<nav><a href="#features">{e(nav[0])}</a><a href="#how">{e(nav[1])}</a><a href="#pricing">{e(nav[2])}</a><a href="#faq">{e(nav[3])}</a></nav>
<a class="lang" href="{T[t["other"]]["path"]}" hreflang="{t["other"]}">{e(t["other_name"])}</a>
<a class="btn main sm" href="#download">{e(t["download"])}</a>
</div></header>
<main>
<div class="hero"><div class="wrap">
<div class="badge">{e(t["badge"])}</div>
<h1>{t["h1"]}</h1>
<p class="lead">{e(t["lead"])}</p>
<div class="ctas">
<a class="btn main" id="main-dl" href="#download" data-windows="Windows" data-mac-arm="macOS (Apple Silicon)" data-mac-intel="macOS (Intel)">
<svg width="18" height="18" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.2" stroke-linecap="round" stroke-linejoin="round"><path d="M12 3v12m0 0l-5-5m5 5l5-5M4 21h16"/></svg>
<span><span id="main-os">{e(t["download"])}</span> {e(t["for"]) if code == "uz" else ""}</span></a>
<a class="btn" href="{e(bot)}" rel="nofollow">{e(t["cta2"])}</a>
</div>
<p class="small"><a href="#download">{e(t["other_os"])}</a>{f" · {e(t['ver'])} {e(ver)}" if ver else ""}</p>
<div class="demo" aria-hidden="true">
<div class="track"><span>Original · EN</span><div class="wave"></div></div>
<div class="track"><span>Dublix · UZ</span><div class="wave"></div></div>
<div class="track"><span>Fon</span><div class="wave b"></div></div>
<div class="track"><span>SRT</span><div class="sub">00:00:04,120 → Bugun sizga eng qiziq joylarni ko'rsataman.</div></div>
</div>
</div></div>

<section id="features"><div class="wrap"><h2>{e(t["feat_t"])}</h2><div class="grid">{feats}</div></div></section>
<section id="how"><div class="wrap"><h2>{e(t["how_t"])}</h2><div class="grid">{how}</div></div></section>
<section id="pricing"><div class="wrap"><h2>{e(t["price_t"])}</h2><p class="sec-sub">{e(t["price_sub"])}</p><div class="prices">{"".join(prices)}</div></div></section>
<section id="download"><div class="wrap"><h2>{e(t["dl_t"])}</h2><p class="sec-sub">{e(t["dl_sub"])}</p><div class="dl">{dls}</div><p class="note">{e(t["mac_note"])}</p></div></section>
<section id="faq"><div class="wrap"><h2>{e(t["faq_t"])}</h2><div style="margin-top:40px">{faq}</div></div></section>
</main>
<footer><div class="wrap"><span>© {time.gmtime().tm_year} Dublix — {e(t["foot"])}</span><span><a href="{e(bot)}" rel="nofollow">Telegram</a> · <a href="{T[t["other"]]["path"]}">{e(t["other_name"])}</a></span></div></footer>
{DETECT}
</body>
</html>"""


def _html(s):
    return Response(s, content_type="text/html; charset=utf-8", headers={"Cache-Control": "public, max-age=300"})


@bp.get("/")
def home_uz():
    return _html(page("uz"))


@bp.get("/ru")
def home_ru():
    return _html(page("ru"))


@bp.get("/download/<os_key>")
def download(os_key):
    if os_key not in FALLBACK:
        return redirect("/#download")
    a = latest().get(os_key)
    return redirect(a["url"] if a else FALLBACK[os_key], code=302)


@bp.get("/robots.txt")
def robots():
    return Response(f"User-agent: *\nAllow: /\nDisallow: /api/\nDisallow: /tg/\nDisallow: /download/\n\nSitemap: {SITE}/sitemap.xml\n",
                    content_type="text/plain")


@bp.get("/sitemap.xml")
def sitemap():
    day = time.strftime("%Y-%m-%d", time.gmtime())
    urls = ""
    for code in ("uz", "ru"):
        u = SITE + T[code]["path"]
        alts = "".join(f'<xhtml:link rel="alternate" hreflang="{c}" href="{SITE + T[c]["path"]}"/>' for c in ("uz", "ru"))
        urls += f"<url><loc>{u}</loc><lastmod>{day}</lastmod>{alts}</url>"
    return Response('<?xml version="1.0" encoding="UTF-8"?>'
                    '<urlset xmlns="http://www.sitemaps.org/schemas/sitemap/0.9" xmlns:xhtml="http://www.w3.org/1999/xhtml">'
                    f"{urls}</urlset>", content_type="application/xml")


@bp.get("/favicon.svg")
def favicon():
    return Response('<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 1024 1024"><rect width="1024" height="1024" rx="228" fill="#000"/>'
                    '<path fill="#fff" fill-rule="evenodd" d="M296 260 H476 A252 252 0 0 1 476 764 H296 Z M386 350 H476 A162 162 0 0 1 476 674 H386 Z"/></svg>',
                    content_type="image/svg+xml", headers={"Cache-Control": "public, max-age=86400"})


@bp.get("/favicon.ico")
def favicon_ico():
    return redirect("/favicon.svg", code=301)


@bp.get("/og.svg")
def og():
    return Response('<svg xmlns="http://www.w3.org/2000/svg" width="1200" height="630" viewBox="0 0 1200 630"><rect width="1200" height="630" fill="#000"/>'
                    '<g transform="translate(90 215) scale(.195)"><rect width="1024" height="1024" rx="228" fill="#fff"/>'
                    '<path fill="#000" fill-rule="evenodd" d="M296 260 H476 A252 252 0 0 1 476 764 H296 Z M386 350 H476 A162 162 0 0 1 476 674 H386 Z"/></g>'
                    '<text x="320" y="300" fill="#fff" font-family="Arial,sans-serif" font-size="96" font-weight="700">Dublix</text>'
                    '<text x="322" y="370" fill="#aaa" font-family="Arial,sans-serif" font-size="38">Videolarni o\'zbek tiliga dublyaj qilish</text></svg>',
                    content_type="image/svg+xml")


# Google Search Console: "HTML file" usuli bilan tasdiqlash — fayl yuklash shart emas
@bp.get("/<name>.html")
def google_verify(name):
    if re.fullmatch(r"google[0-9a-f]{8,32}", name):
        return Response(f"google-site-verification: {name}.html", content_type="text/html")
    return Response("", status=404)
