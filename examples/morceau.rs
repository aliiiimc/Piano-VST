//! Joue un court morceau original avec un son de Tine73 et l'écrit en WAV. Usage : morceau <son> <fichier.wav>
use std::sync::Arc;
use tine73_engine::{bank, sounds::*, Engine, Msg, Params};
const SR: f32 = 48000.0;
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let i = find(&a[1]).expect("son inconnu");
    let mut e = Engine::new(SR);
    if let Source::Bank(b) = SOUNDS[i].source { e.handle(Msg::Bank(b, Arc::new(bank::load(&bank::sounds_dir().join(BANKS[b])).unwrap()))); }
    e.handle(Msg::Params(Params { volume: 0.85, touch: 0.15, fixed: false }));
    e.handle(Msg::Sound(i, SOUNDS[i].patch));
    let mut ev: Vec<(f32, u8, u8)> = vec![]; // temps en noires, note (200 = pédale), force
    let mut k = 0u32;
    let mut note = |ev: &mut Vec<(f32, u8, u8)>, t: f32, n: u8, d: f32, v: u8| {
        k = k.wrapping_mul(1103515245).wrapping_add(12345);
        let h = (k >> 16) % 100; // petites irrégularités, comme une main
        ev.push((t + h as f32 * 0.0002, n, v + (h % 9) as u8)); ev.push((t + d, n, 0));
    };
    let (db, c7, fm, ebm, ab): (&[u8], &[u8], &[u8], &[u8], &[u8]) = (&[37, 53, 56, 60, 63], &[36, 52, 58, 63, 68], &[41, 56, 60, 63, 67], &[39, 54, 58, 61, 65], &[32, 54, 58, 60, 65]);
    let mut chord = |ev: &mut Vec<(f32, u8, u8)>, t: f32, len: f32, c: &[u8]| {
        ev.push((t - 0.02, 200, 0)); ev.push((t + 0.06, 200, 127));
        note(ev, t, c[0], len * 0.9, 66);
        for (j, n) in c[1..].iter().enumerate() { note(ev, t + 0.03 + j as f32 * 0.025, *n, len * 0.55, 50); }
        if len > 3.0 { note(ev, t + 1.67, c[0] + 12, 0.3, 46); for n in &c[2..] { note(ev, t + 2.67, *n, 0.5, 40); } note(ev, t + 3.67, c[0] + 7, 0.3, 44); }
    };
    for r in 0..3 {
        let t = r as f32 * 16.0;
        chord(&mut ev, t, 4.0, db); chord(&mut ev, t + 4.0, 4.0, c7); chord(&mut ev, t + 8.0, 4.0, fm); chord(&mut ev, t + 12.0, 2.0, ebm); chord(&mut ev, t + 14.0, 2.0, ab);
    }
    chord(&mut ev, 48.0, 4.0, db); chord(&mut ev, 52.0, 2.0, c7);
    ev.push((53.98, 200, 0)); ev.push((54.06, 200, 127));
    for (j, n) in [29u8, 41, 56, 60, 63, 67, 70, 75, 79].iter().enumerate() { note(&mut ev, 54.0 + j as f32 * 0.14, *n, 7.0, 58 - j as u8 * 2); }
    // Mélodie : (temps, note, durée, force)
    let m1 = [(0.67, 72, 0.3, 70), (1.0, 75, 0.6, 80), (1.67, 77, 0.3, 74), (2.0, 80, 1.3, 86), (3.67, 79, 0.3, 66), (4.0, 75, 1.0, 78), (5.67, 72, 0.3, 66), (6.0, 70, 0.6, 72), (6.67, 68, 1.0, 70),
        (8.67, 67, 0.3, 64), (9.0, 68, 0.6, 72), (9.67, 72, 0.3, 74), (10.0, 75, 1.6, 82), (12.0, 77, 0.6, 80), (12.67, 73, 0.3, 68), (13.0, 70, 0.9, 72), (14.67, 72, 0.3, 66), (15.0, 70, 0.6, 68), (15.67, 68, 0.3, 64)];
    let m2 = [(0.0, 80, 0.6, 84), (0.67, 79, 0.3, 72), (1.0, 75, 0.6, 76), (1.67, 77, 1.2, 84), (3.0, 75, 0.3, 68), (3.33, 77, 0.3, 74), (3.67, 80, 0.3, 80), (4.0, 82, 1.0, 92), (5.0, 80, 0.6, 80), (5.67, 75, 0.9, 74), (7.0, 72, 0.6, 68), (7.67, 70, 0.3, 64),
        (8.0, 72, 1.5, 78), (9.67, 75, 0.3, 72), (10.0, 79, 0.6, 82), (10.67, 77, 0.3, 74), (11.0, 75, 0.8, 72), (12.0, 73, 0.6, 74), (12.67, 77, 0.3, 76), (13.0, 80, 0.9, 82), (14.0, 77, 0.6, 74), (14.67, 75, 0.3, 68), (15.0, 72, 0.9, 66)];
    for (t, n, d, v) in m1 { note(&mut ev, 16.0 + t, n, d, v); }
    for (t, n, d, v) in m2 { note(&mut ev, 32.0 + t, n, d, v); }
    for (t, n, d, v) in [(48.67, 72, 0.3, 66), (49.0, 75, 0.6, 72), (49.67, 80, 1.6, 78), (52.0, 75, 0.9, 66), (53.0, 72, 0.9, 60)] { note(&mut ev, t, n, d, v); }
    ev.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.2.cmp(&b.2)));
    let at = |t: f32| ((t.max(0.0) * 60.0 / 76.0 + 0.1) * SR) as usize;
    let mut out = vec![0.0f32; (at(63.0) + SR as usize * 2) * 2];
    let mut p = 0;
    for (t, n, v) in ev {
        let q = at(t); if q > p { e.render(&mut out[p * 2..q * 2]); p = q; }
        e.handle(match n { 200 => Msg::Pedal(v > 0), _ if v > 0 => Msg::On(n, v), _ => Msg::Off(n) });
    }
    e.render(&mut out[p * 2..]);
    let f = out.len() / 2;
    let pk = out.iter().fold(0f32, |a, x| a.max(x.abs()));
    for (i, x) in out.iter_mut().enumerate() { *x *= 0.8 / pk * (((f - i / 2) as f32) / (SR * 2.5)).min(1.0); }
    let n = out.len() as u32 * 2;
    let mut b = b"RIFF".to_vec();
    b.extend((36 + n).to_le_bytes()); b.extend(b"WAVEfmt "); b.extend(16u32.to_le_bytes()); b.extend([1, 0, 2, 0]); b.extend((SR as u32).to_le_bytes()); b.extend((SR as u32 * 4).to_le_bytes()); b.extend([4, 0, 16, 0]); b.extend(b"data"); b.extend(n.to_le_bytes());
    for x in &out { b.extend(((x * 32767.0) as i16).to_le_bytes()); }
    std::fs::write(&a[2], b).unwrap();
    println!("{:.0} s, crête d'origine {pk:.2}", f as f32 / SR);
}
