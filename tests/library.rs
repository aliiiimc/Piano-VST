use std::{fs, path::PathBuf};
use tine73_engine::{library::Library, sounds::{find, SOUNDS}, Patch, CONTROLS};
fn dir(n: &str) -> PathBuf { let d = std::env::temp_dir().join(format!("tine73-test-{}-{n}", std::process::id())); let _ = fs::remove_dir_all(&d); d }
#[test] fn defaults_are_valid() {
    let l = Library::default();
    for f in &l.favorites { assert!(find(f).is_some(), "{f}"); }
    for k in l.knobs.values() { assert!(k == "volume" || k == "touch" || CONTROLS.iter().any(|c| c.0 == k), "{k}"); }
    // Chaque clé désigne bien le champ du même nom.
    let mut p = Patch::NEUTRAL;
    for (i, v) in p.values().into_iter().enumerate() { *v = i as f32 / 100.0; }
    let j = serde_json::to_value(p).unwrap();
    for (i, c) in CONTROLS.iter().enumerate() { assert!((j[c.0].as_f64().unwrap() - i as f64 / 100.0).abs() < 1e-6, "{}", c.0); }
}
#[test] fn save_and_read_back() {
    let p = dir("relire").join("a/bibliotheque.json");
    let mut l = Library::default();
    l.set_patch(Patch { drive: 0.4, ..l.patch("hugo") });
    l.save_as("Ma soul"); l.save_as("Ma soul");
    assert_eq!(l.presets[1].name, "Ma soul 2"); assert_ne!(l.presets[0].id, l.presets[1].id);
    assert_eq!(l.patch("hugo"), SOUNDS[0].patch);
    l.toggle_favorite("u:1"); l.learn(20, "drive"); l.learn(21, "drive");
    assert_eq!(l.knobs.iter().filter(|k| k.1 == "drive").count(), 1);
    l.save(&p).unwrap(); assert_eq!(Library::load(&p).0.unwrap(), l); l.save(&p).unwrap();
    assert_eq!(fs::read_dir(p.parent().unwrap()).unwrap().count(), 1);
}
#[test] fn edit_update_rename_delete() {
    let mut l = Library::default();
    l.save_as("Test"); let id = l.current.clone();
    l.set_patch(Patch { reverb: 0.9, ..l.patch(&id) }); assert!(l.edits.contains_key(&id));
    l.update(); assert_eq!(l.original(&id).reverb, 0.9); assert!(l.edits.is_empty());
    l.rename(&id, "  "); assert_eq!(l.name(&id), "Test"); l.rename(&id, "Autre"); assert_eq!(l.name(&id), "Autre");
    l.toggle_favorite(&id); l.delete(&id); assert_eq!(l.current, "hugo"); assert!(!l.favorites.contains(&id));
}
#[test] fn broken_file_is_kept_aside() {
    let p = dir("abime").join("bibliotheque.json"); fs::create_dir_all(p.parent().unwrap()).unwrap();
    for _ in 0..2 { fs::write(&p, b"{pas du json").unwrap(); let (l, w) = Library::load(&p); assert!(l.is_none() && w.is_some()); }
    assert_eq!(fs::read_dir(p.parent().unwrap()).unwrap().count(), 2);
    assert!(Library::load(&p).1.is_none());
}
#[test] fn odd_values_are_repaired() {
    let p = dir("valeurs").join("b.json"); fs::create_dir_all(p.parent().unwrap()).unwrap();
    fs::write(&p, r#"{"current":"inconnu","buffer":7,"params":{"volume":50},"favorites":["hugo","rien"],"presets":[{"id":"u:1","name":"x","base":"rien","patch":{}}],"edits":{"hugo":{"drive":-3}}}"#).unwrap();
    let l = Library::load(&p).0.unwrap();
    assert_eq!((l.current.as_str(), l.buffer, l.params.volume, l.favorites.len(), l.presets.len(), l.edits["hugo"].drive), ("hugo", 256, 1.0, 1, 0, 0.0));
}
#[test] fn export_then_import() {
    let p = dir("echange").join("r.json");
    let mut l = Library::default(); l.set_patch(Patch { lofi: 0.7, ..l.patch("hugo") }); l.save_as("Vinyle");
    l.export(&["u:1".into()], &p).unwrap();
    assert_eq!(l.import(&p), Ok(1)); assert_eq!((l.presets[1].name.as_str(), l.presets[1].id.as_str(), l.presets[1].patch.lofi), ("Vinyle 2", "u:2", 0.7));
    fs::write(&p, "{}").unwrap(); assert!(l.import(&p).is_err()); assert_eq!(l.presets.len(), 2);
}
#[test] fn settings_from_1_1() {
    let l = Library::from_v1(Some(r#"{"volume":0.35,"trem_depth":0.2,"trem_rate":0.4,"reverb":0.3,"touch":0.8,"fixed":true}"#), Some("1"));
    assert_eq!((l.current.as_str(), l.params.volume, l.params.touch, l.params.fixed), ("jrhodes", 0.35, 0.8, true));
    assert_eq!((l.patch("jrhodes").trem_depth, l.patch("hugo").reverb), (0.2, 0.3));
    assert_eq!(Library::from_v1(None, None), Library::default());
}
