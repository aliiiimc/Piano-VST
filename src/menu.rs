//! Barre de menus du Mac.
use muda::{accelerator::{Accelerator, Code, Modifiers as M}, Menu, MenuEvent, MenuItem, PredefinedMenuItem as Pre, Submenu};

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Cmd { Prefs, Credits, Quit, Save, Import, Export, Next, Prev, Favorite, Panic, Full }

pub struct Bar { _menu: Menu, ids: Vec<(muda::MenuId, Cmd)> }
impl Bar {
    pub fn new() -> Result<Self, muda::Error> {
        let mut ids = vec![];
        let mut item = |t: &str, k: Option<(M, Code)>, c: Cmd| { let i = MenuItem::new(t, true, k.map(|(m, k)| Accelerator::new(m, k))); ids.push((i.id().clone(), c)); i };
        let cmd = M::META;
        let app = Submenu::with_items("Tine73", true, &[
            &item("Crédits et licences", None, Cmd::Credits), &Pre::separator(),
            &item("Préférences…", Some((cmd, Code::Comma)), Cmd::Prefs), &Pre::separator(),
            &Pre::hide(Some("Masquer Tine73")), &Pre::hide_others(Some("Masquer les autres")), &Pre::separator(),
            &item("Quitter Tine73", Some((cmd, Code::KeyQ)), Cmd::Quit)])?;
        let file = Submenu::with_items("Fichier", true, &[
            &item("Enregistrer le réglage…", Some((cmd, Code::KeyS)), Cmd::Save), &Pre::separator(),
            &item("Importer des réglages…", Some((cmd, Code::KeyO)), Cmd::Import), &item("Exporter mes réglages…", Some((cmd, Code::KeyE)), Cmd::Export)])?;
        let sound = Submenu::with_items("Son", true, &[
            &item("Son suivant", Some((cmd, Code::ArrowDown)), Cmd::Next), &item("Son précédent", Some((cmd, Code::ArrowUp)), Cmd::Prev), &Pre::separator(),
            &item("Ajouter ou retirer des favoris", Some((cmd, Code::KeyD)), Cmd::Favorite), &Pre::separator(),
            &item("Couper les notes", Some((cmd, Code::Period)), Cmd::Panic)])?;
        let win = Submenu::with_items("Fenêtre", true, &[&Pre::minimize(Some("Placer dans le Dock")), &item("Plein écran", Some((cmd | M::CONTROL, Code::KeyF)), Cmd::Full)])?;
        let menu = Menu::with_items(&[&app, &file, &sound, &win])?;
        menu.init_for_nsapp();
        Ok(Self { _menu: menu, ids })
    }
    pub fn poll(&self) -> Vec<Cmd> {
        MenuEvent::receiver().try_iter().filter_map(|e| self.ids.iter().find(|i| i.0 == e.id).map(|i| i.1)).collect()
    }
}
