//! Menus : barre du système sur Mac, barre dans la fenêtre sous Windows.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Cmd { Prefs, Credits, Quit, Save, Import, Export, Next, Prev, Favorite, Panic, Full }

#[cfg(target_os = "macos")]
mod os {
    use super::Cmd;
    use muda::{accelerator::{Accelerator, Code, Modifiers as M}, Menu, MenuEvent, MenuItem, PredefinedMenuItem as Pre, Submenu};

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
        pub fn poll(&self, _: &eframe::egui::Context) -> Vec<Cmd> {
            MenuEvent::receiver().try_iter().filter_map(|e| self.ids.iter().find(|i| i.0 == e.id).map(|i| i.1)).collect()
        }
    }
}

#[cfg(not(target_os = "macos"))]
mod os {
    use super::Cmd;
    use eframe::egui::{self, Key, KeyboardShortcut as Keys, Modifiers as M};

    const fn ctrl(k: Key) -> Option<Keys> { Some(Keys::new(M::CTRL, k)) }
    type Item = (&'static str, &'static str, Option<Keys>, Cmd);
    /// Un nom vide trace un trait de séparation.
    const LINE: Item = ("", "", None, Cmd::Panic);
    const MENUS: [(&str, &[Item]); 4] = [
        ("Fichier", &[("Enregistrer le réglage…", "Ctrl+S", ctrl(Key::S), Cmd::Save), LINE, ("Importer des réglages…", "Ctrl+O", ctrl(Key::O), Cmd::Import), ("Exporter mes réglages…", "Ctrl+E", ctrl(Key::E), Cmd::Export),
            LINE, ("Préférences…", "Ctrl+,", ctrl(Key::Comma), Cmd::Prefs), LINE, ("Quitter", "Ctrl+Q", ctrl(Key::Q), Cmd::Quit)]),
        ("Son", &[("Son suivant", "Ctrl+Bas", ctrl(Key::ArrowDown), Cmd::Next), ("Son précédent", "Ctrl+Haut", ctrl(Key::ArrowUp), Cmd::Prev), LINE, ("Ajouter ou retirer des favoris", "Ctrl+D", ctrl(Key::D), Cmd::Favorite),
            LINE, ("Couper les notes", "Ctrl+.", ctrl(Key::Period), Cmd::Panic)]),
        ("Affichage", &[("Plein écran", "F11", Some(Keys::new(M::NONE, Key::F11)), Cmd::Full)]),
        ("Aide", &[("Crédits et licences", "", None, Cmd::Credits)]),
    ];

    pub struct Bar;
    impl Bar {
        pub fn new() -> Result<Self, String> { Ok(Self) }
        /// Raccourcis clavier frappés depuis la dernière image.
        pub fn poll(&self, ctx: &egui::Context) -> Vec<Cmd> {
            // AltGr vaut Ctrl+Alt sous Windows : taper « € » (AltGr+E) ne doit pas ouvrir l'export.
            if ctx.input(|i| i.modifiers.alt) { return vec![]; }
            ctx.input_mut(|i| MENUS.iter().flat_map(|m| m.1).filter(|m| m.2.is_some_and(|k| i.consume_shortcut(&k))).map(|m| m.3).collect())
        }
        /// Dessine la barre et renvoie l'élément choisi.
        pub fn show(&self, ui: &mut egui::Ui) -> Option<Cmd> {
            let mut hit = None;
            egui::menu::bar(ui, |ui| for (title, items) in MENUS {
                ui.menu_button(title, |ui| {
                    ui.set_min_width(260.0);
                    for (name, keys, _, c) in items {
                        if name.is_empty() { ui.separator(); continue; }
                        if ui.add(egui::Button::new(*name).shortcut_text(*keys)).clicked() { hit = Some(*c); ui.close_menu(); }
                    }
                });
            });
            hit
        }
    }
}
pub use os::Bar;

#[cfg(all(test, not(target_os = "macos")))]
mod tests {
    use super::*;
    use eframe::egui::{self, Event, Key, Modifiers as M};
    fn press(key: Key, modifiers: M) -> Vec<Cmd> {
        let ctx = egui::Context::default();
        let events = vec![Event::Key { key, physical_key: None, pressed: true, repeat: false, modifiers }];
        let mut hit = vec![];
        let _ = ctx.run(egui::RawInput { events, modifiers, ..Default::default() }, |ctx| hit = Bar::new().unwrap().poll(ctx));
        hit
    }
    #[test]
    fn shortcuts() {
        let ctrl = M { ctrl: true, command: true, ..M::NONE };
        for (k, c) in [(Key::S, Cmd::Save), (Key::O, Cmd::Import), (Key::E, Cmd::Export), (Key::Comma, Cmd::Prefs), (Key::Q, Cmd::Quit), (Key::ArrowDown, Cmd::Next), (Key::ArrowUp, Cmd::Prev), (Key::D, Cmd::Favorite), (Key::Period, Cmd::Panic)] {
            assert_eq!(press(k, ctrl), [c]);
            // Sans Ctrl, la touche joue une note ; avec AltGr, elle tape un caractère.
            assert_eq!(press(k, M::NONE), []);
            assert_eq!(press(k, M { alt: true, ..ctrl }), []);
        }
        // Sur un clavier français, le point se tape avec Maj.
        assert_eq!(press(Key::Period, M { shift: true, ..ctrl }), [Cmd::Panic]);
        assert_eq!(press(Key::F11, M::NONE), [Cmd::Full]);
    }
}
