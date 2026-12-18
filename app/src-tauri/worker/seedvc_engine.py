"""SPDX-License-Identifier: GPL-3.0-or-later (Seed-VC inference.py asosida moslashtirilgan)

Seed-VC (v1, "seed-uvit-whisper-small-wavenet") bilan ovozni o'tkazish (STS).

Seed-VC kodi (GPL-3.0, github.com/Plachtaa/seed-vc) ilova bilan birga kelmaydi: model o'rnatilganda
`<models>/seed-vc/code` papkasiga alohida yuklanadi. Bu fayl faqat uni chaqiradi.

Nega aynan shu variant:
  * Whisper-small kontent kodlovchisi — istalgan tildagi nutqni yaxshi tushunadi (ko'p tilli);
  * uzunlikni saqlaydi (length_adjust=1.0) — kesish va 50/50 qoidasi buzilmaydi;
  * 98M parametr — CPU'da ham ishlaydi, GPU'da juda tez.
"""
import os
import sys

DIT_REPO = "Plachta/Seed-VC"
DIT_FILE = "DiT_seed_v2_uvit_whisper_small_wavenet_bigvgan_pruned.pth"
DIT_CONFIG = "config_dit_mel_seed_uvit_whisper_small_wavenet.yml"
CAMPPLUS = ("funasr/campplus", "campplus_cn_common.bin")
REF_MAX_S = 25  # namuna ovoz shu uzunlikkacha ishlatiladi


def _crossfade(a, b, n):
    import numpy as np
    fo = np.cos(np.linspace(0, np.pi / 2, n)) ** 2
    fi = np.cos(np.linspace(np.pi / 2, 0, n)) ** 2
    if len(b) < n:
        b[:n] = b[:n] * fi[:len(b)] + (a[-n:] * fo)[:len(b)]
    else:
        b[:n] = b[:n] * fi + a[-n:] * fo
    return b


class SeedVC:
    def __init__(self, code_dir, dev):
        import torch
        import yaml
        from huggingface_hub import hf_hub_download
        if code_dir not in sys.path:
            sys.path.insert(0, code_dir)
        from modules.commons import recursive_munch, build_model, load_checkpoint
        from modules.campplus.DTDNN import CAMPPlus
        from modules.bigvgan import bigvgan
        from modules.audio import mel_spectrogram
        from transformers import AutoFeatureExtractor, WhisperModel

        self.torch = torch
        self.dev = torch.device(dev)
        ckpt = hf_hub_download(DIT_REPO, DIT_FILE)
        cfg = yaml.safe_load(open(hf_hub_download(DIT_REPO, DIT_CONFIG), encoding="utf-8"))
        mp = recursive_munch(cfg["model_params"])
        mp.dit_type = "DiT"
        model = build_model(mp, stage="DiT")
        model, _, _, _ = load_checkpoint(model, None, ckpt, load_only_params=True, ignore_modules=[], is_distributed=False)
        for k in model:
            model[k].eval()
            model[k].to(self.dev)
        model.cfm.estimator.setup_caches(max_batch_size=1, max_seq_length=8192)
        self.model = model

        sp = cfg["preprocess_params"]["spect_params"]
        self.sr = cfg["preprocess_params"]["sr"]
        self.hop = sp["hop_length"]
        mel_args = {
            "n_fft": sp["n_fft"], "win_size": sp["win_length"], "hop_size": sp["hop_length"], "num_mels": sp["n_mels"],
            "sampling_rate": self.sr, "fmin": sp.get("fmin", 0),
            "fmax": None if sp.get("fmax", "None") == "None" else 8000, "center": False,
        }
        self.to_mel = lambda x: mel_spectrogram(x, **mel_args)

        camp = CAMPPlus(feat_dim=80, embedding_size=192)
        camp.load_state_dict(torch.load(hf_hub_download(*CAMPPLUS), map_location="cpu"))
        self.campplus = camp.eval().to(self.dev)

        voc = bigvgan.BigVGAN.from_pretrained(mp.vocoder.name, use_cuda_kernel=False)
        voc.remove_weight_norm()
        self.vocoder = voc.eval().to(self.dev)

        # CPU'da float16 sekin — faqat GPU'da yarim aniqlik
        wdt = torch.float16 if dev == "cuda" else torch.float32
        wm = WhisperModel.from_pretrained(mp.speech_tokenizer.name, torch_dtype=wdt)
        del wm.decoder
        self.whisper = wm.to(self.dev).eval()
        self.feat = AutoFeatureExtractor.from_pretrained(mp.speech_tokenizer.name)

    # --------------------------------------------------------------- yordamchilar
    def _semantic(self, w16):
        torch = self.torch
        inp = self.feat([w16.squeeze(0).cpu().numpy()], return_tensors="pt", return_attention_mask=True, sampling_rate=16000)
        x = self.whisper._mask_input_features(inp.input_features, attention_mask=inp.attention_mask).to(self.dev)
        with torch.no_grad():
            out = self.whisper.encoder(x.to(self.whisper.encoder.dtype), head_mask=None, output_attentions=False,
                                       output_hidden_states=False, return_dict=True)
        s = out.last_hidden_state.to(torch.float32)
        return s[:, :w16.size(-1) // 320 + 1]

    def _semantic_long(self, w16):
        """30 soniyadan uzun audio: 5 s ustma-ust bo'laklar (Seed-VC'ning o'z usuli)."""
        torch = self.torch
        if w16.size(-1) <= 16000 * 30:
            return self._semantic(w16)
        ov = 5
        parts, buf, done = [], None, 0
        while done < w16.size(-1):
            if buf is None:
                chunk = w16[:, done:done + 16000 * 30]
            else:
                chunk = torch.cat([buf, w16[:, done:done + 16000 * (30 - ov)]], dim=-1)
            s = self._semantic(chunk)
            parts.append(s if done == 0 else s[:, 50 * ov:])
            buf = chunk[:, -16000 * ov:]
            done += 30 * 16000 if done == 0 else chunk.size(-1) - 16000 * ov
        return torch.cat(parts, dim=1)

    # --------------------------------------------------------------- asosiy
    def convert(self, src_path, ref_path, out_path, steps, progress=None):
        import librosa
        import numpy as np
        import soundfile as sf
        import torchaudio
        torch = self.torch
        sr, hop = self.sr, self.hop
        src = librosa.load(src_path, sr=sr)[0]
        ref = librosa.load(ref_path, sr=sr)[0][:sr * REF_MAX_S]
        n_src = len(src)
        src_t = torch.tensor(src).unsqueeze(0).float().to(self.dev)
        ref_t = torch.tensor(ref).unsqueeze(0).float().to(self.dev)
        with torch.no_grad():
            s16 = torchaudio.functional.resample(src_t, sr, 16000)
            r16 = torchaudio.functional.resample(ref_t, sr, 16000)
            S_alt = self._semantic_long(s16)
            S_ori = self._semantic(r16)
            mel = self.to_mel(src_t)
            mel2 = self.to_mel(ref_t)
            tl = torch.LongTensor([mel.size(2)]).to(self.dev)  # length_adjust = 1.0: uzunlik o'zgarmaydi
            tl2 = torch.LongTensor([mel2.size(2)]).to(self.dev)
            f2 = torchaudio.compliance.kaldi.fbank(r16.cpu(), num_mel_bins=80, dither=0, sample_frequency=16000)
            f2 = f2 - f2.mean(dim=0, keepdim=True)
            style = self.campplus(f2.unsqueeze(0).to(self.dev))
            cond = self.model.length_regulator(S_alt, ylens=tl, n_quantizers=3, f0=None)[0]
            prompt = self.model.length_regulator(S_ori, ylens=tl2, n_quantizers=3, f0=None)[0]

            ctx = sr // hop * 30
            win = max(64, ctx - mel2.size(2))
            ovf = 16
            ovw = ovf * hop
            done, chunks, prev = 0, [], None
            total = cond.size(1)
            use16 = self.dev.type == "cuda"
            while done < total:
                cc = cond[:, done:done + win]
                last = done + win >= total
                cat = torch.cat([prompt, cc], dim=1)
                with torch.autocast(device_type=self.dev.type, dtype=torch.float16, enabled=use16):
                    vt = self.model.cfm.inference(cat, torch.LongTensor([cat.size(1)]).to(self.dev), mel2, style, None, steps,
                                                  inference_cfg_rate=0.7)
                    vt = vt[:, :, mel2.size(-1):]
                w = self.vocoder(vt.float()).squeeze().float().cpu().numpy()
                if prev is None:
                    if last:
                        chunks.append(w)
                        break
                    chunks.append(w[:-ovw])
                elif last:
                    chunks.append(_crossfade(prev, w, ovw))
                    break
                else:
                    chunks.append(_crossfade(prev, w[:-ovw], ovw))
                prev = w[-ovw:]
                done += vt.size(2) - ovf
                if progress:
                    progress(min(0.99, done / total))
        out = np.concatenate(chunks).astype(np.float32)
        # uzunlik manba bilan aynan bir xil bo'lsin (vocoder bir necha namuna farq qilishi mumkin)
        out = out[:n_src] if len(out) >= n_src else np.pad(out, (0, n_src - len(out)))
        sf.write(out_path, out, sr)
        return sr
