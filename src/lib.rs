//! Moteur sonore de Tine73 : enregistrements, synthèse et effets, sans allocation dans `render`.
pub mod bank;
pub mod fx;
pub mod library;
pub mod sounds;
pub mod synth;
use bank::Bank;
use fx::{Fx, BLOCK};
use serde::{Deserialize, Serialize};
use sounds::{Source, BANKS, SOUNDS};
use std::sync::Arc;
use synth::{State, IDLE};

pub enum Msg {
    On(u8, u8),
    Off(u8),
    Pedal(bool),
    Bend(f32),
    /// Molette ou joystick de modulation, 0 à 1.
    Mod(f32),
    /// Un enregistrement vient d'être chargé.
    Bank(usize, Arc<Bank>),
    /// Change de son (index dans `SOUNDS`) avec ses réglages.
    Sound(usize, Patch),
    Patch(Patch),
    Params(Params),
    Panic,
}

/// Réglages de jeu, communs à tous les sons.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Params {
    pub volume: f32,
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
    fn default() -> Self { Self { volume: 0.7, touch: 0.5, fixed: false } }
}

/// Réglages propres à un son. Tout va de 0 à 1 ; 0,5 est neutre pour graves, aigus et relâchement.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Patch {
    pub tone: f32, pub bass: f32, pub treble: f32, pub drive: f32,
    pub trem_depth: f32, pub trem_rate: f32,
    pub phaser: f32, pub phaser_rate: f32, pub chorus: f32, pub leslie: f32,
    pub delay: f32, pub delay_time: f32, pub delay_fb: f32,
    pub reverb: f32, pub reverb_size: f32,
    pub lofi: f32, pub attack: f32, pub release: f32,
    pub trem_stereo: bool, pub leslie_fast: bool,
}
impl Patch {
    pub const NEUTRAL: Patch = Patch {
        tone: 1.0, bass: 0.5, treble: 0.5, drive: 0.0, trem_depth: 0.0, trem_rate: 0.4, phaser: 0.0, phaser_rate: 0.35, chorus: 0.0, leslie: 0.0,
        delay: 0.0, delay_time: 0.35, delay_fb: 0.35, reverb: 0.0, reverb_size: 0.45, lofi: 0.0, attack: 0.0, release: 0.5, trem_stereo: true, leslie_fast: false,
    };
    pub fn values(&mut self) -> [&mut f32; 18] {
        [&mut self.tone, &mut self.bass, &mut self.treble, &mut self.drive, &mut self.trem_depth, &mut self.trem_rate, &mut self.phaser, &mut self.phaser_rate,
         &mut self.chorus, &mut self.leslie, &mut self.delay, &mut self.delay_time, &mut self.delay_fb, &mut self.reverb, &mut self.reverb_size, &mut self.lofi,
         &mut self.attack, &mut self.release]
    }
    /// Ramène toute valeur illisible ou hors limites dans l'intervalle permis.
    pub fn sane(mut self) -> Self {
        let mut d = Self::NEUTRAL;
        for (v, d) in self.values().into_iter().zip(d.values()) { *v = if v.is_finite() { v.clamp(0.0, 1.0) } else { *d }; }
        self
    }
}
/// Clé et nom de chaque réglage d'un son, dans l'ordre de `Patch::values`.
pub const CONTROLS: [(&str, &str); 18] = [("tone", "Brillance"), ("bass", "Graves"), ("treble", "Aigus"), ("drive", "Saturation"), ("trem_depth", "Trémolo"), ("trem_rate", "Vitesse"),
    ("phaser", "Phaser"), ("phaser_rate", "Vitesse phaser"), ("chorus", "Chorus"), ("leslie", "Leslie"), ("delay", "Écho"), ("delay_time", "Durée écho"), ("delay_fb", "Répétitions"),
    ("reverb", "Réverbe"), ("reverb_size", "Taille"), ("lofi", "Lo-fi"), ("attack", "Attaque"), ("release", "Relâchement")];
impl Default for Patch { fn default() -> Self { Self::NEUTRAL } }

#[derive(Clone, Copy)]
struct Voice {
    active: bool,
    sound: usize,
    zone: usize,
    note: u8,
    held: bool,
    releasing: bool,
    /// Coupure rapide : note rejouée, ou relève d'un son à une seule note.
    cut: bool,
    /// Relâchement demandé, appliqué dès que `min_left` atteint 0.
    let_go: bool,
    min_left: u32,
    pos: f64,
    step: f64,
    gain: f32,
    looped: bool,
    env: f32,
    attack: f32,
    rel_mul: f32,
    lp: f32,
    lp_k: f32,
    age: u64,
    syn: State,
}
const SILENT: Voice = Voice {
    active: false, sound: 0, zone: 0, note: 0, held: false, releasing: false, cut: false, let_go: false, min_left: 0, pos: 0.0, step: 1.0,
    gain: 0.0, looped: false, env: 0.0, attack: 1.0, rel_mul: 1.0, lp: 0.0, lp_k: 1.0, age: 0, syn: IDLE,
};
pub const VOICES: usize = 64;

pub struct Engine {
    banks: [Option<Arc<Bank>>; BANKS.len()],
    sr: f32,
    sound: usize,
    patch: Patch,
    voices: [Voice; VOICES],
    /// Mémoire des cordes calculées, une tranche par voix.
    lines: Vec<f32>,
    line: usize,
    /// Touches tenues, pour les sons à une seule note.
    stack: [(u8, u8); 16],
    held: usize,
    last_note: f32,
    pedal: bool,
    bend: f64,
    params: Params,
    vol: f32,
    clock: u64,
    fx: Fx,
}

impl Engine {
    pub fn new(sr: f32) -> Self {
        let line = (sr / 25.0) as usize + 8;
        let params = Params::default();
        let mut e = Self { banks: Default::default(), sr, sound: 0, patch: SOUNDS[0].patch, voices: [SILENT; VOICES], lines: vec![0.0; line * VOICES], line,
            stack: [(0, 0); 16], held: 0, last_note: 60.0, pedal: false, bend: 1.0, vol: params.volume, params, clock: 0, fx: Fx::new(sr) };
        e.fx.set(e.patch);
        e.fx.snap();
        e
    }

    pub fn active_voices(&self) -> usize { self.voices.iter().filter(|v| v.active).count() }

    pub fn handle(&mut self, m: Msg) {
        match m {
            Msg::On(n, 0) => self.off(n),
            Msg::On(n, v) => self.on(n.min(127), v.min(127)),
            Msg::Off(n) => self.off(n),
            Msg::Pedal(p) => {
                self.pedal = p;
                if !p {
                    for v in self.voices.iter_mut().filter(|v| v.active && !v.held) { v.let_go = true; }
                }
            }
            Msg::Bend(s) => self.bend = 2f64.powf(s as f64 / 12.0),
            Msg::Mod(m) => self.fx.mod_wheel = m,
            Msg::Bank(i, b) => if i < self.banks.len() && self.banks[i].is_none() { self.banks[i] = Some(b) },
            Msg::Sound(i, p) => if i < SOUNDS.len() {
                self.sound = i;
                self.held = 0;
                self.patch = p;
                self.fx.set(p);
                if self.active_voices() == 0 { self.fx.snap(); }
            },
            Msg::Patch(p) => { self.patch = p; self.fx.set(p); }
            Msg::Params(p) => self.params = p,
            Msg::Panic => {
                self.pedal = false;
                self.held = 0;
                for v in self.voices.iter_mut() { v.held = false; v.releasing = true; v.cut = true; }
            }
        }
    }

    fn mono(&self) -> bool { matches!(&SOUNDS[self.sound].source, Source::Synth(s) if s.mono()) }

    fn off(&mut self, n: u8) {
        for v in self.voices.iter_mut().filter(|v| v.active && v.note == n && v.held) {
            v.held = false;
            if !self.pedal { v.let_go = true; }
        }
        let Some(i) = self.stack[..self.held].iter().position(|k| k.0 == n) else { return };
        let top = i + 1 == self.held;
        self.stack.copy_within(i + 1..self.held, i);
        self.held -= 1;
        // Son à une seule note : on revient à la touche encore tenue.
        if top && self.held > 0 && self.mono() { let (n, v) = self.stack[self.held - 1]; self.start(n, v); }
    }

    fn on(&mut self, n: u8, vel: u8) {
        let vel = self.params.velocity(vel);
        if self.mono() {
            if let Some(i) = self.stack[..self.held].iter().position(|k| k.0 == n) { self.stack.copy_within(i + 1..self.held, i); self.held -= 1; }
            if self.held == self.stack.len() { self.stack.copy_within(1.., 0); self.held -= 1; }
            self.stack[self.held] = (n, vel);
            self.held += 1;
        }
        self.start(n, vel);
    }

    fn start(&mut self, n: u8, vel: u8) {
        let snd = &SOUNDS[self.sound];
        let mono = self.mono();
        let v01 = vel as f32 / 127.0;
        let g = 10f32.powf(snd.gain_db / 20.0);
        let (mut zone, mut pos, mut step, mut lp_k) = (0, 0.0, 1.0, 1.0);
        let gain;
        match &snd.source {
            Source::Bank(b) => {
                let Some(bank) = &self.banks[*b] else { return };
                let Some(zi) = bank.find(n, vel) else { return };
                let z = &bank.zones[zi];
                let semis = n as f64 - z.root as f64 + z.cents as f64 / 100.0;
                zone = zi; pos = z.start as f64;
                step = z.rate as f64 / self.sr as f64 * 2f64.powf(semis / 12.0);
                gain = z.gain * g * if bank.single_layer { v01.powf(1.6) } else { z.vel_gain(vel) };
                // Une seule couche de force : on assombrit les notes jouées doucement.
                if bank.single_layer {
                    let fc = (900.0 * 20f32.powf(v01)).min(self.sr * 0.45);
                    lp_k = 1.0 - (-2.0 * std::f32::consts::PI * fc / self.sr).exp();
                }
            }
            Source::Synth(s) => gain = g * match s {
                synth::Synth::Organ { .. } => 0.85 + 0.15 * v01,
                synth::Synth::Sub(_) => 0.35 + 0.65 * v01,
                _ => v01.powf(1.5),
            },
        }
        // La même note rejouée étouffe la précédente ; un son à une seule note les étouffe toutes.
        let legato = mono && self.voices.iter().any(|v| v.active && v.sound == self.sound && !v.releasing);
        for v in self.voices.iter_mut().filter(|v| v.active && (v.note == n || (mono && v.sound == self.sound))) { v.held = false; v.releasing = true; v.cut = true; }
        let slot = self.voices.iter().position(|v| !v.active).unwrap_or_else(|| {
            let mut b = 0;
            for i in 1..VOICES {
                let (x, y) = (&self.voices[i], &self.voices[b]);
                if (!x.releasing, x.age) < (!y.releasing, y.age) { b = i; }
            }
            b
        });
        self.clock += 1;
        let mut syn = IDLE;
        if let Source::Synth(s) = &snd.source {
            syn = State::start(s, n, v01, legato.then_some(self.last_note), self.sr, &mut self.lines[slot * self.line..(slot + 1) * self.line], self.clock as u32);
        }
        self.last_note = n as f32;
        self.voices[slot] = Voice {
            active: true, sound: self.sound, zone, note: n, held: true, releasing: false, cut: false,
            // Un appui très bref reste audible : la note dure au moins 90 ms.
            let_go: false, min_left: (0.09 * self.sr) as u32,
            pos, step, gain, looped: false, env: 0.0, attack: 1.0 / ((0.0015 + 1.5 * self.patch.attack * self.patch.attack) * self.sr), rel_mul: 8f32.powf(self.patch.release * 2.0 - 1.0),
            lp: 0.0, lp_k, age: self.clock, syn,
        };
    }

    /// Écrit des paires gauche/droite entrelacées.
    pub fn render(&mut self, out: &mut [f32]) {
        for part in out.chunks_mut(BLOCK * 2) {
            let n = part.len() / 2;
            let (mut l, mut r) = ([0.0f32; BLOCK], [0.0f32; BLOCK]);
            for (i, v) in self.voices.iter_mut().enumerate().filter(|v| v.1.active) {
                match &SOUNDS[v.sound].source {
                    Source::Bank(b) => match &self.banks[*b] {
                        Some(b) => sample(v, b, self.bend, self.sr, &mut l[..n], &mut r[..n]),
                        None => v.active = false,
                    },
                    Source::Synth(s) => {
                        if v.min_left > 0 { v.min_left = v.min_left.saturating_sub(n as u32); } else if v.let_go { v.releasing = true; }
                        let (mut a, mut b) = ([0.0f32; BLOCK], [0.0f32; BLOCK]);
                        let on = v.syn.render(s, self.bend as f32, v.releasing, v.rel_mul, v.gain, self.sr, &mut self.lines[i * self.line..(i + 1) * self.line], &mut a[..n], &mut b[..n]);
                        let fall = 1.0 - 1.0 / (0.008 * self.sr);
                        for k in 0..n {
                            if v.cut { v.lp_k *= fall; }
                            if v.env < 1.0 { v.env = (v.env + v.attack).min(1.0); }
                            l[k] += a[k] * v.env * v.lp_k; r[k] += b[k] * v.env * v.lp_k;
                        }
                        if !on || v.lp_k < 1e-4 { v.active = false; }
                    }
                }
            }
            self.fx.run(&mut l[..n], &mut r[..n]);
            for (k, fr) in part.chunks_exact_mut(2).enumerate() {
                self.vol += (self.params.volume - self.vol) * 0.002;
                let g = self.vol * self.vol;
                let (mut a, mut b) = (l[k] * g, r[k] * g);
                self.fx.limit(&mut a, &mut b);
                fr[0] = a;
                fr[1] = b;
            }
        }
    }
}

/// Lit un enregistrement avec interpolation cubique.
fn sample(v: &mut Voice, bank: &Bank, bend: f64, sr: f32, l: &mut [f32], r: &mut [f32]) {
    let z = &bank.zones[v.zone];
    let rel = (-1.0 / (if v.cut { 0.012 } else { 0.07 * v.rel_mul } * sr)).exp();
    let step = v.step * bend;
    let fade = z.repeat.map(|(a, b)| (a as f64, b as f64, 10f32.powf(-3.0 / (z.t60 * sr))));
    for (ol, or) in l.iter_mut().zip(r.iter_mut()) {
        if let Some((a, b, k)) = fade {
            if v.pos >= b { v.pos = a + (v.pos - b) % (b - a); }
            if v.pos >= a || v.looped { v.looped = true; v.gain *= k; if v.gain < 1e-6 { v.active = false; return; } }
        }
        let i = v.pos as usize;
        if i + 3 >= z.frames { v.active = false; return; }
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
        if v.min_left > 0 { v.min_left -= 1; } else if v.let_go { v.releasing = true; }
        if v.releasing {
            v.env *= rel;
            if v.env < 1e-4 { v.active = false; return; }
        } else if v.env < 1.0 { v.env = (v.env + v.attack).min(1.0); }
        // Fondu sur la dernière seconde de l'enregistrement : évite un clic si la note est tenue.
        let tail = if fade.is_some() { 1.0 } else { ((z.frames - i) as f32 / z.rate).min(1.0) };
        let g = v.gain * v.env * tail;
        *ol += s[0] * g;
        *or += s[1] * g;
        v.pos += step;
    }
}
