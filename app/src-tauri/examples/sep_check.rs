// Sinov: cargo run --release --example sep_check -- <ort_lib> <model> <mix.wav> <out.wav>
use dublix_lib::{mixdown, separator::Separator};
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let mut r = hound::WavReader::open(&a[3]).unwrap();
    let s: Vec<f32> = r.samples::<i16>().map(|v| v.unwrap() as f32 / 32768.0).collect();
    let l: Vec<f32> = s.iter().step_by(2).copied().collect();
    let rr: Vec<f32> = s.iter().skip(1).step_by(2).copied().collect();
    let mut sep = Separator::new(a[1].as_ref(), a[2].as_ref()).unwrap();
    let t = std::time::Instant::now();
    let (vl, vr) = sep.vocals(&l, &rr, |_| {}).unwrap();
    eprintln!("sec {:.2}", t.elapsed().as_secs_f32());
    let spec = hound::WavSpec { channels: 2, sample_rate: 44100, bits_per_sample: 32, sample_format: hound::SampleFormat::Float };
    let mut w = hound::WavWriter::create(&a[4], spec).unwrap();
    for i in 0..vl.len() { w.write_sample(vl[i]).unwrap(); w.write_sample(vr[i]).unwrap(); }
    w.finalize().unwrap();
    let _ = mixdown::SAMPLE_RATE;
}
