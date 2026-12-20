"""Dublix "Dvigatel" ishchisi: kompyuterdagi ovoz modellari (Chatterbox TTS, Kokoro, Gapiring v2, Seed-VC; edge-tts zaxira).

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
if ROOT not in sys.path:
    sys.path.insert(0, ROOT)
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


def seed_vc(code_dir):
    """Seed-VC: CUDA → GPU; Mac → MPS (ishlamasa CPU); qolganida CPU."""
    _only("seed_vc")
    if "seed_vc" not in _models:
        from seedvc_engine import SeedVC
        dev = device()
        try:
            _models["seed_vc"] = SeedVC(code_dir, dev)
        except Exception:
            if dev == "cpu":
                raise
            traceback.print_exc()
            _models["seed_vc"] = SeedVC(code_dir, "cpu")
    return _models["seed_vc"]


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


# ------------------------------------------------------------------ Kokoro-82M (ONNX)
# kokoro-onnx (MIT) paketining kichik qismi shu yerga ko'chirilgan: paket numpy>=2 talab qiladi, Chatterbox esa numpy<2.
# Lug'at: kokoro_config.json (hexgrad/Kokoro-82M, Apache 2.0).
KOKORO_LANG = {"a": "en-us", "b": "en-gb", "e": "es", "f": "fr-fr", "h": "hi", "i": "it", "p": "pt-br"}
KOKORO_SR = 24000
KOKORO_MAX = 510


class _Kokoro:
    def __init__(self, model_dir):
        import numpy as np
        import onnxruntime as rt
        import espeakng_loader
        from phonemizer.backend.espeak.wrapper import EspeakWrapper
        EspeakWrapper.set_data_path(espeakng_loader.get_data_path())
        EspeakWrapper.set_library(espeakng_loader.get_library_path())
        with open(os.path.join(ROOT, "kokoro_config.json"), encoding="utf-8") as f:
            self.vocab = json.load(f)["vocab"]
        so = rt.SessionOptions()
        so.intra_op_num_threads = max(1, min(8, os.cpu_count() or 4))
        self.sess = rt.InferenceSession(os.path.join(model_dir, "kokoro-v1.0.int8.onnx"), so, providers=["CPUExecutionProvider"])
        self.voices = np.load(os.path.join(model_dir, "voices-v1.0.bin"))
        self.names = {i.name for i in self.sess.get_inputs()}

    def phonemes(self, text, lang):
        import phonemizer
        ph = phonemizer.phonemize(text, lang, preserve_punctuation=True, with_stress=True)
        return "".join(c for c in ph if c in self.vocab).strip()

    def audio(self, ph, voice):
        import numpy as np
        tokens = [self.vocab[c] for c in ph[:KOKORO_MAX] if c in self.vocab]
        style = self.voices[voice][len(tokens)]
        ids = [[0, *tokens, 0]]
        if "input_ids" in self.names:
            inp = {"input_ids": ids, "style": np.array(style, dtype=np.float32), "speed": np.array([1], dtype=np.int32)}
        else:
            inp = {"tokens": ids, "style": style, "speed": np.ones(1, dtype=np.float32)}
        return self.sess.run(None, inp)[0]


def kokoro(model_dir):
    _only("kokoro")
    if "kokoro" not in _models:
        _models["kokoro"] = _Kokoro(model_dir)
    return _models["kokoro"]


def tts_kokoro(req, rid):
    import numpy as np
    import soundfile as sf
    k = kokoro(req["model_dir"])
    voice = req["voice"]
    lang = KOKORO_LANG.get(voice[:1], "en-us")
    pieces = split_sentences(norm_text(req["text"]), 300)
    if not pieces:
        raise RuntimeError("EMPTY_TEXT")
    out = []
    for i, s in enumerate(pieces):
        ph = k.phonemes(s, lang)
        # fonemalar 510 dan oshsa — tinish belgilarida bo'linadi
        chunks, cur = [], ""
        for part in re.split(r"(?<=[.,!?;:])\s*", ph):
            if cur and len(cur) + len(part) + 1 > KOKORO_MAX:
                chunks.append(cur)
                cur = part
            else:
                cur = (cur + " " + part).strip()
        if cur:
            chunks.append(cur)
        for c in chunks:
            out += [k.audio(c, voice), np.zeros(int(KOKORO_SR * 0.25), dtype=np.float32)]
        send({"id": rid, "progress": (i + 1) / len(pieces)})
    sf.write(req["out"], np.concatenate(out), KOKORO_SR)
    return {"sr": KOKORO_SR, "pieces": len(pieces)}


# ------------------------------------------------------------------ Gapiring v2 (O'zbekcha, ONNX, MIT + CC BY 4.0)
GAPIRING_SR = 24000
GAPIRING_PRESETS = {
    "f1_warm": ("f1", "assistant", "warm"),
    "f1_narrator": ("f1", "narrator", "book"),
    "f1_news": ("f1", "narrator", "news"),
    "m1_warm": ("m1", "assistant", "warm"),
    "m1_narrator": ("m1", "narrator", "book"),
    "m1_news": ("m1", "narrator", "news"),
}


def _patch_tokenizers():
    """tokenizers 1.0+ da Tokenizer.from_file() .compile() chaqirilmaguncha .encode() bermaydi."""
    try:
        import tokenizers
        Tok = tokenizers.Tokenizer
        if not hasattr(Tok, "encode") and hasattr(Tok, "compile") and not getattr(Tok, "_dublix_patched", False):
            orig = Tok.from_file
            Tok.from_file = staticmethod(lambda *a, **kw: orig(*a, **kw).compile())
            Tok._dublix_patched = True
    except Exception:
        pass


def gapiring_tts():
    _only("gapiring")
    if "gapiring" not in _models:
        _patch_tokenizers()
        from gapiring import Gapiring
        threads = max(1, min(8, os.cpu_count() or 4))
        _models["gapiring"] = Gapiring(threads=threads, normalize="literary")
    return _models["gapiring"]


def tts_gapiring(req, rid):
    import numpy as np
    import soundfile as sf
    m = gapiring_tts()
    vid = req.get("voice") or "f1_narrator"
    voice, role, manner = GAPIRING_PRESETS.get(vid, (vid if vid in ("f1", "m1") else "f1", "narrator", "book"))
    pieces = split_sentences(norm_text(req["text"]), 300)
    if not pieces:
        raise RuntimeError("EMPTY_TEXT")
    gap = np.zeros(int(GAPIRING_SR * 0.25), dtype=np.float32)
    out = []
    for i, s in enumerate(pieces):
        chunks = [np.asarray(c, dtype=np.float32) for c in m.stream(s, voice=voice, role=role, manner=manner)]
        if chunks:
            out.append(np.concatenate(chunks))
            out.append(gap)
        send({"id": rid, "progress": (i + 1) / len(pieces)})
    if not out:
        raise RuntimeError("EMPTY_AUDIO")
    sf.write(req["out"], np.concatenate(out), GAPIRING_SR)
    return {"sr": GAPIRING_SR, "pieces": len(pieces)}


# ------------------------------------------------------------------ VC
VC_STEPS = {"cuda": 25, "mps": 15, "cpu": 10}  # diffuziya qadamlari: sifat ↔ tezlik


def vc_seed(req, rid):
    m = seed_vc(req["code_dir"])
    steps = int(req.get("steps") or VC_STEPS.get(m.dev.type, 10))
    prog = lambda x: send({"id": rid, "progress": x})
    try:
        sr = m.convert(req["src"], req["ref"], req["out"], steps, prog)
    except Exception:
        if m.dev.type != "mps":
            raise
        # MPS'da yetishmaydigan amal bo'lsa — CPU'da qayta
        traceback.print_exc()
        _models.pop("seed_vc", None)
        from seedvc_engine import SeedVC
        m = _models["seed_vc"] = SeedVC(req["code_dir"], "cpu")
        sr = m.convert(req["src"], req["ref"], req["out"], VC_STEPS["cpu"], prog)
    return {"sr": sr, "device": m.dev.type}


# ------------------------------------------------------------------ edge-tts zaxira (Rust ulanishi ishlamasa)
def tts_edge(req, rid):
    import asyncio
    import edge_tts

    async def go():
        await edge_tts.Communicate(req["text"], req["voice"]).save(req["out"])
    asyncio.run(go())
    return {}


# ------------------------------------------------------------------ modellarni oldindan yuklash
def _dir_size(path):
    total = 0
    for root, _, files in os.walk(path):
        for f in files:
            try:
                total += os.path.getsize(os.path.join(root, f))
            except OSError:
                pass
    return total


def fetch(req, rid):
    """Modelni yuklab, xotiraga ochib tekshiradi. Yuklanish: Hugging Face keshi hajmi o'sishi bo'yicha progress (baytlarda)."""
    import threading
    model = req["model"]
    hub = os.path.join(os.environ.get("HF_HOME", os.path.expanduser("~/.cache/huggingface")), "hub")
    expected = max(1, int(req.get("expected_bytes") or 1))
    start = _dir_size(hub)
    stop = threading.Event()

    def watch():
        while not stop.wait(2.0):
            grown = max(0, _dir_size(hub) - start)
            send({"id": rid, "progress": min(0.99, grown / expected), "msg": str(grown)})
    t = threading.Thread(target=watch, daemon=True)
    t.start()
    try:
        return _fetch(req, model)
    finally:
        stop.set()


def _fetch(req, model):
    if model == "chatterbox-multi":
        cb_multi()
    elif model == "seed-vc":
        seed_vc(req["code_dir"])
    elif model == "kokoro":
        kokoro(req["model_dir"])
    elif model == "gapiring":
        gapiring_tts()
    else:
        raise RuntimeError(f"BAD_MODEL:{model}")
    return {"device": "cpu" if model in ("kokoro", "gapiring") else device()}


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
    elif model == "seed-vc":
        vc_seed({"src": sample, "ref": sample, "out": out, "code_dir": req["code_dir"]}, rid)
    elif model == "kokoro":
        tts_kokoro({"text": "This is a short sample sentence to measure the speed.", "voice": "af_heart", "model_dir": req["model_dir"], "out": out}, rid)
        dur = sf.info(out).duration
    elif model == "gapiring":
        tts_gapiring({"text": "Bu tezlikni o'lchash uchun qisqa namuna gapi. Dublix kompyuteringizda ishlaydi.", "voice": "f1_narrator", "out": out}, rid)
        dur = sf.info(out).duration
    else:
        raise RuntimeError(f"BAD_MODEL:{model}")
    el = time.time() - t0
    dev = "cpu" if model in ("kokoro", "gapiring") else device()
    return {"seconds": el, "audio": dur, "rtf": el / max(dur, 0.1), "device": dev}


HANDLERS = {
    "ping": lambda req, rid: {"device": device()},
    "tts": lambda req, rid: tts_chatterbox(req, rid),
    "vc": vc_seed,
    "edge": tts_edge,
    "kokoro": tts_kokoro,
    "gapiring": tts_gapiring,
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
