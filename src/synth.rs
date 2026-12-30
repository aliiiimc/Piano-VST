//! Sons calculés : synthé soustractif, FM, orgue à tirettes et corde pincée (Clavinet).
use crate::fx::{sin1, svf_g, Svf};

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Wave { Saw, Pulse(f32), Tri }

/// Oscillateur : forme, décalage en demi-tons, niveau, position stéréo (-1 à 1).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Osc { pub wave: Wave, pub semi: f32, pub level: f32, pub pan: f32 }
pub const OFF: Osc = Osc { wave: Wave::Tri, semi: 0.0, level: 0.0, pan: 0.0 };

/// Enveloppe : attaque, déclin, maintien, relâchement (secondes, sauf le maintien).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Adsr(pub f32, pub f32, pub f32, pub f32);

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Sub {
    pub osc: [Osc; 5], pub noise: f32,
    /// Coupure de base (Hz, au Do central), suivi du clavier, ouverture par l'enveloppe et par la force (octaves), résonance 0 à 1.
    pub cut: f32, pub track: f32, pub env: f32, pub vel: f32, pub reso: f32,
    pub amp: Adsr, pub filt: Adsr, pub vib: f32, pub mono: bool, pub glide: f32,
}
/// Paire FM : porteuse, modulante, niveau, indice, effet de la force, déclins (s), indice restant, position.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pair { pub c: f32, pub m: f32, pub cents: f32, pub level: f32, pub idx: f32, pub vel: f32, pub dc: f32, pub dm: f32, pub rest: f32, pub pan: f32 }

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Synth {
    Sub(Sub),
    Fm { p: [Pair; 4], rel: f32 },
    Organ { bars: [f32; 9], perc: f32, third: bool, click: f32 },
    /// Position de frappe et du micro (fraction de corde), durée (s), brillance 0 à 1.
    Clav { pluck: f32, pickup: f32, t60: f32, bright: f32 },
}
impl Synth {
    pub fn mono(&self) -> bool { matches!(self, Synth::Sub(s) if s.mono) }
}
const RATIO: [f32; 9] = [0.5, 1.5, 1.0, 2.0, 3.0, 4.0, 5.0, 6.0, 8.0];

#[derive(Clone, Copy, Default)]
struct Env { v: f32, peak: bool }
impl Env {
    #[inline]
    fn run(&mut self, a: Adsr, rel: bool, sr: f32) -> f32 {
        if rel { self.v *= 1.0 - 1.0 / (a.3 * 0.3 * sr).max(1.0); }
        else if !self.peak { self.v += 1.0 / (a.0 * sr).max(1.0); if self.v >= 1.0 { self.v = 1.0; self.peak = true; } }
        else { self.v += (a.2 - self.v) / (a.1 * 0.35 * sr).max(1.0); }
        self.v
    }
}

#[derive(Clone, Copy)]
pub struct State {
    ph: [f32; 9], amp: Env, filt: Env, f: [[Svf; 2]; 2], t: f32, vel: f32, note: f32, pub glide: f32,
    w: usize, z: f32, ap: (f32, f32), dc: (f32, f32), seed: u32, lfo: f32, level: f32,
}
pub const IDLE: State = State {
    ph: [0.0; 9], amp: Env { v: 0.0, peak: false }, filt: Env { v: 0.0, peak: false }, f: [[Svf::ZERO; 2]; 2], t: 0.0, vel: 0.0, note: 60.0, glide: 0.0,
    w: 0, z: 0.0, ap: (0.0, 0.0), dc: (0.0, 0.0), seed: 1, lfo: 0.0, level: 0.0,
};

fn hz(n: f32) -> f32 { 440.0 * 2f32.powf((n - 69.0) / 12.0) }
/// Correction anti-repliement d'un saut.
#[inline]
fn blep(t: f32, dt: f32) -> f32 {
    if t < dt { let x = t / dt; x + x - x * x - 1.0 } else if t > 1.0 - dt { let x = (t - 1.0) / dt; x * x + x + x + 1.0 } else { 0.0 }
}

impl State {
    /// `line` : mémoire de corde réservée à cette voix.
    pub fn start(s: &Synth, note: u8, vel: f32, from: Option<f32>, sr: f32, line: &mut [f32], seed: u32) -> Self {
        let mut st = State { vel, note: note as f32, seed: seed.wrapping_mul(2_654_435_761) | 1, level: 1.0, ..IDLE };
        if let Some(f) = from { st.glide = f - note as f32; }
        match s {
            Synth::Sub(_) => for (i, p) in st.ph.iter_mut().enumerate() { *p = (i as f32 * 0.37 + st.seed as f32 / u32::MAX as f32).fract(); },
            Synth::Organ { .. } => for (i, p) in st.ph.iter_mut().enumerate() { *p = (i as f32 * 0.21).fract(); },
            Synth::Clav { pluck, bright, .. } => {
                // Bosse étroite : plus la frappe est forte, plus elle est étroite, donc brillante.
                let n = (sr / hz(note as f32)).min(line.len() as f32 - 4.0);
                let w = (n * (0.16 - 0.12 * vel * bright)).max(2.5);
                line.fill(0.0);
                let len = n as usize;
                for (i, x) in line.iter_mut().take(len).enumerate() {
                    let b = |c: f32| { let d = ((i as f32 - c) / w).abs(); if d < 1.0 { 0.5 + 0.5 * (std::f32::consts::PI * d).cos() } else { 0.0 } };
                    *x = b(n * pluck) - b(n * (1.0 - pluck));
                }
                st.w = len;
            }
            _ => {}
        }
        st
    }

    /// Ajoute la voix dans `l`/`r`. Renvoie faux quand elle est éteinte.
    #[allow(clippy::too_many_arguments)]
    pub fn render(&mut self, s: &Synth, bend: f32, rel: bool, rel_mul: f32, gain: f32, sr: f32, line: &mut [f32], l: &mut [f32], r: &mut [f32]) -> bool {
        let n = l.len();
        match s {
            Synth::Sub(d) => {
                self.glide *= (-(n as f32) / (d.glide * 0.3 * sr).max(1.0)).exp();
                self.lfo = (self.lfo + 5.3 * n as f32 / sr).fract();
                self.t += n as f32 / sr;
                let vib = d.vib * (self.t * 1.5 - 0.3).clamp(0.0, 1.0) * sin1(self.lfo);
                let (mut amp, mut filt) = (d.amp, d.filt);
                amp.3 *= rel_mul; filt.3 *= rel_mul;
                let oct = (self.note - 60.0) / 12.0 * d.track + d.env * self.filt.v + d.vel * (self.vel - 0.6);
                let g = svf_g((d.cut * 2f32.powf(oct)).clamp(30.0, 19000.0), sr);
                let k = 2.0 - 1.88 * d.reso;
                let osc = d.osc.map(|o| (hz(self.note + self.glide + vib + o.semi) * bend / sr, o.level * (0.5 - 0.5 * o.pan).sqrt(), o.level * (0.5 + 0.5 * o.pan).sqrt()));
                for i in 0..n {
                    let mut x = [0.0f32; 2];
                    for (j, o) in d.osc.iter().enumerate() {
                        if o.level == 0.0 { continue; }
                        let (dt, gl, gr) = osc[j];
                        let p = self.ph[j];
                        let y = match o.wave {
                            Wave::Saw => 2.0 * p - 1.0 - blep(p, dt),
                            Wave::Pulse(w) => (if p < w { 1.0 } else { -1.0 }) + blep(p, dt) - blep((p - w).rem_euclid(1.0), dt) - (2.0 * w - 1.0),
                            Wave::Tri => 1.0 - 4.0 * (p - 0.5).abs(),
                        };
                        self.ph[j] = (p + dt).fract();
                        x[0] += y * gl; x[1] += y * gr;
                    }
                    if d.noise > 0.0 { let w = self.white() * d.noise; x[0] += w; x[1] += w; }
                    self.filt.run(filt, rel, sr);
                    let a = self.amp.run(amp, rel, sr) * gain;
                    for (c, y) in x.iter_mut().enumerate() {
                        *y = self.f[c][0].run(*y, g, k).0;
                        *y = self.f[c][1].run(*y, g, 1.5).0;
                    }
                    l[i] += x[0] * a; r[i] += x[1] * a;
                }
                !(rel && self.amp.v < 1e-4)
            }
            Synth::Fm { p, rel: rt } => {
                let f0 = hz(self.note) * bend;
                // Les notes aiguës s'éteignent plus vite.
                let kd = 2f32.powf((60.0 - self.note) / 22.0).clamp(0.15, 3.0);
                let fall = if rel { (-1.0 / (rt * 0.3 * rel_mul * sr)).exp() } else { 1.0 };
                let t0 = self.t;
                for (j, q) in p.iter().enumerate().filter(|q| q.1.level != 0.0) {
                    let (fc, fm) = (f0 * q.c * (1.0 + q.cents * 0.000_577_8), f0 * q.m);
                    let room = ((0.42 * sr - fc - fm) / (0.12 * sr)).clamp(0.0, 1.0);
                    let depth = q.idx * (1.0 - q.vel + q.vel * self.vel) * room * 0.159;
                    // Déclins calculés une fois par bloc, puis prolongés par multiplication.
                    let (mut am, kam) = ((-t0 / (q.dc * kd)).exp() * q.level * self.level * gain * 1.414, (-1.0 / (q.dc * kd * sr)).exp() * fall);
                    let (mut md, kmd) = ((-t0 / (q.dm * kd)).exp(), (-1.0 / (q.dm * kd * sr)).exp());
                    let (gl, gr) = ((0.5 - 0.5 * q.pan).sqrt(), (0.5 + 0.5 * q.pan).sqrt());
                    let (mut a, mut b) = (self.ph[j * 2], self.ph[j * 2 + 1]);
                    for i in 0..n {
                        a += fc / sr; b += fm / sr;
                        let y = sin1(a + depth * (q.rest + (1.0 - q.rest) * md) * sin1(b)) * am * ((t0 + i as f32 / sr) / 0.0015).min(1.0);
                        am *= kam; md *= kmd;
                        l[i] += y * gl; r[i] += y * gr;
                    }
                    self.ph[j * 2] = a.fract(); self.ph[j * 2 + 1] = b.fract();
                }
                self.t += n as f32 / sr;
                self.level *= fall.powi(n as i32);
                self.level > 1e-4 && self.t < 40.0
            }
            Synth::Organ { bars, perc, third, click } => {
                let f0 = hz(self.note) * bend;
                let f = RATIO.map(|q| { let mut f = f0 * q; while f > 6200.0 { f *= 0.5; } f / sr });
                let env = Adsr(0.002, 1.0, 1.0, 0.03 * rel_mul);
                let pc = if *third { 4 } else { 3 };
                // Déclins de la percussion et du clic : calculés une fois par bloc, puis prolongés par multiplication.
                let decay = |t: f32| ((-self.t / t).exp(), (-1.0 / (t * sr)).exp());
                let ((mut hit, k_hit), (mut tick, k_tick)) = (decay(0.22), decay(0.004));
                for i in 0..n {
                    let a = self.amp.run(env, rel, sr);
                    self.t += 1.0 / sr;
                    hit *= k_hit; tick *= k_tick;
                    let mut y = 0.0;
                    for j in 0..9 {
                        self.ph[j] = (self.ph[j] + f[j]).fract();
                        let b = bars[j] + if j == pc { perc * hit } else { 0.0 };
                        if b > 0.0 { y += b * sin1(self.ph[j]); }
                    }
                    let c = self.white() * click * tick;
                    self.z += 0.4 * (c - self.z);
                    let y = (y * 0.25 + self.z) * a * gain;
                    l[i] += y; r[i] += y;
                }
                !(rel && self.amp.v < 1e-4)
            }
            Synth::Clav { pickup, t60, bright, .. } => {
                let f0 = (hz(self.note) * bend).min(sr * 0.2);
                let b = 0.32 - 0.24 * bright;
                let period = sr / f0;
                let total = (period - b).min(line.len() as f32 - 4.0);
                // Partie entière + filtre passe-tout pour la fraction : garde la justesse.
                let whole = (total - 0.5).floor();
                let frac = total - whole;
                let eta = (1.0 - frac) / (1.0 + frac);
                let t = if rel { 0.09 * rel_mul } else { t60 * 2f32.powf((60.0 - self.note) / 24.0) };
                let g = 10f32.powf(-3.0 * period / sr / t);
                let len = line.len();
                let (d, pk) = (whole as usize, ((period * pickup) as usize).max(1));
                let fall = if rel { (-1.0 / (0.05 * rel_mul * sr)).exp() } else { 1.0 };
                let k_dc = 1.0 - 35.0 / sr;
                for i in 0..n {
                    let x = line[(self.w + len - d) % len];
                    let ap = eta * (x - self.ap.1) + self.ap.0;
                    self.ap = (x, ap);
                    let y = g * ((1.0 - b) * ap + b * self.z);
                    self.z = ap;
                    line[self.w] = y;
                    let o = y - line[(self.w + len - pk) % len];
                    self.w = (self.w + 1) % len;
                    self.dc.1 = o - self.dc.0 + k_dc * self.dc.1;
                    self.dc.0 = o;
                    self.level *= fall;
                    self.t += 1.0 / sr;
                    let o = self.dc.1 * self.level * gain * (self.t / 0.0008).min(1.0);
                    l[i] += o; r[i] += o;
                }
                self.level > 1e-4 && self.t < 30.0
            }
        }
    }
    #[inline]
    fn white(&mut self) -> f32 {
        self.seed ^= self.seed << 13; self.seed ^= self.seed >> 17; self.seed ^= self.seed << 5;
        self.seed as i32 as f32 / i32::MAX as f32
    }
}
