//! Chaîne d'effets stéréo : saturation, égaliseur, lo-fi, phaser, chorus, trémolo, Leslie, écho, réverbe, limiteur.
//! Aucune allocation après `Fx::new`.
use crate::Patch;

/// Taille des blocs internes : les réglages sont lissés une fois par bloc.
pub const BLOCK: usize = 16;

/// Sinus rapide ; `x` est une phase en tours, de n'importe quel signe.
#[inline]
pub fn sin1(x: f32) -> f32 {
    let x = x - (x + 0.5).floor();
    let x = if x > 0.25 { 0.5 - x } else if x < -0.25 { -0.5 - x } else { x };
    let a = x * std::f32::consts::TAU;
    let b = a * a;
    a * (1.0 + b * (-1.0 / 6.0 + b * (1.0 / 120.0 + b * (-1.0 / 5040.0 + b / 362880.0))))
}

struct Line { buf: Vec<f32>, w: usize }
impl Line {
    fn new(n: usize) -> Self { Self { buf: vec![0.0; (n + 4).next_power_of_two()], w: 0 } }
    #[inline]
    fn push(&mut self, x: f32) { self.w = (self.w + 1) & (self.buf.len() - 1); self.buf[self.w] = x; }
    /// Lecture `d` échantillons en arrière (0 = dernier écrit).
    #[inline]
    fn read(&self, d: f32) -> f32 {
        let d = d.clamp(0.0, (self.buf.len() - 2) as f32);
        let (i, t, m) = (d as usize, d.fract(), self.buf.len() - 1);
        let a = self.buf[self.w.wrapping_sub(i) & m];
        a + t * (self.buf[self.w.wrapping_sub(i + 1) & m] - a)
    }
    #[inline]
    fn at(&self, i: usize) -> f32 { self.buf[self.w.wrapping_sub(i) & (self.buf.len() - 1)] }
}

/// Filtre à variables d'état (Zavalishin) : stable même si la fréquence bouge vite.
#[derive(Clone, Copy, Default)]
pub struct Svf { a: f32, b: f32 }
impl Svf {
    pub const ZERO: Svf = Svf { a: 0.0, b: 0.0 };
    /// Renvoie (passe-bas, passe-bande, passe-haut). `g` = tan(pi f / sr), `k` = 1/Q.
    #[inline]
    pub fn run(&mut self, x: f32, g: f32, k: f32) -> (f32, f32, f32) {
        let hp = (x - (g + k) * self.a - self.b) / (1.0 + g * (g + k));
        let bp = g * hp + self.a;
        self.a = g * hp + bp;
        let lp = g * bp + self.b;
        self.b = g * bp + lp;
        (lp, bp, hp)
    }
}
pub fn svf_g(f: f32, sr: f32) -> f32 { (std::f32::consts::PI * (f / sr).min(0.45)).tan() }
fn pole(f: f32, sr: f32) -> f32 { 1.0 - (-std::f32::consts::TAU * f / sr).exp() }

pub struct Fx {
    sr: f32,
    pub cur: Patch,
    target: Patch,
    pub mod_wheel: f32,
    eq: [[f32; 2]; 2],
    lp: [Svf; 2],
    lofi: [Line; 2], lofi_lp: [Svf; 2], lofi_hp: [f32; 2], follow: f32, seed: u32,
    ph: [[f32; 6]; 2], ph_fb: [f32; 2],
    cho: [Line; 2],
    lfo: [f32; 6],
    rot: [Line; 2], rot_split: f32, rot_lp: f32, horn: (f32, f32), drum: (f32, f32),
    echo: [Line; 2], echo_lp: [f32; 2], echo_t: f32,
    pre: Line, diff: [Line; 4], fdn: [Line; 8], damp: [f32; 8],
    lim: f32,
}

const DIFF: [f32; 4] = [4.7, 3.6, 12.7, 9.3];
const FDN: [f32; 8] = [31.7, 37.9, 43.1, 49.3, 53.9, 61.3, 67.1, 73.7];

impl Fx {
    pub fn new(sr: f32) -> Self {
        let ms = |t: f32| (t * sr / 1000.0) as usize + 8;
        let two = |t: f32| [Line::new(ms(t)), Line::new(ms(t))];
        Self {
            sr, cur: Patch::default(), target: Patch::default(), mod_wheel: 0.0, eq: [[0.0; 2]; 2], lp: Default::default(),
            lofi: two(12.0), lofi_lp: Default::default(), lofi_hp: [0.0; 2], follow: 0.0, seed: 0x1234_5678,
            ph: [[0.0; 6]; 2], ph_fb: [0.0; 2], cho: two(30.0), lfo: [0.0; 6],
            rot: two(8.0), rot_split: 0.0, rot_lp: 0.0, horn: (0.0, 0.8), drum: (0.0, 0.7),
            echo: two(1000.0), echo_lp: [0.0; 2], echo_t: 0.35 * sr,
            pre: Line::new(ms(20.0)), diff: DIFF.map(|t| Line::new(ms(t))), fdn: FDN.map(|t| Line::new(ms(t + 2.0))), damp: [0.0; 8],
            lim: 0.0,
        }
    }
    pub fn set(&mut self, p: Patch) { self.target = p; }
    /// Applique le réglage tout de suite, sans lissage.
    pub fn snap(&mut self) { self.cur = self.target; }
    fn lfo(&mut self, i: usize, hz: f32) -> f32 { self.lfo[i] = (self.lfo[i] + hz / self.sr).fract(); self.lfo[i] }

    /// Traite au plus `BLOCK` échantillons.
    pub fn run(&mut self, l: &mut [f32], r: &mut [f32]) {
        let mut t = self.target;
        for (c, t) in self.cur.values().into_iter().zip(t.values()) { *c += (*t - *c) * 0.02; }
        self.cur.trem_stereo = self.target.trem_stereo;
        self.cur.leslie_fast = self.target.leslie_fast;
        let p = self.cur;
        let sr = self.sr;
        let db = |x: f32| 10f32.powf((x - 0.5) * 24.0 / 20.0);
        let (gb, gt) = (db(p.bass), db(p.treble));
        let (kb, kt) = (pole(220.0, sr), pole(2800.0, sr));
        let g_lp = svf_g(280.0 * 2f32.powf(p.tone * 6.2), sr);
        let dg = 1.0 + p.drive * p.drive * 24.0;
        let (dw, dn) = ((p.drive * 10.0).min(1.0), 1.0 / dg.powf(0.62));
        let bias = 0.18 * p.drive;
        let tb = bias.tanh();
        let g_lo = svf_g(16000.0 * 0.24f32.powf(p.lofi), sr);
        let k_hp = pole(20.0 + 130.0 * p.lofi, sr);
        let lo_on = (p.lofi * 10.0).min(1.0);
        let fast = p.leslie_fast || self.mod_wheel > 0.5;
        let (hs, ds) = if fast { (6.7, 5.8) } else { (0.8, 0.67) };
        let (ka, kd) = (1.0 - (-1.0 / (0.45 * sr)).exp(), 1.0 - (-1.0 / (1.6 * sr)).exp());
        let k_rot = pole(800.0, sr);
        let echo_t = (0.06 + 0.84 * p.delay_time) * sr;
        let k_echo = pole(3200.0, sr);
        let t60 = 0.5 + p.reverb_size * p.reverb_size * 7.0;
        let fb = FDN.map(|ms| 10f32.powf(-3.0 * ms / 1000.0 / t60));
        let k_damp = pole(7500.0 - 3000.0 * p.reverb_size, sr);

        for (ol, or) in l.iter_mut().zip(r.iter_mut()) {
            let mut s = [*ol, *or];
            // Bruit très bas niveau contre les nombres dénormalisés.
            self.seed ^= self.seed << 13; self.seed ^= self.seed >> 17; self.seed ^= self.seed << 5;
            let noise = self.seed as i32 as f32 / i32::MAX as f32;
            for (c, x) in s.iter_mut().enumerate() {
                if dw > 1e-4 {
                    let d = ((*x * dg + bias).tanh() - tb) * dn;
                    *x += (d - *x) * dw;
                }
                let e = &mut self.eq[c];
                e[0] += kb * (*x - e[0]);
                e[1] += kt * (*x - e[1]);
                *x += e[0] * (gb - 1.0) + (*x - e[1]) * (gt - 1.0);
                *x = self.lp[c].run(*x, g_lp, 1.3).0;
            }
            // Lo-fi : pleurage de bande, bande passante réduite, souffle qui suit le jeu.
            if p.lofi > 1e-3 {
                let (a, b) = (self.lfo(0, 0.55), self.lfo(1, 6.3));
                let d = p.lofi * sr * (0.0035 + 0.0022 * sin1(a) + 0.00009 * sin1(b));
                self.follow += (s[0].abs().max(s[1].abs()) - self.follow) * 0.0004;
                for (c, x) in s.iter_mut().enumerate() {
                    self.lofi[c].push(*x);
                    let y = self.lofi[c].read(d) + noise * self.follow * 0.07 * p.lofi;
                    let y = self.lofi_lp[c].run(y, g_lo, 1.2).0;
                    self.lofi_hp[c] += k_hp * (y - self.lofi_hp[c]);
                    *x += (y - self.lofi_hp[c] - *x) * lo_on;
                }
            } else { for (c, x) in s.iter().enumerate() { self.lofi[c].push(*x); } }
            // Phaser à 6 étages.
            let a = self.lfo(2, 0.08 * 2f32.powf(p.phaser_rate * 6.0));
            if p.phaser > 1e-3 {
                for (c, x) in s.iter_mut().enumerate() {
                    let f = 700.0 * 2f32.powf(1.6 * sin1(a + c as f32 * 0.18));
                    let g = std::f32::consts::PI * f / sr;
                    let k = (g - 1.0) / (g + 1.0);
                    let mut y = *x + self.ph_fb[c] * 0.45 * p.phaser;
                    for z in self.ph[c].iter_mut() { let o = k * y + *z; *z = y - k * o; y = o; }
                    self.ph_fb[c] = y;
                    *x += (0.5 * (*x + y) * 1.15 - *x) * (p.phaser * 1.4).min(1.0);
                }
            }
            // Chorus à trois lectures.
            let a = self.lfo(3, 0.55);
            let dry = s;
            for (c, x) in dry.iter().enumerate() { self.cho[c].push(*x); }
            if p.chorus > 1e-3 {
                for (c, x) in s.iter_mut().enumerate() {
                    let mut w = 0.0;
                    for i in 0..3 {
                        let q = a + i as f32 / 3.0 + c as f32 * 0.25;
                        w += self.cho[c].read(sr * (0.011 + 0.0022 * p.chorus * (sin1(q) + 0.12 * sin1(q * 9.0))));
                    }
                    *x = *x * (1.0 - 0.35 * p.chorus) + w * 0.38 * p.chorus;
                }
            }
            let a = self.lfo(4, 0.5 + p.trem_rate * 8.5);
            let m = sin1(a) * p.trem_depth * 0.7;
            s[0] *= 1.0 + m;
            s[1] *= if p.trem_stereo { 1.0 - m } else { 1.0 + m };
            // Cabine Leslie : pavillon aigu et tambour grave tournent à des vitesses différentes.
            self.horn.1 += (hs - self.horn.1) * ka;
            self.drum.1 += (ds - self.drum.1) * kd;
            self.horn.0 = (self.horn.0 + self.horn.1 / sr).fract();
            self.drum.0 = (self.drum.0 + self.drum.1 / sr).fract();
            let x = (s[0] + s[1]) * 0.5;
            self.rot_split += k_rot * (x - self.rot_split);
            self.rot_lp += k_rot * (self.rot_split - self.rot_lp);
            self.rot[0].push(x - self.rot_lp);
            self.rot[1].push(self.rot_lp);
            if p.leslie > 1e-3 {
                for (c, x) in s.iter_mut().enumerate() {
                    let q = c as f32 * 0.35;
                    let (h, d) = (sin1(self.horn.0 + q), sin1(self.drum.0 + q));
                    let y = self.rot[0].read(sr * (0.0012 + 0.00045 * h)) * (0.8 + 0.34 * sin1(self.horn.0 + q + 0.25))
                        + self.rot[1].read(sr * (0.0012 + 0.00012 * d)) * (0.9 + 0.16 * sin1(self.drum.0 + q + 0.25));
                    *x += (y * 1.1 - *x) * p.leslie;
                }
            }
            // Écho croisé gauche/droite.
            self.echo_t += (echo_t - self.echo_t) * 0.0002;
            let e = [self.echo[0].read(self.echo_t), self.echo[1].read(self.echo_t * 0.75)];
            let fbk = p.delay_fb * 0.85;
            for c in 0..2 {
                self.echo_lp[c] += k_echo * (e[1 - c] * fbk + s[c] - self.echo_lp[c]);
                self.echo[c].push(self.echo_lp[c]);
                s[c] += e[c] * p.delay * 0.7;
            }
            // Réverbe : diffusion puis réseau de 8 lignes bouclées (matrice de Hadamard).
            self.pre.push((s[0] + s[1]) * 0.5);
            let mut x = self.pre.at((0.014 * sr) as usize) + noise * 1e-12;
            for (i, d) in self.diff.iter_mut().enumerate() {
                let n = (DIFF[i] * sr / 1000.0) as usize;
                let z = d.at(n - 1);
                let v = x - 0.65 * z;
                d.push(v);
                x = z + 0.65 * v;
            }
            let a = self.lfo(5, 0.31);
            let mut v = [0.0f32; 8];
            for i in 0..8 {
                let wob = if i % 2 == 0 { 0.35 * sin1(a + i as f32 * 0.125) } else { 0.0 };
                let y = self.fdn[i].read((FDN[i] + wob) * sr / 1000.0 - 1.0);
                self.damp[i] += k_damp * (y - self.damp[i]);
                v[i] = self.damp[i] * fb[i];
            }
            let wet = [v[0] - v[2] + v[4] - v[6], v[1] - v[3] + v[5] - v[7]];
            let mut h = 1;
            while h < 8 {
                let mut i = 0;
                while i < 8 { for j in i..i + h { let (p, q) = (v[j], v[j + h]); v[j] = p + q; v[j + h] = p - q; } i += h * 2; }
                h *= 2;
            }
            for i in 0..8 { self.fdn[i].push(x * 0.35 + v[i] * 0.353_553_4); }
            *ol = s[0] + wet[0] * p.reverb;
            *or = s[1] + wet[1] * p.reverb;
        }
    }

    /// Limiteur final : baisse le niveau en douceur, puis arrondit les crêtes restantes. Ne dépasse jamais 1.
    pub fn limit(&mut self, l: &mut f32, r: &mut f32) {
        let pk = l.abs().max(r.abs());
        if !pk.is_finite() { let sr = self.sr; self.lim = 0.0; *l = 0.0; *r = 0.0; self.reset(sr); return; }
        let k = if pk > self.lim { 1.0 / (0.001 * self.sr) } else { 1.0 / (0.18 * self.sr) };
        self.lim += (pk - self.lim) * k.min(1.0);
        let g = if self.lim > 0.75 { 0.75 / self.lim } else { 1.0 };
        *l = soft(*l * g);
        *r = soft(*r * g);
    }
    /// Remet les mémoires à zéro sans allouer.
    fn reset(&mut self, _sr: f32) {
        for d in self.lofi.iter_mut().chain(&mut self.cho).chain(&mut self.rot).chain(&mut self.echo).chain(&mut self.diff).chain(&mut self.fdn).chain([&mut self.pre]) { d.buf.fill(0.0); }
        self.eq = [[0.0; 2]; 2]; self.lp = Default::default(); self.lofi_lp = Default::default(); self.lofi_hp = [0.0; 2]; self.follow = 0.0;
        self.ph = [[0.0; 6]; 2]; self.ph_fb = [0.0; 2]; self.rot_split = 0.0; self.rot_lp = 0.0; self.echo_lp = [0.0; 2]; self.damp = [0.0; 8];
    }
}

/// Transparent sous 0,8 puis saturation douce : ne dépasse jamais 1.
fn soft(x: f32) -> f32 {
    let a = x.abs();
    if a <= 0.8 { x } else { x.signum() * (0.8 + 0.2 * ((a - 0.8) / 0.2).tanh()) }
}
