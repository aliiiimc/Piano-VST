//! Moteur sonore de Tine73 : lecture de samples, sans allocation dans `render`.
pub mod bank;
use bank::Bank;
use std::sync::Arc;

#[derive(Clone, Copy, Debug)]
pub enum Msg {
    On(u8, u8),
    Off(u8),
    Pedal(bool),
    Bend(f32),
    Piano(usize),
    Params(Params),
    Panic,
}

#[derive(Clone, Copy, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct Params {
    pub volume: f32,
    pub trem_depth: f32,
    pub trem_rate: f32,
    pub reverb: f32,
    /// 0 = réponse directe du clavier ; 1 = une frappe légère suffit pour jouer fort.
    pub touch: f32,
    /// Toutes les notes à la même force.
    pub fixed: bool,
}
impl Params {
    pub fn velocity(&self, v: u8) -> u8 {
        if self.fixed { return 100; }
        let g = 1.0 - 0.8 * self.touch.clamp(0.0, 1.0);
        (127.0 * (v as f32 / 127.0).powf(g)).round().clamp(1.0, 127.0) as u8
    }
}
impl Default for Params {
    fn default() -> Self {
        Self { volume: 0.7, trem_depth: 0.0, trem_rate: 0.4, reverb: 0.15, touch: 0.5, fixed: false }
    }
}

#[derive(Clone, Copy)]
struct Voice {
    active: bool,
    bank: usize,
    zone: usize,
    note: u8,
    held: bool,
    releasing: bool,
    /// Relâchement demandé, appliqué dès que `min_left` atteint 0.
    let_go: bool,
    min_left: u32,
    pos: f64,
    step: f64,
    gain: f32,
    env: f32,
    attack: bool,
    lp: f32,
    lp_k: f32,
    age: u64,
}
const SILENT: Voice = Voice {
    active: false, bank: 0, zone: 0, note: 0, held: false, releasing: false, let_go: false, min_left: 0, pos: 0.0, step: 1.0,
    gain: 0.0, env: 0.0, attack: false, lp: 0.0, lp_k: 1.0, age: 0,
};
pub const VOICES: usize = 64;

struct Comb { buf: Vec<f32>, i: usize, lp: f32 }
struct Allpass { buf: Vec<f32>, i: usize }

pub struct Engine {
    banks: Vec<Arc<Bank>>,
    sr: f32,
    piano: usize,
    voices: [Voice; VOICES],
    pedal: bool,
    bend: f64,
    params: Params,
    vol: f32,
    phase: f32,
    clock: u64,
    combs: Vec<Comb>,
    aps: Vec<Allpass>,
}

impl Engine {
    pub fn new(banks: Vec<Arc<Bank>>, sr: f32) -> Self {
        let k = sr / 44100.0;
        let combs = [1116, 1188, 1277, 1356, 1139, 1211, 1300, 1379]
            .iter().map(|n| Comb { buf: vec![0.0; (*n as f32 * k) as usize], i: 0, lp: 0.0 }).collect();
        let aps = [556, 441, 579, 464]
            .iter().map(|n| Allpass { buf: vec![0.0; (*n as f32 * k) as usize], i: 0 }).collect();
        let params = Params::default();
        Self { banks, sr, piano: 0, voices: [SILENT; VOICES], pedal: false, bend: 1.0, vol: params.volume,
               params, phase: 0.0, clock: 0, combs, aps }
    }

    pub fn active_voices(&self) -> usize { self.voices.iter().filter(|v| v.active).count() }

    pub fn handle(&mut self, m: Msg) {
        match m {
            Msg::On(n, 0) => self.off(n),
            Msg::On(n, v) => self.on(n, v.min(127)),
            Msg::Off(n) => self.off(n),
            Msg::Pedal(p) => {
                self.pedal = p;
                if !p {
                    for v in self.voices.iter_mut().filter(|v| v.active && !v.held) { v.let_go = true; }
                }
            }
            Msg::Bend(s) => self.bend = 2f64.powf(s as f64 / 12.0),
            Msg::Piano(p) => if p < self.banks.len() { self.piano = p },
            Msg::Params(p) => self.params = p,
            Msg::Panic => {
                self.pedal = false;
                for v in self.voices.iter_mut() { v.held = false; v.releasing = true; }
            }
        }
    }

    fn off(&mut self, n: u8) {
        for v in self.voices.iter_mut().filter(|v| v.active && v.note == n && v.held) {
            v.held = false;
            if !self.pedal { v.let_go = true; }
        }
    }

    fn on(&mut self, n: u8, vel: u8) {
        let vel = self.params.velocity(vel);
        let bank = &self.banks[self.piano];
        let Some(zi) = bank.find(n, vel) else { return };
        let z = &bank.zones[zi];
        // La même note rejouée étouffe la précédente.
        for v in self.voices.iter_mut().filter(|v| v.active && v.note == n) { v.held = false; v.releasing = true; }
        let slot = self.voices.iter().position(|v| !v.active).unwrap_or_else(|| {
            let mut b = 0;
            for i in 1..VOICES {
                let (x, y) = (&self.voices[i], &self.voices[b]);
                if (!x.releasing, x.age) < (!y.releasing, y.age) { b = i; }
            }
            b
        });
        self.clock += 1;
        let v01 = vel as f32 / 127.0;
        let semis = n as f64 - z.root as f64 + z.cents as f64 / 100.0;
        // Une seule couche de vélocité : on assombrit les notes jouées doucement.
        let lp_k = if bank.single_layer {
            let fc = (900.0 * 20f32.powf(v01)).min(self.sr * 0.45);
            1.0 - (-2.0 * std::f32::consts::PI * fc / self.sr).exp()
        } else { 1.0 };
        let curve = if bank.single_layer { v01.powf(1.6) } else { z.vel_gain(vel) };
        self.voices[slot] = Voice {
            active: true, bank: self.piano, zone: zi, note: n, held: true, releasing: false,
            // Un appui très bref reste audible : la note dure au moins 90 ms.
            let_go: false, min_left: (0.09 * self.sr) as u32,
            pos: z.start as f64, step: z.rate as f64 / self.sr as f64 * 2f64.powf(semis / 12.0),
            gain: curve * z.gain * bank.gain, env: 0.0, attack: true, lp: 0.0, lp_k, age: self.clock,
        };
    }

    /// Écrit des paires gauche/droite entrelacées.
    pub fn render(&mut self, out: &mut [f32]) {
        let att = 1.0 / (0.0015 * self.sr);
        let rel = (-1.0 / (0.07 * self.sr)).exp();
        let rate = 0.5 + self.params.trem_rate * 8.5;
        let dphi = rate / self.sr;
        for fr in out.chunks_exact_mut(2) {
            let (mut l, mut r) = (0.0f32, 0.0f32);
            for v in self.voices.iter_mut().filter(|v| v.active) {
                let z = &self.banks[v.bank].zones[v.zone];
                let i = v.pos as usize;
                if i + 3 >= z.frames { v.active = false; continue; }
                let t = (v.pos - i as f64) as f32;
                let mut s = [0.0f32; 2];
                for (c, o) in s.iter_mut().enumerate().take(z.ch) {
                    let g = |k: usize| z.data[k * z.ch + c] as f32 / 32768.0;
                    let (b, cc, d) = (g(i), g(i + 1), g(i + 2));
                    let a = if i > 0 { g(i - 1) } else { b };
                    let c1 = 0.5 * (cc - a);
                    let c2 = a - 2.5 * b + 2.0 * cc - 0.5 * d;
                    let c3 = 0.5 * (d - a) + 1.5 * (b - cc);
                    *o = ((c3 * t + c2) * t + c1) * t + b;
                }
                if z.ch == 1 {
                    v.lp += v.lp_k * (s[0] - v.lp);
                    s = [v.lp, v.lp];
                }
                if v.attack {
                    v.env += att;
                    if v.env >= 1.0 { v.env = 1.0; v.attack = false; }
                }
                if v.min_left > 0 { v.min_left -= 1; } else if v.let_go { v.releasing = true; }
                if v.releasing {
                    v.attack = false;
                    v.env *= rel;
                    if v.env < 1e-4 { v.active = false; }
                }
                // Fondu sur la dernière seconde du sample : évite un clic si la note est tenue.
                let tail = ((z.frames - i) as f32 / z.rate).min(1.0);
                let g = v.gain * v.env * tail;
                l += s[0] * g;
                r += s[1] * g;
                v.pos += v.step * self.bend;
            }
            self.phase = (self.phase + dphi).fract();
            let m = (self.phase * std::f32::consts::TAU).sin() * self.params.trem_depth * 0.7;
            l *= 1.0 + m;
            r *= 1.0 - m;
            let (wl, wr) = self.reverb((l + r) * 0.5);
            let w = self.params.reverb;
            self.vol += (self.params.volume - self.vol) * 0.002;
            let g = self.vol * self.vol;
            fr[0] = limit((l + wl * w) * g);
            fr[1] = limit((r + wr * w) * g);
        }
    }

    fn reverb(&mut self, x: f32) -> (f32, f32) {
        let mut o = [0.0f32; 2];
        for (n, c) in self.combs.iter_mut().enumerate() {
            let y = c.buf[c.i];
            c.lp = y * 0.7 + c.lp * 0.3;
            c.buf[c.i] = x * 0.06 + c.lp * 0.82 + 1e-20;
            c.i = (c.i + 1) % c.buf.len();
            o[n / 4] += y;
        }
        for (n, a) in self.aps.iter_mut().enumerate() {
            let y = a.buf[a.i];
            let v = o[n / 2];
            a.buf[a.i] = v + y * 0.5;
            a.i = (a.i + 1) % a.buf.len();
            o[n / 2] = y - v * 0.5;
        }
        (o[0] * 2.0, o[1] * 2.0)
    }
}

/// Transparent sous 0,7 puis saturation douce : ne dépasse jamais 1.
fn limit(x: f32) -> f32 {
    let a = x.abs();
    if a <= 0.7 { x } else { x.signum() * (0.7 + 0.3 * ((a - 0.7) / 0.3).tanh()) }
}
