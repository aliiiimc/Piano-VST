//! Charge de calcul, mesurée seule : cargo lance chaque fichier de tests séparément, donc sans concurrence pour le processeur.
use std::sync::Arc;
use tine73_engine::{bank::*, sounds::*, Engine, Msg, Params, Patch, VOICES};
fn engine(sr: f32, i: usize, p: Patch) -> Engine {
    let mut e = Engine::new(sr);
    if let Source::Bank(b) = SOUNDS[i].source { e.handle(Msg::Bank(b, Arc::new(load(&sounds_dir().join(BANKS[b])).unwrap()))); }
    e.handle(Msg::Params(Params { volume: 0.7, touch: 0.0, fixed: false }));
    e.handle(Msg::Sound(i, p));
    e
}
fn run(e: &mut Engine, s: f32, sr: f32) -> Vec<f32> { let mut b = vec![0.0; (s * sr) as usize * 2]; e.render(&mut b); b }
fn peak(b: &[f32]) -> f32 { b.iter().fold(0.0, |a, x| a.max(x.abs())) }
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
