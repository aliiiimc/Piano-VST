//! Chargement des enregistrements (FLAC 16 bits + `mapping.json`), à la demande.
use serde::Deserialize;
use std::path::{Path, PathBuf};

pub struct Zone {
    pub data: Vec<i16>, pub ch: usize, pub frames: usize, pub rate: f32,
    pub root: u8, pub lo: u8, pub hi: u8, pub lovel: u8, pub hivel: u8,
    pub cents: f32, pub gain: f32, pub start: usize,
    /// Boucle (début, fin) et durée de son extinction en secondes.
    pub repeat: Option<(usize, usize)>, pub t60: f32,
}
impl Zone {
    pub fn vel_gain(&self, v: u8) -> f32 { (v as f32 / 127.0).powi(2) }
}
pub struct Bank { pub name: String, pub credit: String, pub single_layer: bool, pub zones: Vec<Zone>, lo: u8, hi: u8 }
impl Bank {
    pub fn find(&self, n: u8, v: u8) -> Option<usize> {
        // Hors de l'étendue enregistrée, on prolonge la première et la dernière zone.
        let n = n.clamp(self.lo, self.hi);
        self.zones.iter().position(|z| (z.lo..=z.hi).contains(&n) && (z.lovel..=z.hivel).contains(&v))
    }
}

fn one() -> u8 { 1 }
fn max() -> u8 { 127 }
#[derive(Deserialize)]
struct Map { name: String, credit: String, velocity_layers: u8, zones: Vec<MZ> }
#[derive(Deserialize)]
struct MZ { file: String, root_midi: u8, lo: u8, hi: u8, #[serde(default = "one")] lovel: u8,
    #[serde(default = "max")] hivel: u8, tune_cents: f32, gain_db: f32, start_ms: f32,
    #[serde(default, rename = "loop")] repeat: Option<(usize, usize)>, #[serde(default)] loop_t60: f32 }

/// Mac : Contents/Resources/sons ; Windows : dossier « sons » à côté du programme ; pendant le développement : assets.
pub fn sounds_dir() -> PathBuf {
    if let Ok(exe) = std::env::current_exe() {
        let p = if cfg!(target_os = "macos") { exe.parent().and_then(|p| p.parent()).map(|p| p.join("Resources/sons")) } else { exe.parent().map(|p| p.join("sons")) };
        if let Some(p) = p { if p.is_dir() { return p; } }
    }
    PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/assets"))
}

pub fn load(dir: &Path) -> Result<Bank, String> {
    let read = |f: &str| std::fs::read(dir.join(f)).map_err(|_| format!("fichier manquant : {f}"));
    let m: Map = serde_json::from_slice(&read("mapping.json")?).map_err(|e| e.to_string())?;
    let zone = |z: &MZ| -> Result<Zone, String> {
        let mut r = claxon::FlacReader::new(std::io::Cursor::new(read(&z.file)?)).map_err(|e| format!("{} : {e}", z.file))?;
        let i = r.streaminfo();
        if i.bits_per_sample != 16 { return Err(format!("{} : 16 bits attendu", z.file)); }
        let data = r.samples().map(|s| s.map(|v| v as i16)).collect::<Result<Vec<_>, _>>().map_err(|e| format!("{} : {e}", z.file))?;
        let ch = i.channels as usize;
        let repeat = z.repeat.filter(|l| l.0 < l.1 && l.1 + 3 < data.len() / ch && z.loop_t60 > 0.0);
        Ok(Zone { repeat, t60: z.loop_t60, frames: data.len() / ch, data, ch, rate: i.sample_rate as f32, root: z.root_midi, lo: z.lo, hi: z.hi,
            lovel: z.lovel, hivel: z.hivel, cents: z.tune_cents, gain: 10f32.powf(z.gain_db / 20.0),
            start: (z.start_ms * i.sample_rate as f32 / 1000.0) as usize })
    };
    // Décodage réparti sur 4 fils pour un chargement rapide.
    let size = m.zones.len().div_ceil(4).max(1);
    let parts = std::thread::scope(|s| {
        let h: Vec<_> = m.zones.chunks(size).map(|c| s.spawn(move || c.iter().map(zone).collect::<Result<Vec<_>, _>>())).collect();
        h.into_iter().map(|h| h.join().map_err(|_| "chargement interrompu".to_string())?).collect::<Result<Vec<_>, String>>()
    })?;
    let zones: Vec<Zone> = parts.into_iter().flatten().collect();
    let (lo, hi) = (zones.iter().map(|z| z.lo).min().ok_or("aucun son")?, zones.iter().map(|z| z.hi).max().unwrap_or(127));
    Ok(Bank { name: m.name, credit: m.credit, single_layer: m.velocity_layers == 1, zones, lo, hi })
}
