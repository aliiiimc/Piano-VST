//! Bibliothèque de l'utilisateur : réglages, favoris, préréglages et préférences, enregistrés sur le disque.
use crate::{sounds::{self, SOUNDS}, Params, Patch};
use serde::{Deserialize, Serialize};
use std::{collections::BTreeMap, fs, io::Write, path::{Path, PathBuf}};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Preset { pub id: String, pub name: String, /// Son d'usine de départ.
    pub base: String, pub patch: Patch }

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Library {
    pub params: Params,
    /// Identifiant du son choisi : son d'usine, ou « u: » suivi d'un numéro.
    pub current: String,
    /// Réglages modifiés mais pas encore enregistrés sous un nom.
    pub edits: BTreeMap<String, Patch>,
    pub presets: Vec<Preset>,
    pub favorites: Vec<String>,
    /// Numéro de potard (CC) -> réglage.
    pub knobs: BTreeMap<u8, String>,
    pub buffer: u32,
    pub output: Option<String>,
    pub midi: Option<String>,
}
impl Default for Library {
    fn default() -> Self {
        let k = ["volume", "trem_depth", "trem_rate", "reverb", "touch", "tone", "chorus", "delay"];
        Self { params: Params::default(), current: "hugo".into(), edits: BTreeMap::new(), presets: vec![],
            favorites: ["hugo", "jrhodes", "wurlitzer", "clavinet", "orguejazz", "queue", "nappe", "basse"].map(String::from).to_vec(),
            knobs: k.iter().enumerate().map(|(i, k)| (70 + i as u8, k.to_string())).collect(), buffer: 256, output: None, midi: None }
    }
}

#[derive(Serialize, Deserialize)]
struct Export { format: String, version: u32, presets: Vec<Preset> }
const FORMAT: &str = "tine73-reglages";

impl Library {
    pub fn default_path() -> PathBuf {
        let dir = if cfg!(windows) { PathBuf::from(std::env::var_os("APPDATA").unwrap_or_default()) }
            else { PathBuf::from(std::env::var_os("HOME").unwrap_or_default()).join("Library/Application Support") };
        dir.join("Tine73").join("bibliotheque.json")
    }
    /// Lit la bibliothèque. Un fichier illisible est mis de côté, jamais effacé.
    pub fn load(p: &Path) -> (Option<Self>, Option<String>) {
        let Ok(b) = fs::read(p) else { return (None, None) };
        match serde_json::from_slice::<Self>(&b) {
            Ok(l) => (Some(l.sane()), None),
            Err(_) => {
                let mut aside = p.with_extension("abime.json");
                let mut n = 2;
                while aside.exists() { aside = p.with_extension(format!("abime{n}.json")); n += 1; }
                let _ = fs::rename(p, &aside);
                (None, Some(format!("Tes réglages étaient illisibles. L'ancien fichier est gardé ici : {}", aside.display())))
            }
        }
    }
    /// Écrit à côté puis remplace : une coupure n'abîme pas le fichier.
    pub fn save(&self, p: &Path) -> Result<(), String> {
        write(p, &serde_json::to_vec_pretty(self).map_err(|e| e.to_string())?)
    }
    fn sane(mut self) -> Self {
        let f = |x: f32, d: f32| if x.is_finite() { x.clamp(0.0, 1.0) } else { d };
        self.params.volume = f(self.params.volume, 0.7);
        self.params.touch = f(self.params.touch, 0.5);
        self.presets.retain(|p| sounds::find(&p.base).is_some());
        for p in &mut self.presets { p.patch = p.patch.sane(); }
        for p in self.edits.values_mut() { *p = p.sane(); }
        let ok: Vec<String> = self.presets.iter().map(|p| p.id.clone()).collect();
        let known = |id: &String| sounds::find(id).is_some() || ok.contains(id);
        self.favorites.retain(known);
        self.edits.retain(|k, _| known(k));
        if !known(&self.current) { self.current = "hugo".into(); }
        if ![64, 128, 256, 512, 1024, 2048, 4096].contains(&self.buffer) { self.buffer = 256; }
        self
    }
    /// Reprend les réglages de la version 1.1.
    pub fn from_v1(params: Option<&str>, piano: Option<&str>) -> Self {
        let mut l = Self::default();
        if piano == Some("1") { l.current = "jrhodes".into(); }
        #[derive(Deserialize)]
        struct Old { volume: f32, trem_depth: f32, trem_rate: f32, reverb: f32, #[serde(default)] touch: Option<f32>, #[serde(default)] fixed: bool }
        if let Some(o) = params.and_then(|s| serde_json::from_str::<Old>(s).ok()) {
            l.params = Params { volume: o.volume, touch: o.touch.unwrap_or(0.5), fixed: o.fixed };
            for id in ["hugo", "jrhodes"] { l.set_patch_of(id, Patch { trem_depth: o.trem_depth, trem_rate: o.trem_rate, reverb: o.reverb, ..l.original(id) }); }
        }
        l.sane()
    }

    pub fn preset(&self, id: &str) -> Option<&Preset> { self.presets.iter().find(|p| p.id == id) }
    /// Index du son d'usine utilisé par `id`.
    pub fn sound(&self, id: &str) -> usize { sounds::find(self.preset(id).map_or(id, |p| &p.base)).unwrap_or(0) }
    pub fn name(&self, id: &str) -> String { self.preset(id).map_or_else(|| SOUNDS[self.sound(id)].name.to_string(), |p| p.name.clone()) }
    /// Réglage d'origine, avant modification.
    pub fn original(&self, id: &str) -> Patch { self.preset(id).map_or_else(|| SOUNDS[self.sound(id)].patch, |p| p.patch) }
    pub fn patch(&self, id: &str) -> Patch { self.edits.get(id).copied().unwrap_or_else(|| self.original(id)) }
    pub fn set_patch_of(&mut self, id: &str, p: Patch) { if p == self.original(id) { self.edits.remove(id); } else { self.edits.insert(id.into(), p); } }
    pub fn set_patch(&mut self, p: Patch) { let id = self.current.clone(); self.set_patch_of(&id, p); }

    fn new_id(&self) -> String {
        let n = self.presets.iter().filter_map(|p| p.id.strip_prefix("u:")?.parse::<u64>().ok()).max().unwrap_or(0);
        format!("u:{}", n + 1)
    }
    fn free_name(&self, name: &str) -> String {
        let name = match name.trim() { "" => "Sans nom", n => n };
        let used = |n: &str| self.presets.iter().any(|p| p.name == n);
        if !used(name) { return name.into(); }
        (2..).map(|i| format!("{name} {i}")).find(|n| !used(n)).unwrap()
    }
    /// Enregistre le son actuel sous un nouveau nom et le choisit.
    pub fn save_as(&mut self, name: &str) {
        let cur = self.current.clone();
        let p = Preset { id: self.new_id(), name: self.free_name(name), base: SOUNDS[self.sound(&cur)].id.into(), patch: self.patch(&cur) };
        self.edits.remove(&cur);
        self.current = p.id.clone();
        self.presets.push(p);
    }
    /// Enregistre les modifications dans le préréglage actuel.
    pub fn update(&mut self) {
        let id = self.current.clone();
        if let Some(e) = self.edits.remove(&id) {
            match self.presets.iter_mut().find(|p| p.id == id) { Some(p) => p.patch = e, None => { self.edits.insert(id, e); } }
        }
    }
    pub fn rename(&mut self, id: &str, name: &str) {
        if name.trim().is_empty() || self.preset(id).is_some_and(|p| p.name == name.trim()) { return; }
        let n = self.free_name(name);
        if let Some(p) = self.presets.iter_mut().find(|p| p.id == id) { p.name = n; }
    }
    pub fn delete(&mut self, id: &str) {
        let Some(p) = self.preset(id).cloned() else { return };
        self.presets.retain(|p| p.id != id);
        self.favorites.retain(|f| f != id);
        self.edits.remove(id);
        if self.current == id { self.current = p.base; }
    }
    pub fn toggle_favorite(&mut self, id: &str) {
        if self.favorites.iter().any(|f| f == id) { self.favorites.retain(|f| f != id) } else { self.favorites.push(id.into()) }
    }
    /// Associe un potard à un réglage ; un réglage n'a qu'un seul potard.
    pub fn learn(&mut self, cc: u8, key: &str) { self.knobs.retain(|_, k| k != key); self.knobs.insert(cc, key.into()); }

    pub fn export(&self, ids: &[String], p: &Path) -> Result<(), String> {
        let presets = ids.iter().map(|id| Preset { id: id.clone(), name: self.name(id), base: SOUNDS[self.sound(id)].id.into(), patch: self.patch(id) }).collect();
        write(p, &serde_json::to_vec_pretty(&Export { format: FORMAT.into(), version: 1, presets }).map_err(|e| e.to_string())?)
    }
    /// Ajoute les préréglages d'un fichier, sans jamais remplacer les tiens. Renvoie le nombre ajouté.
    pub fn import(&mut self, p: &Path) -> Result<usize, String> {
        if fs::metadata(p).map_err(|e| e.to_string())?.len() > 5_000_000 { return Err("fichier trop gros".into()); }
        let e: Export = serde_json::from_slice(&fs::read(p).map_err(|e| e.to_string())?).map_err(|_| "ce n'est pas un fichier de réglages Tine73")?;
        if e.format != FORMAT { return Err("ce n'est pas un fichier de réglages Tine73".into()); }
        let mut n = 0;
        for q in e.presets.into_iter().filter(|q| sounds::find(&q.base).is_some()).take(500) {
            let name: String = q.name.chars().filter(|c| !c.is_control()).take(60).collect();
            self.presets.push(Preset { id: self.new_id(), name: self.free_name(&name), base: q.base, patch: q.patch.sane() });
            n += 1;
        }
        if n == 0 { Err("aucun réglage utilisable dans ce fichier".into()) } else { Ok(n) }
    }
}

fn write(p: &Path, b: &[u8]) -> Result<(), String> {
    if let Some(d) = p.parent() { fs::create_dir_all(d).map_err(|e| e.to_string())?; }
    let tmp = p.with_extension("tmp");
    let r = fs::File::create(&tmp).and_then(|mut f| { f.write_all(b)?; f.sync_all() }).and_then(|_| fs::rename(&tmp, p));
    r.map_err(|e| e.to_string())
}
