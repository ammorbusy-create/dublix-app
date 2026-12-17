"""Dublix "Dvigatel" ishchisi: PyTorch modellari (Chatterbox TTS va VC, edge-tts zaxira).

Ilova (Rust) bu jarayonni bir marta ishga tushiradi va stdin orqali JSON qatorlar yuboradi:
    {"id": 1, "cmd": "tts", ...}
Javob stdout'ga JSON qator bo'lib qaytadi:
    {"id": 1, "ok": true, ...}            yakuniy javob
    {"id": 1, "progress": 0.4, "msg": ""}  oraliq holat
Boshqa hamma chiqish (kutubxona xabarlari) stderr'ga ketadi — stdout faqat protokol uchun.
"""
import json
import os
import re
import sys
import time
import traceback

PROTO = sys.stdout
sys.stdout = sys.stderr  # kutubxonalar print() qilsa protokol buzilmasin

ROOT = os.path.dirname(os.path.abspath(__file__))
_models = {}


def send(obj):
    PROTO.write(json.dumps(obj, ensure_ascii=False) + "\n")
    PROTO.flush()


def device():
    import torch
    if torch.cuda.is_available():
        return "cuda"
    if getattr(torch.backends, "mps", None) and torch.backends.mps.is_available():
        return "mps"
    return "cpu"


def _threads():
    try:
        import torch
        torch.set_num_threads(max(1, min(8, os.cpu_count() or 4)))
    except Exception:
        pass


# ------------------------------------------------------------------ Chatterbox
CB_LANGS = {"ar", "da", "de", "el", "en", "es", "fi", "fr", "he", "hi", "it", "ja", "ko", "ms", "nl", "no", "pl", "pt", "ru", "sv",
            "sw", "tr", "zh"}


def _only(name):
    """Xotirada bir vaqtda faqat bitta katta model (8 GB'li kompyuterlar uchun)."""
    for k in list(_models):
        if k != name:
            del _models[k]
    if name not in _models:
        import gc
        gc.collect()
        try:
            import torch
            if torch.cuda.is_available():
                torch.cuda.empty_cache()
        except Exception:
            pass


def cb_multi():
    _only("cb_multi")
    if "cb_multi" not in _models:
        from chatterbox.mtl_tts import ChatterboxMultilingualTTS
        dev = device()
        # MPS'da ba'zi amallar yo'q — Chatterbox CPU'da barqarorroq (Mac'da baribir tez)
        _models["cb_multi"] = ChatterboxMultilingualTTS.from_pretrained(device="cuda" if dev == "cuda" else "cpu")
    return _models["cb_multi"]


def cb_vc():
    _only("cb_vc")
    if "cb_vc" not in _models:
        from chatterbox.vc import ChatterboxVC
        dev = device()
        _models["cb_vc"] = ChatterboxVC.from_pretrained(device="cuda" if dev == "cuda" else "cpu")
    return _models["cb_vc"]


def norm_text(t):
    t = re.sub("[ʻʼ‘’`´]", "'", t)
    return re.sub(r"\s+", " ", t).strip()


def split_sentences(text, max_chars=220):
    """Chatterbox uzun matnni kesib qo'yadi — gaplar bo'yicha, har biri ~220 belgigacha."""
    out = []
    for line in text.split("\n"):
        line = line.strip()
        if not line:
            continue
        parts = re.split(r"(?<=[.!?…])\s+", line)
        cur = ""
        for p in parts:
            if cur and len(cur) + len(p) + 1 > max_chars:
                out.append(cur)
                cur = p
            else:
                cur = (cur + " " + p).strip()
            while len(cur) > max_chars:  # juda uzun gap: vergul/bo'sh joyda
                cut = max(cur.rfind(",", 0, max_chars), cur.rfind(" ", 0, max_chars))
                cut = cut if cut > 40 else max_chars
                out.append(cur[:cut + 1].strip())
                cur = cur[cut + 1:].strip()
        if cur:
            out.append(cur)
    return out


def save_wav(path, wav, sr):
    import torch
    import torchaudio
    if wav.dim() == 1:
        wav = wav.unsqueeze(0)
    torchaudio.save(path, wav.detach().cpu().to(torch.float32), sr)


def tts_chatterbox(req, rid):
    import torch
    lang = req.get("lang", "en")
    if lang not in CB_LANGS:
        raise RuntimeError(f"LANG_NOT_SUPPORTED:{lang}")
    m = cb_multi()
    ref = req.get("ref") or None
    pieces = split_sentences(norm_text(req["text"]) if lang != "zh" else req["text"])
    if not pieces:
        raise RuntimeError("EMPTY_TEXT")
    gap = torch.zeros(1, int(m.sr * 0.28))
    out = []
    for i, s in enumerate(pieces):
        kw = {"language_id": lang}
        if ref:
            kw["audio_prompt_path"] = ref
        wav = m.generate(s, **kw)
        out += [wav.cpu(), gap]
        send({"id": rid, "progress": (i + 1) / len(pieces)})
    save_wav(req["out"], torch.cat(out, dim=-1), m.sr)
    return {"sr": m.sr, "pieces": len(pieces)}


# ------------------------------------------------------------------ VC
def vc_chatterbox(req, rid):
    m = cb_vc()
    wav = m.generate(audio=req["src"], target_voice_path=req["ref"])
    save_wav(req["out"], wav, m.sr)
    return {"sr": m.sr}


# ------------------------------------------------------------------ edge-tts zaxira (Rust ulanishi ishlamasa)
def tts_edge(req, rid):
    import asyncio
    import edge_tts

    async def go():
        await edge_tts.Communicate(req["text"], req["voice"]).save(req["out"])
    asyncio.run(go())
    return {}


# ------------------------------------------------------------------ modellarni oldindan yuklash
def fetch(req, rid):
    model = req["model"]
    send({"id": rid, "progress": 0.05, "msg": "boshlandi"})
    if model == "chatterbox-multi":
        cb_multi()
    elif model == "chatterbox-vc":
        cb_vc()
    else:
        raise RuntimeError(f"BAD_MODEL:{model}")
    return {"device": device()}


# ------------------------------------------------------------------ tezlik o'lchash
def bench(req, rid):
    """Modelni `sample` (taxminan 10 s nutq) ustida ishlatib, real vaqt koeffitsiyentini qaytaradi."""
    import soundfile as sf
    model = req["model"]
    sample = req["sample"]
    dur = sf.info(sample).duration
    out = req["out"]
    t0 = time.time()
    if model == "chatterbox-multi":
        tts_chatterbox({"text": req.get("text", "This is a short benchmark sentence for timing."), "lang": req.get("lang", "en"),
                        "ref": sample, "out": out}, rid)
        dur = sf.info(out).duration
    elif model == "chatterbox-vc":
        vc_chatterbox({"src": sample, "ref": sample, "out": out}, rid)
    else:
        raise RuntimeError(f"BAD_MODEL:{model}")
    el = time.time() - t0
    return {"seconds": el, "audio": dur, "rtf": el / max(dur, 0.1), "device": device()}


HANDLERS = {
    "ping": lambda req, rid: {"device": device()},
    "tts": lambda req, rid: tts_chatterbox(req, rid),
    "vc": vc_chatterbox,
    "edge": tts_edge,
    "fetch": fetch,
    "bench": bench,
}


def main():
    _threads()
    send({"ready": True})
    for line in sys.stdin:
        line = line.strip()
        if not line:
            continue
        try:
            req = json.loads(line)
        except Exception:
            continue
        rid = req.get("id")
        if req.get("cmd") == "quit":
            break
        try:
            res = HANDLERS[req["cmd"]](req, rid) or {}
            send({"id": rid, "ok": True, **res})
        except Exception as e:
            traceback.print_exc()
            send({"id": rid, "ok": False, "error": str(e)[:500]})


if __name__ == "__main__":
    main()
