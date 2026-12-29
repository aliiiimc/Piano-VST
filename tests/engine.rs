use std::sync::{Arc, OnceLock};
use tine73_engine::{bank::*, sounds::*, synth::Synth, Engine, Msg, Params, Patch, VOICES};
fn banks() -> &'static Vec<Arc<Bank>> {
    static B: OnceLock<Vec<Arc<Bank>>> = OnceLock::new();
    B.get_or_init(|| BANKS.iter().map(|b| Arc::new(load(&sounds_dir().join(b)).unwrap())).collect())
}
fn params(touch: f32, fixed: bool) -> Msg { Msg::Params(Params { volume: 0.7, touch, fixed }) }
fn engine(sr: f32, i: usize, p: Patch) -> Engine {
    let mut e = Engine::new(sr);
    for (k, b) in banks().iter().enumerate() { e.handle(Msg::Bank(k, b.clone())); }
    e.handle(params(0.0, false));
    e.handle(Msg::Sound(i, p));
    e
}
fn dry(sr: f32, i: usize) -> Engine { engine(sr, i, Patch::NEUTRAL) }
fn run(e: &mut Engine, s: f32, sr: f32) -> Vec<f32> { let mut b = vec![0.0; (s * sr) as usize * 2]; e.render(&mut b); b }
fn peak(b: &[f32]) -> f32 { b.iter().fold(0.0, |a, x| a.max(x.abs())) }
fn rms(b: &[f32]) -> f32 { (b.iter().map(|x| x * x).sum::<f32>() / b.len() as f32).sqrt() }
fn mono(i: usize) -> bool { matches!(SOUNDS[i].source, Source::Synth(s) if s.mono()) }
/// Répartit un contrôle sur tous les sons entre plusieurs fils.
fn all(f: impl Fn(usize) + Sync) {
    let next = std::sync::atomic::AtomicUsize::new(0);
    std::thread::scope(|s| for _ in 0..4 { s.spawn(|| loop { let i = next.fetch_add(1, std::sync::atomic::Ordering::Relaxed); if i >= SOUNDS.len() { break; } f(i); }); });
}
/// Énergie à la fréquence f (Goertzel, fenêtre de Hann).
fn power(b: &[f32], f: f32, sr: f32) -> f64 {
    let n = b.len() / 2;
    let (mut re, mut im) = (0f64, 0f64);
    for i in 0..n {
        let w = 0.5 - 0.5 * (std::f64::consts::TAU * i as f64 / n as f64).cos();
        let a = std::f64::consts::TAU * f as f64 * i as f64 / sr as f64;
        let x = (b[i * 2] + b[i * 2 + 1]) as f64 * w;
        re += x * a.cos(); im += x * a.sin();
    }
    re * re + im * im
}
#[test] fn catalogue_is_consistent() {
    for (i, s) in SOUNDS.iter().enumerate() {
        assert_eq!(find(s.id), Some(i), "identifiant en double : {}", s.id);
        assert!(s.family < FAMILIES.len() && s.patch == s.patch.sane(), "{}", s.id);
    }
    for f in 0..FAMILIES.len() { assert!(SOUNDS.iter().any(|s| s.family == f)); }
}
#[test] fn every_key_and_velocity_mapped() {
    for b in banks() { for n in 0..=127 { for v in 1..=127 { assert!(b.find(n, v).is_some(), "{} {n} {v}", b.name); } } }
}
#[test] fn every_key_of_every_sound_is_heard() {
    let sr = 44100.0;
    all(|i| for n in 28..=100u8 { for v in [15, 64, 127] {
        let mut e = engine(sr, i, SOUNDS[i].patch);
        e.handle(Msg::On(n, v));
        let b = run(&mut e, 0.3, sr);
        assert!(b.iter().all(|x| x.is_finite()) && peak(&b) > 0.0005, "{} note {n} force {v} : {}", SOUNDS[i].id, peak(&b));
        assert!(peak(&b) <= 1.0);
    } });
}
#[test] fn every_sound_in_tune() {
    let sr = 44100.0;
    all(|i| for n in (40..=84u8).step_by(4) {
        let mut e = dry(sr, i);
        e.handle(Msg::On(n, 90)); run(&mut e, 0.1, sr);
        let b = run(&mut e, 0.5, sr);
        let c: i32 = (-40..=40).step_by(4).map(|c| (power(&b, 440.0 * 2f32.powf((n as f32 - 69.0) / 12.0 + c as f32 / 1200.0), sr), c)).max_by(|a, b| a.0.total_cmp(&b.0)).unwrap().1;
        assert!(c.abs() <= 20, "{} note {n} : {c} cents", SOUNDS[i].id);
    });
}
#[test] fn louder_with_velocity() {
    all(|i| {
        let r: Vec<f32> = [20, 50, 80, 110, 127].iter().map(|v| { let mut e = dry(48000.0, i); e.handle(Msg::On(60, *v)); rms(&run(&mut e, 0.5, 48000.0)) }).collect();
        for w in r.windows(2) { assert!(w[1] >= w[0] * 0.98, "{} {r:?}", SOUNDS[i].id); }
    });
}
#[test] fn sounds_are_balanced() {
    all(|i| {
        let mut e = engine(48000.0, i, SOUNDS[i].patch);
        for n in if mono(i) { &[48u8][..] } else { &[48, 60, 64, 67] } { e.handle(Msg::On(*n, 100)); }
        let db = 20.0 * rms(&run(&mut e, 1.5, 48000.0)).log10();
        assert!((-22.0..=-15.0).contains(&db), "{} : {db:.1} dB", SOUNDS[i].id);
    });
}
#[test] fn release_and_pedal() {
    let sr = 48000.0;
    all(|i| {
        let mut e = dry(sr, i);
        e.handle(Msg::Pedal(true)); e.handle(Msg::On(60, 100)); run(&mut e, 0.2, sr);
        e.handle(Msg::Off(60)); run(&mut e, 0.5, sr); assert_eq!(e.active_voices(), 1, "{} pédale", SOUNDS[i].id);
        e.handle(Msg::Pedal(false)); run(&mut e, 8.0, sr); assert_eq!(e.active_voices(), 0, "{} relâchement", SOUNDS[i].id);
        e.handle(Msg::On(60, 100)); e.handle(Msg::On(60, 0)); run(&mut e, 8.0, sr); assert_eq!(e.active_voices(), 0, "{} bloquée", SOUNDS[i].id);
    });
}
#[test] fn instant_tap_is_audible_and_stops() {
    let sr = 44100.0;
    all(|i| for n in [36, 60, 84] {
        let mut e = dry(sr, i);
        e.handle(Msg::On(n, 40)); e.handle(Msg::Off(n));
        assert!(peak(&run(&mut e, 0.1, sr)) > 0.002, "{} note {n}", SOUNDS[i].id);
        run(&mut e, 8.0, sr); assert_eq!(e.active_voices(), 0);
    });
}
#[test] fn sound_starts_at_once() {
    // Du signal dans les 12 ms, sauf pour les sons à attaque volontairement lente.
    all(|i| if !matches!(SOUNDS[i].source, Source::Synth(Synth::Sub(s)) if s.amp.0 > 0.05) {
        let mut e = dry(48000.0, i); e.handle(Msg::On(60, 100));
        let b = run(&mut e, 0.5, 48000.0);
        let first = b.iter().position(|x| x.abs() > peak(&b) * 0.05).unwrap() / 2;
        assert!(first < 576, "{} : {:.1} ms", SOUNDS[i].id, first as f32 / 48.0);
    });
}
#[test] fn held_notes_end_or_sustain_without_click() {
    let sr = 44100.0;
    for b in 0..BANKS.len() {
        let i = SOUNDS.iter().position(|s| s.source == Source::Bank(b)).unwrap();
        let mut e = dry(sr, i); e.handle(Msg::On(60, 110));
        let x = run(&mut e, 12.0, sr);
        // Une attaque mise à part, aucun saut brutal d'un échantillon à l'autre.
        let l: Vec<f32> = x.chunks_exact(2).skip(4410).map(|c| c[0]).collect();
        let top = l.windows(2).map(|w| (w[1] - w[0]).abs()).fold(0.0, f32::max);
        let early = l[..22050].windows(2).map(|w| (w[1] - w[0]).abs()).fold(0.0, f32::max);
        assert!(top <= early * 1.25, "{} : saut {top} contre {early}", BANKS[b]);
        if banks()[b].zones.iter().any(|z| z.repeat.is_some()) { assert!(rms(&x[(2.0 * sr) as usize * 2..(2.5 * sr) as usize * 2]) > 0.001, "{} s'arrête trop tôt", BANKS[b]); }
    }
}
#[test] fn changing_sound_never_clicks() {
    let sr = 48000.0;
    for (a, b) in [("hugo", "orguerock"), ("nappe", "lofi"), ("ambient", "acide"), ("cordes", "queue")] {
        let (a, b) = (find(a).unwrap(), find(b).unwrap());
        let mut e = engine(sr, a, SOUNDS[a].patch);
        e.handle(Msg::On(48, 90)); let x = run(&mut e, 1.0, sr);
        let jump = |x: &[f32]| x.chunks_exact(2).map(|c| c[0]).collect::<Vec<_>>().windows(2).map(|w| (w[1] - w[0]).abs()).fold(0.0, f32::max);
        e.handle(Msg::Sound(b, SOUNDS[b].patch));
        assert_eq!(e.active_voices(), 1); // la note tenue continue
        let y = run(&mut e, 0.3, sr);
        assert!(jump(&y) < jump(&x) * 3.0 + 0.02, "{} -> {} : {} contre {}", SOUNDS[a].id, SOUNDS[b].id, jump(&y), jump(&x));
    }
}
#[test] fn mono_returns_to_held_key() {
    let i = find("lead").unwrap(); let sr = 48000.0;
    let mut e = dry(sr, i);
    e.handle(Msg::On(60, 100)); run(&mut e, 0.3, sr); e.handle(Msg::On(67, 100)); run(&mut e, 0.3, sr);
    assert_eq!(e.active_voices(), 1);
    e.handle(Msg::Off(67)); run(&mut e, 0.4, sr);
    let b = run(&mut e, 0.4, sr);
    let f = |n: f32| (-2..=2).map(|c| power(&b, 440.0 * 2f32.powf((n - 69.0) / 12.0 + c as f32 / 120.0), sr)).fold(0.0, f64::max);
    assert!(f(60.0) > 5.0 * f(67.0));
    e.handle(Msg::Off(60)); run(&mut e, 3.0, sr); assert_eq!(e.active_voices(), 0);
}
#[test] fn flood_is_bounded_and_fast_enough() {
    let sr = 48000.0;
    // Tous les effets à fond et 64 notes, sur le son le plus lourd de chaque sorte.
    let mut full = Patch::NEUTRAL; for v in full.values() { *v = 1.0; }
    for id in ["queue", "cloches", "orguerock", "cordes", "clavinet"] {
        let mut e = engine(sr, find(id).unwrap(), full);
        e.handle(Msg::Pedal(true));
        for k in 0..400u32 { e.handle(Msg::On(28 + (k * 7 % 73) as u8, 127)); }
        assert_eq!(e.active_voices(), VOICES);
        let t = std::time::Instant::now();
        let b = run(&mut e, 2.0, sr);
        let load = t.elapsed().as_secs_f32() / 2.0;
        println!("{id} charge {:.1} %", load * 100.0);
        assert!(b.iter().all(|x| x.is_finite()) && peak(&b) <= 1.0);
        if !cfg!(debug_assertions) { assert!(load < 0.4, "{id} {load}"); }
        e.handle(Msg::Panic); run(&mut e, 0.5, sr); assert_eq!(e.active_voices(), 0);
    }
}
#[test] fn effects_fade_to_silence() {
    let sr = 48000.0;
    all(|i| {
        let mut e = engine(sr, i, SOUNDS[i].patch);
        e.handle(Msg::On(60, 110)); run(&mut e, 0.5, sr); e.handle(Msg::Panic);
        run(&mut e, 20.0, sr);
        assert!(peak(&run(&mut e, 0.5, sr)) < 0.0005, "{} ne se tait pas", SOUNDS[i].id);
    });
}
#[test] fn every_sample_rate() {
    for sr in [22050.0, 44100.0, 88200.0, 96000.0, 192000.0] { for id in ["clavinet", "orguerock", "acide", "lofi"] {
        let i = find(id).unwrap(); let mut e = engine(sr, i, SOUNDS[i].patch);
        for n in [28, 60, 100] { e.handle(Msg::On(n, 127)); }
        let b = run(&mut e, 0.5, sr); assert!(b.iter().all(|x| x.is_finite()) && peak(&b) > 0.01 && peak(&b) <= 1.0, "{id} {sr}");
    } }
}
#[test] fn touch_makes_soft_playing_louder() {
    let p = |touch, fixed| Params { volume: 0.7, touch, fixed };
    for v in 1..=127 { assert_eq!(p(0.0, false).velocity(v), v); assert_eq!(p(0.3, true).velocity(v), 100); }
    for t in [0.0, 0.5, 1.0] { let q = p(t, false); assert_eq!(q.velocity(127), 127); for v in 1..127 { assert!(q.velocity(v) <= q.velocity(v + 1)); } }
    let level = |t, f, v| { let mut e = dry(44100.0, 1); e.handle(params(t, f)); e.handle(Msg::On(60, v)); rms(&run(&mut e, 0.5, 44100.0)) };
    assert!(level(0.5, false, 30) > 2.0 * level(0.0, false, 30));
    assert!((level(0.0, true, 10) - level(0.0, true, 120)).abs() < 1e-6);
}
