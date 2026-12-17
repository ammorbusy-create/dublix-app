"""UAzimov/Uzbek-tts-chatterbox LoRA adapterini asosiy ResembleAI/chatterbox (ingliz T3) bilan birlashtiradi.
W' = W + (alpha / r) * B @ A ; text_emb / text_head (2454 token) to'liq almashtiriladi.
Faqat safetensors o'qiladi/yoziladi (pickle yo'q). Natija fp16 (yuklashda fp32 ga o'tkaziladi).
Foydalanish: python merge.py <dl_dir> <out_dir>
"""
import json
import sys
from pathlib import Path

import torch
from safetensors.torch import load_file, save_file

dl, out = Path(sys.argv[1]), Path(sys.argv[2])
out.mkdir(parents=True, exist_ok=True)
cfg = json.loads((dl / "adapter_config.json").read_text()) if (dl / "adapter_config.json").exists() else {"r": 128, "lora_alpha": 256}
scale = cfg["lora_alpha"] / cfg["r"]
base = load_file(str(dl / "t3_cfg.safetensors"))
ad = load_file(str(dl / "adapter_model.safetensors"))
P = "base_model.model."

merged = dict(base)
done = 0
for k, a in ad.items():
    if not k.endswith(".lora_A.weight"):
        continue
    mod = k[len(P):-len(".lora_A.weight")]
    b = ad[k.replace("lora_A", "lora_B")]
    wk = mod + ".weight"
    if wk not in merged:
        raise SystemExit(f"asosiy modelda yo'q: {wk}")
    w = merged[wk].float()
    delta = (b.float() @ a.float()) * scale
    if delta.shape != w.shape:
        raise SystemExit(f"o'lcham mos emas {wk}: {tuple(w.shape)} vs {tuple(delta.shape)}")
    merged[wk] = w + delta
    done += 1
for name in ("text_emb.weight", "text_head.weight"):
    merged[name] = ad[P + name].float()
left = [k for k in ad if not (k.endswith("lora_A.weight") or k.endswith("lora_B.weight")) and k[len(P):] not in merged]
if left:
    raise SystemExit(f"ishlatilmagan kalitlar: {left[:5]}")
print(f"LoRA birlashtirildi: {done} modul, scale={scale}, text vocab={merged['text_emb.weight'].shape[0]}")
save_file({k: v.half().contiguous() if v.is_floating_point() else v.contiguous() for k, v in merged.items()}, str(out / "t3_uz.safetensors"))
print("saqlandi:", out / "t3_uz.safetensors")
