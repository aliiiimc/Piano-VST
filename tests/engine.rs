use std::sync::{Arc, OnceLock};
use tine73_engine::{bank::*, Engine, Msg, Params, VOICES};
fn banks() -> Vec<Arc<Bank>> {
    static B: OnceLock<Vec<Arc<Bank>>> = OnceLock::new();
    B.get_or_init(|| load_all().unwrap().into_iter().map(Arc::new).collect()).clone()
}
fn dry(sr: f32, p: usize) -> Engine {
    let mut e = Engine::new(banks(), sr);
    e.handle(Msg::Piano(p));
    e.handle(Msg::Params(Params { volume: 0.7, trem_depth: 0.0, trem_rate: 0.0, reverb: 0.0, touch: 0.0, fixed: false }));
    e
}
fn run(e: &mut Engine, s: f32, sr: f32) -> Vec<f32> { let mut b = vec![0.0; (s * sr) as usize * 2]; e.render(&mut b); b }
fn peak(b: &[f32]) -> f32 { b.iter().fold(0.0, |a, x| a.max(x.abs())) }
fn rms(b: &[f32]) -> f32 { (b.iter().map(|x| x * x).sum::<f32>() / b.len() as f32).sqrt() }
/// Énergie à la fréquence f (Goertzel, fenêtre de Hann).
fn power(b: &[f32], f: f32, sr: f32) -> f64 {
    let n = b.len() / 2;
    let (mut re, mut im) = (0f64, 0f64);
    for i in 0..n {
        let w = 0.5 - 0.5 * (std::f64::consts::TAU * i as f64 / n as f64).cos();
        let a = std::f64::consts::TAU * f as f64 * i as f64 / sr as f64;
        re += b[i * 2] as f64 * w * a.cos(); im += b[i * 2] as f64 * w * a.sin();
    }
    re * re + im * im
}
#[test] fn every_key_and_velocity_mapped() {
    for b in banks() { for n in 0..=127 { for v in 1..=127 { assert!(b.find(n, v).is_some(), "{} {n} {v}", b.name); } } }
}
#[test] fn every_key_sounds_and_in_tune() {
    let sr = 48000.0;
    for p in 0..2 { for n in 28..=100u8 {
        let mut e = dry(sr, p);
        e.handle(Msg::On(n, 100));
        run(&mut e, 0.2, sr);
        let b = run(&mut e, 0.8, sr);
        assert!(rms(&b) > 0.001, "piano {p} note {n} muette");
        let f = 440.0 * 2f32.powf((n as f32 - 69.0) / 12.0);
        // Cherche le pic autour de la fondamentale ou, dans le grave, de l'octave.
        let best = [1.0f32, 2.0].iter().flat_map(|h| (-60i32..=60).step_by(5).map(move |c| (*h, c)))
            .map(|(h, c)| (power(&b, f * h * 2f32.powf(c as f32 / 1200.0), sr), c)).max_by(|a, b| a.0.total_cmp(&b.0)).unwrap();
        assert!(best.1.abs() <= 20, "piano {p} note {n} : {} cents", best.1);
    } }
}
#[test] fn louder_with_velocity_and_balanced_pianos() {
    let mut lv = [0.0; 2];
    for p in 0..2 {
        let mut last = 0.0;
        for v in [20, 50, 80, 110, 127] {
            let mut e = dry(44100.0, p);
            for n in [48, 60, 64, 67, 72] { e.handle(Msg::On(n, v)); }
            let r = rms(&run(&mut e, 1.0, 44100.0));
            println!("piano {p} vel {v} rms {r:.4}");
            assert!(r > last); last = r;
            if v == 80 { lv[p] = r; }
        }
    }
    let db = 20.0 * (lv[0] / lv[1]).log10();
    println!("écart {db:.1} dB"); assert!(db.abs() < 3.0);
}
#[test] fn release_and_pedal() {
    let sr = 44100.0;
    let mut e = dry(sr, 0);
    e.handle(Msg::Pedal(true)); e.handle(Msg::On(60, 100)); run(&mut e, 0.2, sr);
    e.handle(Msg::Off(60)); run(&mut e, 1.0, sr); assert_eq!(e.active_voices(), 1);
    e.handle(Msg::Pedal(false)); run(&mut e, 1.0, sr); assert_eq!(e.active_voices(), 0);
    e.handle(Msg::On(60, 100)); e.handle(Msg::On(60, 0)); run(&mut e, 1.0, sr); assert_eq!(e.active_voices(), 0);
}
#[test] fn flood_is_bounded_and_fast_enough() {
    let sr = 48000.0;
    let mut e = Engine::new(banks(), sr);
    e.handle(Msg::Params(Params { volume: 1.0, trem_depth: 1.0, trem_rate: 1.0, reverb: 1.0, ..Default::default() }));
    e.handle(Msg::Pedal(true));
    for n in 28..=100 { e.handle(Msg::On(n, 127)); }
    assert_eq!(e.active_voices(), VOICES);
    let t = std::time::Instant::now();
    let b = run(&mut e, 2.0, sr);
    let load = t.elapsed().as_secs_f32() / 2.0;
    println!("charge avec 64 voix : {:.1} %", load * 100.0);
    assert!(b.iter().all(|x| x.is_finite()) && peak(&b) <= 1.0);
    if !cfg!(debug_assertions) { assert!(load < 0.3); }
}
#[test] fn held_note_ends_without_click() {
    let sr = 44100.0;
    let mut e = dry(sr, 0);
    e.handle(Msg::On(91, 127));
    let b = run(&mut e, 8.0, sr);
    assert_eq!(e.active_voices(), 0);
    let l: Vec<f32> = b.iter().step_by(2).cloned().collect();
    let end = l.iter().rposition(|x| *x != 0.0).unwrap();
    assert!(l[end - 50..=end].iter().all(|x| x.abs() < 0.001));
}
#[test] fn touch_makes_soft_playing_louder() {
    let p = |touch, fixed| Params { touch, fixed, ..Default::default() };
    for v in 1..=127 { assert_eq!(p(0.0, false).velocity(v), v); assert_eq!(p(0.3, true).velocity(v), 100); }
    for t in [0.0, 0.5, 1.0] { let q = p(t, false); assert_eq!(q.velocity(127), 127); for v in 1..127 { assert!(q.velocity(v) <= q.velocity(v + 1)); } }
    println!("frappe 30 -> {} / {} / {}", p(0.0, false).velocity(30), p(0.5, false).velocity(30), p(1.0, false).velocity(30));
    let level = |q: Params, v| { let mut e = Engine::new(banks(), 44100.0); e.handle(Msg::Params(q)); e.handle(Msg::On(60, v)); rms(&run(&mut e, 0.5, 44100.0)) };
    assert!(level(p(0.5, false), 30) > 2.0 * level(p(0.0, false), 30));
    assert!((level(p(0.0, true), 10) - level(p(0.0, true), 120)).abs() < 1e-6);
}
#[test] fn instant_tap_is_audible_and_stops() {
    let sr = 44100.0;
    for p in 0..2 { for n in [5, 28, 60, 100, 120] {
        let mut e = dry(sr, p);
        e.handle(Msg::On(n, 100)); e.handle(Msg::Off(n));
        let b = run(&mut e, 0.09, sr);
        assert!(peak(&b) > 0.005, "piano {p} note {n} : {}", peak(&b));
        run(&mut e, 1.5, sr); assert_eq!(e.active_voices(), 0);
    } }
}
