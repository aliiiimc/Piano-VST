//! Catalogue des sons d'usine : une source (enregistrement ou synthèse) et ses effets.
use crate::synth::{Adsr, Osc, Pair, Sub, Synth, Wave::*, OFF};
use crate::Patch;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Source { Bank(usize), Synth(Synth) }

pub struct Sound { pub id: &'static str, pub name: &'static str, pub family: usize, pub about: &'static str, pub source: Source, pub gain_db: f32, pub patch: Patch }

pub const FAMILIES: [&str; 4] = ["Rhodes", "Claviers vintage", "Pianos acoustiques", "Synthés"];
/// Dossiers des enregistrements ; l'ordre sert d'index à `Source::Bank`.
pub const BANKS: [&str; 7] = ["hugo", "jrhodes", "wurlitzer", "pianet", "cp80", "queue", "droit"];

const P: Patch = Patch::NEUTRAL;
const NOP: Pair = Pair { c: 1.0, m: 1.0, cents: 0.0, level: 0.0, idx: 0.0, vel: 0.0, dc: 1.0, dm: 1.0, rest: 0.0, pan: 0.0 };
const fn saw(semi: f32, level: f32, pan: f32) -> Osc { Osc { wave: Saw, semi, level, pan } }
const fn s(id: &'static str, name: &'static str, family: usize, source: Source, gain_db: f32, about: &'static str, patch: Patch) -> Sound {
    Sound { id, name, family, about, source, gain_db, patch }
}
use Source::{Bank as B, Synth as Y};

pub static SOUNDS: [Sound; 26] = [
    s("hugo", "Hugo Kant", 0, B(0), -1.6, "Rhodes Seventy Three, chaud et rond", Patch { reverb: 0.15, ..P }),
    s("jrhodes", "jRhodes3d", 0, B(1), -2.0, "Rhodes Mark I de 1977, cinq nuances de frappe", Patch { reverb: 0.15, ..P }),
    s("soul", "Soul 70", 0, B(1), -2.5, "Trémolo stéréo de suitcase et grain léger", Patch { trem_depth: 0.55, trem_rate: 0.52, drive: 0.16, bass: 0.58, chorus: 0.12, reverb: 0.16, ..P }),
    s("phaser", "Phaser jazz", 0, B(1), 3.2, "Phaser lent des années 70", Patch { phaser: 0.75, phaser_rate: 0.32, treble: 0.56, reverb: 0.2, delay: 0.08, ..P }),
    s("lofi", "Lo-fi", 0, B(0), -1.2, "Cassette usée, souffle et pleurage", Patch { lofi: 0.68, drive: 0.2, tone: 0.72, reverb: 0.14, reverb_size: 0.3, ..P }),
    s("ambient", "Ambient", 0, B(0), -4.2, "Grande réverbe et échos lointains", Patch { attack: 0.16, chorus: 0.45, delay: 0.4, delay_time: 0.52, delay_fb: 0.55, reverb: 0.6, reverb_size: 0.9, tone: 0.76, release: 0.72, ..P }),
    s("sature", "Saturé", 0, B(1), 3.0, "Ampli poussé, pour les riffs", Patch { drive: 0.62, treble: 0.42, bass: 0.45, tone: 0.8, reverb: 0.12, ..P }),

    s("wurlitzer", "Wurlitzer EP200", 1, B(2), 8.9, "Piano électrique à lames, mordant", Patch { trem_depth: 0.3, trem_rate: 0.56, trem_stereo: false, drive: 0.1, reverb: 0.13, ..P }),
    s("pianet", "Pianet T", 1, B(3), 9.0, "Hohner Pianet, doux et feutré", Patch { chorus: 0.15, reverb: 0.15, ..P }),
    s("cp80", "CP80", 1, B(4), 9.5, "Piano à queue électrique, pop et rock", Patch { chorus: 0.28, reverb: 0.18, ..P }),
    s("clavinet", "Clavinet funk", 1, Y(Synth::Clav { pluck: 0.09, pickup: 0.14, t60: 4.0, bright: 0.85 }), 2.4, "Corde pincée, attaque sèche", Patch { drive: 0.22, treble: 0.6, bass: 0.42, phaser: 0.22, phaser_rate: 0.45, reverb: 0.07, reverb_size: 0.25, ..P }),
    s("fm80", "Piano FM 80", 1, Y(Synth::Fm { rel: 0.35, p: [
        Pair { c: 1.0, m: 1.0, cents: 3.0, level: 0.62, idx: 1.5, vel: 0.75, dc: 2.6, dm: 1.6, rest: 0.15, pan: -0.3 },
        Pair { c: 1.0, m: 1.0, cents: -4.0, level: 0.42, idx: 0.7, vel: 0.5, dc: 3.4, dm: 2.2, rest: 0.3, pan: 0.35 },
        Pair { c: 1.0, m: 14.0, cents: 0.0, level: 0.38, idx: 1.7, vel: 0.85, dc: 0.9, dm: 0.22, rest: 0.0, pan: 0.0 },
        NOP] }), -8.0, "Ballades des années 80, cristallin", Patch { chorus: 0.5, reverb: 0.26, reverb_size: 0.6, ..P }),
    s("orguejazz", "Orgue jazz", 1, Y(Synth::Organ { bars: [0.9, 0.85, 0.9, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0], perc: 0.8, third: true, click: 0.5 }), -4.2, "Trois tirettes et percussion", Patch { leslie: 0.85, drive: 0.08, reverb: 0.13, ..P }),
    s("orguerock", "Orgue rock Leslie", 1, Y(Synth::Organ { bars: [0.9, 0.7, 0.9, 0.75, 0.4, 0.5, 0.3, 0.35, 0.6], perc: 0.0, third: false, click: 0.6 }), -6.7, "Tirettes ouvertes, cabine rapide et saturée", Patch { leslie: 1.0, leslie_fast: true, drive: 0.42, reverb: 0.15, ..P }),

    s("queue", "Piano à queue", 2, B(5), 9.8, "Yamaha C5, quatre nuances de frappe", Patch { reverb: 0.14, reverb_size: 0.55, ..P }),
    s("droit", "Piano droit", 2, B(6), 8.0, "Piano droit intime", Patch { reverb: 0.12, reverb_size: 0.35, ..P }),
    s("feutre", "Piano feutré", 2, B(6), 6.9, "Marteaux étouffés, très doux", Patch { tone: 0.46, attack: 0.05, bass: 0.55, reverb: 0.24, reverb_size: 0.6, ..P }),
    s("pianolofi", "Piano lo-fi", 2, B(6), 10.1, "Vieux vinyle, notes qui flottent", Patch { lofi: 0.8, tone: 0.68, drive: 0.14, reverb: 0.18, ..P }),
    s("pianocine", "Piano cinéma", 2, B(5), 5.0, "Piano à queue dans une très grande salle", Patch { tone: 0.72, attack: 0.03, delay: 0.16, delay_time: 0.6, delay_fb: 0.4, reverb: 0.55, reverb_size: 0.95, release: 0.65, ..P }),

    s("nappe", "Nappe chaude", 3, Y(Synth::Sub(Sub { osc: [saw(-0.07, 0.3, -0.7), saw(0.07, 0.3, 0.7), saw(0.0, 0.25, 0.0), Osc { wave: Pulse(0.4), semi: -12.05, level: 0.22, pan: 0.0 }, OFF],
        noise: 0.006, cut: 750.0, track: 0.4, env: 1.4, vel: 1.2, reso: 0.12, amp: Adsr(0.45, 2.0, 0.85, 1.4), filt: Adsr(0.9, 3.0, 0.5, 1.6), vib: 0.04, mono: false, glide: 0.0 })),
        -3.6, "Large et enveloppante", Patch { chorus: 0.5, reverb: 0.38, reverb_size: 0.75, ..P }),
    s("cordes", "Cordes analogiques", 3, Y(Synth::Sub(Sub { osc: [saw(-0.1, 0.26, -0.9), saw(0.09, 0.26, 0.9), saw(12.04, 0.17, -0.4), saw(11.95, 0.17, 0.4), saw(0.0, 0.16, 0.0)],
        noise: 0.0, cut: 2600.0, track: 0.45, env: 0.6, vel: 0.8, reso: 0.05, amp: Adsr(0.18, 1.5, 0.9, 0.6), filt: Adsr(0.3, 2.0, 0.7, 0.8), vib: 0.07, mono: false, glide: 0.0 })),
        -0.5, "Ensemble à cordes des années 70", Patch { chorus: 0.8, bass: 0.42, reverb: 0.3, reverb_size: 0.65, ..P }),
    s("basse", "Basse ronde", 3, Y(Synth::Sub(Sub { osc: [Osc { wave: Tri, semi: 0.0, level: 0.7, pan: 0.0 }, saw(0.05, 0.28, 0.0), Osc { wave: Pulse(0.5), semi: -12.0, level: 0.3, pan: 0.0 }, OFF, OFF],
        noise: 0.0, cut: 420.0, track: 0.5, env: 2.0, vel: 1.5, reso: 0.15, amp: Adsr(0.003, 1.2, 0.7, 0.12), filt: Adsr(0.002, 0.35, 0.15, 0.15), vib: 0.0, mono: true, glide: 0.04 })),
        2.0, "Une note à la fois, grave et pleine", Patch { drive: 0.12, reverb: 0.02, ..P }),
    s("acide", "Basse acide", 3, Y(Synth::Sub(Sub { osc: [saw(0.0, 0.7, 0.0), OFF, OFF, OFF, OFF],
        noise: 0.0, cut: 330.0, track: 0.35, env: 3.0, vel: 2.0, reso: 0.86, amp: Adsr(0.002, 0.8, 0.6, 0.06), filt: Adsr(0.002, 0.28, 0.05, 0.1), vib: 0.0, mono: true, glide: 0.09 })),
        -0.3, "Filtre résonant qui couine, avec glissé", Patch { drive: 0.4, delay: 0.14, delay_time: 0.3, delay_fb: 0.35, reverb: 0.06, ..P }),
    s("lead", "Lead doux", 3, Y(Synth::Sub(Sub { osc: [saw(-0.05, 0.4, -0.2), saw(0.06, 0.4, 0.2), Osc { wave: Pulse(0.35), semi: 0.0, level: 0.25, pan: 0.0 }, OFF, OFF],
        noise: 0.0, cut: 1300.0, track: 0.6, env: 1.2, vel: 1.3, reso: 0.22, amp: Adsr(0.012, 0.9, 0.8, 0.22), filt: Adsr(0.01, 0.6, 0.4, 0.3), vib: 0.16, mono: true, glide: 0.07 })),
        1.3, "Solo chantant, une note à la fois", Patch { delay: 0.28, delay_time: 0.36, delay_fb: 0.4, reverb: 0.24, reverb_size: 0.6, ..P }),
    s("cloches", "Cloches", 3, Y(Synth::Fm { rel: 1.6, p: [
        Pair { c: 1.0, m: 3.5, cents: 0.0, level: 0.5, idx: 1.6, vel: 0.6, dc: 2.8, dm: 1.4, rest: 0.05, pan: -0.3 },
        Pair { c: 2.0, m: 7.0, cents: 4.0, level: 0.26, idx: 1.0, vel: 0.6, dc: 1.7, dm: 0.7, rest: 0.0, pan: 0.4 },
        Pair { c: 1.0, m: 1.0, cents: -3.0, level: 0.3, idx: 0.3, vel: 0.3, dc: 3.4, dm: 1.0, rest: 0.2, pan: 0.2 },
        NOP] }), -7.1, "Claires et longues", Patch { chorus: 0.2, delay: 0.18, delay_time: 0.45, delay_fb: 0.4, reverb: 0.42, reverb_size: 0.8, ..P }),
    s("pluck", "Synthé pincé", 3, Y(Synth::Sub(Sub { osc: [saw(-0.06, 0.4, -0.6), saw(0.06, 0.4, 0.6), Osc { wave: Pulse(0.5), semi: 12.0, level: 0.16, pan: 0.0 }, OFF, OFF],
        noise: 0.0, cut: 480.0, track: 0.5, env: 3.4, vel: 1.4, reso: 0.25, amp: Adsr(0.002, 1.1, 0.0, 0.35), filt: Adsr(0.002, 0.45, 0.0, 0.3), vib: 0.0, mono: false, glide: 0.0 })),
        6.5, "Attaque nette, pour les arpèges", Patch { chorus: 0.3, delay: 0.3, delay_time: 0.32, delay_fb: 0.45, reverb: 0.26, reverb_size: 0.6, ..P }),
];
pub fn find(id: &str) -> Option<usize> { SOUNDS.iter().position(|s| s.id == id) }
