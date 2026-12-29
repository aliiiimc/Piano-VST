//! Chargement des deux pianos embarqués dans l'exécutable.
use include_dir::{include_dir, Dir};
use serde::Deserialize;

static HUGO: Dir = include_dir!("$CARGO_MANIFEST_DIR/assets/hugo");
static JRHODES: Dir = include_dir!("$CARGO_MANIFEST_DIR/assets/jrhodes");

pub struct Zone {
    pub data: Vec<i16>, pub ch: usize, pub frames: usize, pub rate: f32,
    pub root: u8, pub lo: u8, pub hi: u8, pub lovel: u8, pub hivel: u8,
    pub cents: f32, pub gain: f32, pub start: usize,
}
impl Zone {
    pub fn vel_gain(&self, v: u8) -> f32 { (v as f32 / 127.0).powi(2) }
}
pub struct Bank { pub name: String, pub credit: String, pub single_layer: bool, pub gain: f32, pub zones: Vec<Zone> }
impl Bank {
    pub fn find(&self, n: u8, v: u8) -> Option<usize> {
        // Hors des 73 notes, on prolonge la première et la dernière zone.
        let n = n.clamp(28, 100);
        self.zones.iter().position(|z| (z.lo..=z.hi).contains(&n) && (z.lovel..=z.hivel).contains(&v))
    }
}

fn one() -> u8 { 1 }
fn max() -> u8 { 127 }
#[derive(Deserialize)]
struct Map { name: String, credit: String, velocity_layers: u8, zones: Vec<MZ> }
#[derive(Deserialize)]
struct MZ { file: String, root_midi: u8, lo: u8, hi: u8, #[serde(default = "one")] lovel: u8,
    #[serde(default = "max")] hivel: u8, tune_cents: f32, gain_db: f32, start_ms: f32 }

fn load(dir: &Dir, gain: f32) -> Result<Bank, String> {
    let get = |f: &str| dir.get_file(f).map(|x| x.contents()).ok_or(format!("fichier manquant : {f}"));
    let m: Map = serde_json::from_slice(get("mapping.json")?).map_err(|e| e.to_string())?;
    let mut zones = Vec::new();
    for z in m.zones {
        let mut r = claxon::FlacReader::new(get(&z.file)?).map_err(|e| e.to_string())?;
        let i = r.streaminfo();
        if i.bits_per_sample != 16 { return Err(format!("{} : 16 bits attendu", z.file)); }
        let data = r.samples().map(|s| s.map(|v| v as i16)).collect::<Result<Vec<_>, _>>().map_err(|e| e.to_string())?;
        let ch = i.channels as usize;
        zones.push(Zone { frames: data.len() / ch, data, ch, rate: i.sample_rate as f32, root: z.root_midi, lo: z.lo, hi: z.hi,
            lovel: z.lovel, hivel: z.hivel, cents: z.tune_cents, gain: 10f32.powf(z.gain_db / 20.0),
            start: (z.start_ms * i.sample_rate as f32 / 1000.0) as usize });
    }
    Ok(Bank { name: m.name, credit: m.credit, single_layer: m.velocity_layers == 1, gain, zones })
}

/// Piano 0 : Hugo Kant ; piano 1 : jRhodes3d.
pub fn load_all() -> Result<Vec<Bank>, String> {
    std::thread::scope(|s| {
        let a = s.spawn(|| load(&HUGO, 0.8));
        let b = s.spawn(|| load(&JRHODES, 0.72));
        Ok(vec![a.join().map_err(|_| "chargement interrompu")??, b.join().map_err(|_| "chargement interrompu")??])
    })
}
