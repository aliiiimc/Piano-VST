//! Mesure chaque son : niveau, justesse, crête et charge du processeur.
use std::{path::Path, sync::Arc, time::Instant};
use tine73_engine::{bank, sounds::*, synth::Synth, Engine, Msg, Params, Patch};
const SR: f32 = 48000.0;
fn run(e: &mut Engine, s: f32) -> Vec<f32> { let mut b = vec![0.0; (s * SR) as usize * 2]; e.render(&mut b); b }
fn db(b: &[f32]) -> f32 { 10.0 * (b.iter().map(|x| x * x).sum::<f32>() / b.len() as f32 + 1e-12).log10() }
fn cents(b: &[f32], n: u8) -> f32 {
    let m: Vec<f64> = b.chunks_exact(2).map(|c| (c[0] + c[1]) as f64).collect();
    let pw = |c: f64| { let w = std::f64::consts::TAU * 440.0 * 2f64.powf((n as f64 - 69.0) / 12.0 + c / 1200.0) / SR as f64; let (mut r, mut i) = (0.0, 0.0);
        for (k, x) in m.iter().enumerate() { let h = 0.5 - 0.5 * (std::f64::consts::TAU * k as f64 / m.len() as f64).cos(); r += x * h * (w * k as f64).cos(); i += x * h * (w * k as f64).sin(); } r * r + i * i };
    (-60..=60).step_by(2).max_by(|a, b| pw(*a as f64).total_cmp(&pw(*b as f64))).unwrap() as f32
}
fn main() {
    let banks: Vec<_> = BANKS.iter().map(|b| { let t = Instant::now(); let k = Arc::new(bank::load(Path::new("assets").join(b).as_path()).unwrap()); println!("banque {b} {:.0} ms, {:.0} Mo", t.elapsed().as_secs_f32() * 1e3, k.zones.iter().map(|z| z.data.len() * 2).sum::<usize>() as f32 / 1e6); k }).collect();
    let only = std::env::args().nth(1);
    for (i, s) in SOUNDS.iter().enumerate().filter(|s| only.as_ref().map_or(true, |o| o == s.1.id)) {
        let new = |p: Patch| { let mut e = Engine::new(SR); for (k, b) in banks.iter().enumerate() { e.handle(Msg::Bank(k, b.clone())); }
            e.handle(Msg::Params(Params { volume: 0.7, touch: 0.0, fixed: false })); e.handle(Msg::Sound(i, p)); run(&mut e, 0.05); e };
        let mono = matches!(s.source, Source::Synth(Synth::Sub(d)) if d.mono);
        let level = |v: u8| { let mut e = new(s.patch); for n in if mono { vec![48u8] } else { vec![48, 60, 64, 67] } { e.handle(Msg::On(n, v)); } let b = run(&mut e, 1.5); (db(&b), b.iter().fold(0f32, |a, x| a.max(x.abs()))) };
        let one: Vec<String> = [36u8, 48, 60, 72, 84, 96].iter().map(|n| { let mut e = new(s.patch); e.handle(Msg::On(*n, 90)); format!("{:.0}", db(&run(&mut e, 0.6))) }).collect();
        let tune: Vec<String> = [40u8, 52, 64, 76, 88].iter().map(|n| { let mut e = new(Patch::NEUTRAL); e.handle(Msg::On(*n, 90)); run(&mut e, 0.1); format!("{:.0}", cents(&run(&mut e, 0.5), *n)) }).collect();
        let mut e = new(s.patch); for k in 0..64 { e.handle(Msg::On(30 + k, 100)); }
        let t = Instant::now(); run(&mut e, 2.0); let load = t.elapsed().as_secs_f32() / 2.0;
        let (a, b) = (level(100), level(40));
        println!("{:10} v100 {:6.1} dB crête {:.2} | v40 {:6.1} | par note {} | cents {} | charge 64 notes {:.1} %", s.id, a.0, a.1, b.0, one.join(" "), tune.join(" "), load * 100.0);
    }
}
