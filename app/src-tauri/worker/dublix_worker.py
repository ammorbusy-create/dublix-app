"""Dublix "Dvigatel" ishchisi: kompyuterdagi ovoz modellari (Chatterbox TTS/VC, o'zbekcha Chatterbox, Silero, Kokoro; edge-tts zaxira).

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


# ------------------------------------------------------------------ o'zbekcha Chatterbox (UAzimov LoRA, birlashtirilgan)
UZ_BASE = ("ve.safetensors", "s3gen.safetensors", "conds.pt")


def cb_uz(model_dir):
    """model_dir: t3_uz.safetensors + uz_tokenizer.json. Qolgani (ovoz enkoderi, vokoder) — rasmiy ResembleAI/chatterbox."""
    _only("cb_uz")
    if "cb_uz" not in _models:
        import torch
        from huggingface_hub import hf_hub_download
        from safetensors.torch import load_file
        from chatterbox.models.s3gen import S3Gen
        from chatterbox.models.t3 import T3
        from chatterbox.models.t3.modules.t3_config import T3Config
        from chatterbox.models.tokenizers import EnTokenizer
        from chatterbox.models.voice_encoder import VoiceEncoder
        from chatterbox.tts import ChatterboxTTS, Conditionals
        # ilova bu fayllarni o'zi model papkasiga yuklaydi; yo'q bo'lsa (eski o'rnatish) — Hugging Face keshidan
        base = {f: (os.path.join(model_dir, f) if os.path.exists(os.path.join(model_dir, f)) else hf_hub_download("ResembleAI/chatterbox", f))
                for f in UZ_BASE}
        dev = "cuda" if device() == "cuda" else "cpu"
        ve = VoiceEncoder()
        ve.load_state_dict(load_file(base["ve.safetensors"]))
        ve.to(dev).eval()
        t3 = T3(T3Config(text_tokens_dict_size=2454))
        sd = {k: v.float() for k, v in load_file(os.path.join(model_dir, "t3_uz.safetensors")).items()}
        t3.load_state_dict(sd)
        t3.to(dev).eval()
        s3 = S3Gen()
        s3.load_state_dict(load_file(base["s3gen.safetensors"]), strict=False)
        s3.to(dev).eval()
        tok = EnTokenizer(os.path.join(model_dir, "uz_tokenizer.json"))
        conds = Conditionals.load(base["conds.pt"], map_location=torch.device("cpu")).to(dev)
        _models["cb_uz"] = ChatterboxTTS(t3, s3, ve, tok, dev, conds=conds)
    return _models["cb_uz"]


def tts_chatterbox_uz(req, rid):
    import torch
    from uz_normalize import normalize_uz
    m = cb_uz(req["model_dir"])
    ref = req.get("ref") or None
    pieces = split_sentences(normalize_uz(norm_text(req["text"])), 200)
    if not pieces:
        raise RuntimeError("EMPTY_TEXT")
    gap = torch.zeros(1, int(m.sr * 0.28))
    out = []
    for i, s in enumerate(pieces):
        # muallif tavsiyasi: repetition_penalty=2.0 (1.2 gapni yarmida kesadi)
        kw = {"repetition_penalty": 2.0, "temperature": 0.8, "exaggeration": 0.5, "cfg_weight": 0.5}
        if ref:
            kw["audio_prompt_path"] = ref
        wav = m.generate(s, **kw)
        out += [wav.cpu(), gap]
        send({"id": rid, "progress": (i + 1) / len(pieces)})
    save_wav(req["out"], torch.cat(out, dim=-1), m.sr)
    return {"sr": m.sr, "pieces": len(pieces)}


# ------------------------------------------------------------------ Silero v5 (faqat MIT "cis_base" modeli)
def silero(path):
    _only("silero")
    if "silero" not in _models:
        import torch
        imp = torch.package.PackageImporter(path)
        m = imp.load_pickle("tts_models", "model")
        m.to(torch.device("cpu"))
        _models["silero"] = m
    return _models["silero"]


def tts_silero(req, rid):
    import torch
    m = silero(req["model"])
    sr = 48000
    pieces = split_sentences(norm_text(req["text"]), 600)
    if not pieces:
        raise RuntimeError("EMPTY_TEXT")
    gap = torch.zeros(int(sr * 0.25))
    out = []
    for i, s in enumerate(pieces):
        try:
            out += [m.apply_tts(text=s, speaker=req["voice"], sample_rate=sr).cpu(), gap]
        except ValueError:
            # ovoz tilining alifbosida bo'lmagan matn (masalan qozoq ovoziga lotincha)
            raise RuntimeError("SILERO_TEXT")
        send({"id": rid, "progress": (i + 1) / len(pieces)})
    save_wav(req["out"], torch.cat(out), sr)
    return {"sr": sr, "pieces": len(pieces)}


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
    elif model == "chatterbox-vc":
        cb_vc()
    elif model == "chatterbox-uz":
        cb_uz(req["model_dir"])
    elif model == "silero":
        silero(req["model_path"])
    elif model == "kokoro":
        kokoro(req["model_dir"])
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
    elif model == "chatterbox-uz":
        tts_chatterbox_uz({"text": "Bu tezlikni o'lchash uchun qisqa gap.", "model_dir": req["model_dir"], "ref": sample, "out": out}, rid)
        dur = sf.info(out).duration
    elif model == "silero":
        tts_silero({"text": "Bu tezlikni o'lchash uchun qisqa namuna gapi. Dublix kompyuteringizda ishlaydi.", "voice": "uzb_saida",
                    "model": req["model_path"], "out": out}, rid)
        dur = sf.info(out).duration
    elif model == "kokoro":
        tts_kokoro({"text": "This is a short sample sentence to measure the speed.", "voice": "af_heart", "model_dir": req["model_dir"], "out": out}, rid)
        dur = sf.info(out).duration
    else:
        raise RuntimeError(f"BAD_MODEL:{model}")
    el = time.time() - t0
    return {"seconds": el, "audio": dur, "rtf": el / max(dur, 0.1), "device": device()}


HANDLERS = {
    "ping": lambda req, rid: {"device": device()},
    "tts": lambda req, rid: tts_chatterbox(req, rid),
    "vc": vc_chatterbox,
    "edge": tts_edge,
    "tts_uz": tts_chatterbox_uz,
    "silero": tts_silero,
    "kokoro": tts_kokoro,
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
