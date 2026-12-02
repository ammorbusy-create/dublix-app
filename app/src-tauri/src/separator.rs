//! Vokal / fon ajratish: UVR MDX-Net (Kim_Vocal_2) ONNX modeli, CPU'da ONNX Runtime orqali.
use anyhow::{anyhow, Context, Result};
use ort::session::Session;
use ort::value::Tensor;
use realfft::{num_complex::Complex32, RealFftPlanner};
use std::path::Path;

pub const N_FFT: usize = 7680;
pub const HOP: usize = 1024;
pub const DIM_F: usize = 3072;
pub const DIM_T: usize = 256;
pub const COMPENSATE: f32 = 1.009;
const BINS: usize = N_FFT / 2 + 1;
const CHUNK: usize = HOP * (DIM_T - 1);
const TRIM: usize = N_FFT / 2;
const GEN: usize = CHUNK - 2 * TRIM;

static ENV: std::sync::OnceLock<ort::environment::Environment> = std::sync::OnceLock::new();
static ENV_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

/// ONNX Runtime kutubxonasini (ilova ichidagi) bir marta yuklaydi.
fn env(dylib: &Path) -> Result<&'static ort::environment::Environment> {
    let _g = ENV_LOCK.lock().unwrap();
    if let Some(e) = ENV.get() {
        return Ok(e);
    }
    let e = ort::init_from(dylib)
        .map_err(|e| anyhow!("ONNX Runtime yuklanmadi: {e}"))?
        .with_name("dublix")
        .build()
        .map_err(|e| anyhow!("ONNX Runtime: {e}"))?;
    Ok(ENV.get_or_init(|| e))
}

pub struct Separator {
    session: Session,
    window: Vec<f32>,
    planner: RealFftPlanner<f32>,
}

impl Separator {
    pub fn new(runtime: &Path, model: &Path) -> Result<Self> {
        let env = env(runtime)?;
        let threads = std::thread::available_parallelism().map(|n| n.get()).unwrap_or(4).clamp(1, 8);
        let e = |e: ort::Error<_>| anyhow!("ONNX: {e}");
        let session = Session::builder(env)
            .map_err(|e| anyhow!("ONNX: {e}"))?
            .with_intra_threads(threads)
            .map_err(e)?
            .commit_from_file(model)
            .map_err(|e| anyhow!("{e}"))
            .context("modelni ochib bo'lmadi")?;
        let window = (0..N_FFT)
            .map(|i| 0.5 - 0.5 * (2.0 * std::f32::consts::PI * i as f32 / N_FFT as f32).cos())
            .collect();
        Ok(Self { session, window, planner: RealFftPlanner::new() })
    }

    fn stft(&mut self, x: &[f32]) -> Vec<Vec<Complex32>> {
        // reflect padding (torch.stft center=True)
        let half = N_FFT / 2;
        let n = x.len();
        let get = |i: isize| -> f32 {
            let mut j = i - half as isize;
            if j < 0 {
                j = -j;
            }
            if j >= n as isize {
                j = 2 * (n as isize - 1) - j;
            }
            x[j as usize]
        };
        let fft = self.planner.plan_fft_forward(N_FFT);
        let mut inp = fft.make_input_vec();
        let mut out = fft.make_output_vec();
        let mut frames = Vec::with_capacity(DIM_T);
        for t in 0..DIM_T {
            for k in 0..N_FFT {
                inp[k] = get((t * HOP + k) as isize) * self.window[k];
            }
            fft.process(&mut inp, &mut out).expect("fft");
            frames.push(out.clone());
        }
        frames
    }

    fn istft(&mut self, frames: &[Vec<Complex32>]) -> Vec<f32> {
        let ifft = self.planner.plan_fft_inverse(N_FFT);
        let len = N_FFT + HOP * (DIM_T - 1);
        let mut acc = vec![0f32; len];
        let mut wsum = vec![0f32; len];
        let mut buf = ifft.make_output_vec();
        for (t, fr) in frames.iter().enumerate() {
            let mut spec = fr.clone();
            spec[0].im = 0.0;
            spec[BINS - 1].im = 0.0;
            ifft.process(&mut spec, &mut buf).expect("ifft");
            for k in 0..N_FFT {
                let w = self.window[k];
                acc[t * HOP + k] += buf[k] / N_FFT as f32 * w;
                wsum[t * HOP + k] += w * w;
            }
        }
        (0..CHUNK)
            .map(|i| {
                let j = i + N_FFT / 2;
                if wsum[j] > 1e-8 { acc[j] / wsum[j] } else { 0.0 }
            })
            .collect()
    }

    /// `left`, `right` — 44.1 kHz stereo. Qaytaradi: vokal (L, R). Fon = aralashma - vokal.
    pub fn vocals(&mut self, left: &[f32], right: &[f32], mut progress: impl FnMut(f32)) -> Result<(Vec<f32>, Vec<f32>)> {
        let n = left.len();
        let pad = GEN - n % GEN;
        let total = TRIM + n + pad + TRIM;
        let padded = |x: &[f32]| {
            let mut v = vec![0f32; total];
            v[TRIM..TRIM + n].copy_from_slice(x);
            v
        };
        let (pl, pr) = (padded(left), padded(right));
        let mut out_l = Vec::with_capacity(n + pad);
        let mut out_r = Vec::with_capacity(n + pad);
        let steps = (n + pad) / GEN;
        for (si, i) in (0..n + pad).step_by(GEN).enumerate() {
            let sl = self.stft(&pl[i..i + CHUNK]);
            let sr = self.stft(&pr[i..i + CHUNK]);
            let mut input = vec![0f32; 4 * DIM_F * DIM_T];
            for (c, spec) in [&sl, &sr].into_iter().enumerate() {
                for t in 0..DIM_T {
                    for f in 0..DIM_F {
                        input[((2 * c) * DIM_F + f) * DIM_T + t] = spec[t][f].re;
                        input[((2 * c + 1) * DIM_F + f) * DIM_T + t] = spec[t][f].im;
                    }
                }
            }
            let tensor = Tensor::from_array(([1usize, 4, DIM_F, DIM_T], input)).map_err(|e| anyhow!("{e}"))?;
            let outputs = self.session.run(ort::inputs![tensor]).map_err(|e| anyhow!("{e}"))?;
            let (_, y) = outputs[0].try_extract_tensor::<f32>().map_err(|e| anyhow!("{e}"))?;
            let y = y.to_vec();
            drop(outputs);
            for (c, dst) in [&mut out_l, &mut out_r].into_iter().enumerate() {
                let frames: Vec<Vec<Complex32>> = (0..DIM_T)
                    .map(|t| {
                        let mut fr = vec![Complex32::new(0.0, 0.0); BINS];
                        for f in 0..DIM_F {
                            fr[f] = Complex32::new(
                                y[((2 * c) * DIM_F + f) * DIM_T + t],
                                y[((2 * c + 1) * DIM_F + f) * DIM_T + t],
                            );
                        }
                        fr
                    })
                    .collect();
                let wav = self.istft(&frames);
                dst.extend(wav[TRIM..CHUNK - TRIM].iter().map(|v| v * COMPENSATE));
            }
            progress((si + 1) as f32 / steps as f32);
        }
        out_l.truncate(n);
        out_r.truncate(n);
        Ok((out_l, out_r))
    }
}
