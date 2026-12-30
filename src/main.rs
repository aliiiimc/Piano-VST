#![allow(non_snake_case)]
// Windows : pas de fenêtre de console derrière l'application.
#![cfg_attr(windows, windows_subsystem = "windows")]
mod audio;
mod menu;
mod midi;
mod platform;
mod widgets;
use crossbeam_channel::{bounded, Receiver, Sender};
use eframe::egui::{self, vec2, Color32, Frame, Margin, RichText, Stroke};
use menu::Cmd;
use std::{path::PathBuf, sync::{atomic::{AtomicU8, Ordering::Relaxed}, Arc}, time::{Duration, Instant}};
use tine73_engine::{bank::{self, Bank}, library::Library, sounds::{Source, BANKS, FAMILIES, SOUNDS}, Msg, Patch, CONTROLS};
use widgets::*;

enum Dialog { None, Save(String), Rename(String, String), Delete(String), Prefs, Credits }

struct App {
    lib: Library, path: PathBuf, saved: Library, changed: Option<Instant>,
    tx: Sender<Msg>, audio: Result<audio::Audio, String>, retry: Instant, meter: Arc<audio::Meter>, level: f32, outputs: Vec<String>, default_out: Option<String>,
    midi: midi::Midi, keys: midi::Keys, ui_tx: Sender<midi::Ui>, ui_rx: Receiver<midi::Ui>,
    banks: [Option<Arc<Bank>>; BANKS.len()], loading: [bool; BANKS.len()], bank_tx: Sender<(usize, Result<Bank, String>)>, bank_rx: Receiver<(usize, Result<Bank, String>)>,
    menu: Option<menu::Bar>, dialog: Dialog, fresh: bool, search: String, learn: Option<&'static str>, notice: Option<(String, Instant)>,
    mouse: Option<u8>, octave: i32, typed: Vec<(egui::Key, u8)>,
}

impl App {
    fn new(cc: &eframe::CreationContext) -> Self {
        style(&cc.egui_ctx);
        // Au premier lancement, on oublie la petite fenêtre de la 1.1.
        if cfg!(target_os = "macos") && !Library::default_path().exists() { cc.egui_ctx.send_viewport_cmd(egui::ViewportCommand::InnerSize(vec2(1180.0, 780.0))); cc.egui_ctx.send_viewport_cmd(egui::ViewportCommand::OuterPosition(egui::pos2(130.0, 50.0))); }
        let path = Library::default_path();
        let (lib, warn) = Library::load(&path);
        let first = lib.is_none();
        let lib = lib.unwrap_or_else(|| {
            let g = |k: &str| cc.storage.and_then(|s| s.get_string(k));
            Library::from_v1(g("params").as_deref(), g("piano").as_deref())
        });
        let (tx, _) = bounded(1);
        let (ui_tx, ui_rx) = bounded(1024);
        let (bank_tx, bank_rx) = bounded(32);
        let mut a = App { saved: if first { Library { current: String::new(), ..lib.clone() } } else { lib.clone() }, lib, path, changed: Some(Instant::now()), tx, audio: Err(String::new()), retry: Instant::now(), meter: Default::default(), level: 0.0, outputs: vec![], default_out: None,
            midi: midi::Midi::new(), keys: Arc::new(std::array::from_fn(|_| AtomicU8::new(0))), ui_tx, ui_rx, banks: Default::default(), loading: Default::default(), bank_tx, bank_rx,
            menu: menu::Bar::new().ok(), dialog: Dialog::None, fresh: false, search: String::new(), learn: None, notice: warn.map(|w| (w, Instant::now())), mouse: None, octave: 0, typed: vec![] };
        a.open_audio();
        a.scan(&cc.egui_ctx);
        a.sync(&cc.egui_ctx);
        a
    }
    /// Taille du tampon audio : celle demandée sur Mac, celle constatée sous Windows, qui impose la sienne.
    fn latency(&self, a: &audio::Audio) -> Option<u32> {
        if cfg!(target_os = "macos") { a.buffer } else { Some(self.meter.frames.load(Relaxed)).filter(|n| *n > 0) }
    }
    fn say(&mut self, s: impl Into<String>) { self.notice = Some((s.into(), Instant::now())); }
    fn send(&self, m: Msg) { let _ = self.tx.try_send(m); }
    fn panic(&mut self) { self.send(Msg::Panic); for k in self.keys.iter() { k.store(0, Relaxed); } }

    fn open_audio(&mut self) {
        self.audio = Err(String::new());
        self.meter.lost.store(false, Relaxed);
        self.meter.frames.store(0, Relaxed);
        self.retry = Instant::now();
        let (tx, rx) = bounded(1024);
        self.outputs = audio::outputs();
        self.default_out = audio::default_output();
        self.audio = audio::open(self.lib.output.as_deref(), self.lib.buffer, rx, self.meter.clone());
        self.tx = tx;
        for k in self.keys.iter() { k.store(0, Relaxed); }
        self.midi.drop_link(); // reconnecté sur le nouveau canal
        for (i, b) in self.banks.iter().enumerate() { if let Some(b) = b { self.send(Msg::Bank(i, b.clone())); } }
        self.send(Msg::Params(self.lib.params));
        let id = self.lib.current.clone();
        self.send(Msg::Sound(self.lib.sound(&id), self.lib.patch(&id)));
    }
    fn scan(&mut self, ctx: &egui::Context) {
        if self.midi.scan(self.lib.midi.as_deref(), &self.tx, &self.ui_tx, &self.keys, ctx) { self.panic(); }
    }
    /// Envoie le son choisi au moteur, après avoir chargé ses enregistrements si besoin.
    fn sync(&mut self, ctx: &egui::Context) {
        let id = self.lib.current.clone();
        let i = self.lib.sound(&id);
        if let Source::Bank(b) = SOUNDS[i].source {
            if self.banks[b].is_none() {
                if !self.loading[b] {
                    self.loading[b] = true;
                    let (tx, ctx) = (self.bank_tx.clone(), ctx.clone());
                    std::thread::spawn(move || { let _ = tx.send((b, bank::load(&bank::sounds_dir().join(BANKS[b])))); ctx.request_repaint(); });
                }
                return;
            }
        }
        self.send(Msg::Sound(i, self.lib.patch(&id)));
    }
    fn select(&mut self, id: &str, ctx: &egui::Context) {
        if self.lib.current != id { self.lib.current = id.into(); self.sync(ctx); }
    }
    fn step(&mut self, d: isize, ctx: &egui::Context) {
        let ids: Vec<String> = self.lib.presets.iter().map(|p| p.id.clone()).chain(SOUNDS.iter().map(|s| s.id.to_string())).collect();
        let i = ids.iter().position(|i| *i == self.lib.current).unwrap_or(0) as isize;
        self.select(&ids[(i + d).rem_euclid(ids.len() as isize) as usize], ctx);
    }
    fn value(&self, key: &str) -> f32 {
        match key { "volume" => self.lib.params.volume, "touch" => self.lib.params.touch,
            _ => { let mut p = self.lib.patch(&self.lib.current); CONTROLS.iter().position(|c| c.0 == key).map_or(0.0, |i| *p.values()[i]) } }
    }
    fn set(&mut self, key: &str, v: f32) {
        match key {
            "volume" => { self.lib.params.volume = v; self.send(Msg::Params(self.lib.params)); }
            "touch" => { self.lib.params.touch = v; self.send(Msg::Params(self.lib.params)); }
            _ => if let Some(i) = CONTROLS.iter().position(|c| c.0 == key) {
                let mut p = self.lib.patch(&self.lib.current);
                *p.values()[i] = v;
                self.set_patch(p);
            }
        }
    }
    fn set_patch(&mut self, p: Patch) { self.lib.set_patch(p); if self.ready() { self.send(Msg::Patch(p)); } }
    /// Vrai quand le moteur joue bien le son affiché.
    fn ready(&self) -> bool { match SOUNDS[self.lib.sound(&self.lib.current)].source { Source::Bank(b) => self.banks[b].is_some(), _ => true } }

    fn events(&mut self, ctx: &egui::Context) {
        while let Ok((i, r)) = self.bank_rx.try_recv() {
            self.loading[i] = false;
            match r {
                Ok(b) => { let b = Arc::new(b); self.send(Msg::Bank(i, b.clone())); self.banks[i] = Some(b); self.sync(ctx); }
                Err(e) => self.say(format!("Ce son n'a pas pu être chargé ({e}). Réinstalle Tine73.")),
            }
        }
        while let Ok(e) = self.ui_rx.try_recv() {
            match e {
                midi::Ui::Knob(cc, v) => {
                    if let Some(k) = self.learn.take() { self.lib.learn(cc, k); }
                    if let Some(k) = self.lib.knobs.get(&cc).cloned() { self.set(&k, v); }
                }
                midi::Ui::Pad(n) => if let Some(id) = n.checked_sub(36).and_then(|i| self.lib.favorites.get(i as usize)).cloned() { self.select(&id, ctx); },
                midi::Ui::Program(n) => if let Some(s) = SOUNDS.get(n as usize) { self.select(s.id, ctx); },
            }
        }
        for c in self.menu.as_ref().map(|m| m.poll(ctx)).unwrap_or_default() { self.command(c, ctx); }
        if (self.meter.lost.load(Relaxed) || self.audio.is_err()) && self.retry.elapsed() > Duration::from_secs(3) { self.open_audio(); }
        if self.midi.due() {
            self.scan(ctx);
            // Casque branché ou débranché : on suit la sortie du système.
            if self.lib.output.is_none() && self.audio.is_ok() && audio::default_output() != self.default_out { self.open_audio(); }
        }
        if self.lib != self.saved && self.changed.is_none() { self.changed = Some(Instant::now()); }
        if self.changed.is_some_and(|t| t.elapsed() > Duration::from_millis(600)) { self.store(); }
        if self.notice.as_ref().is_some_and(|n| n.1.elapsed() > Duration::from_secs(9)) { self.notice = None; }
    }
    fn store(&mut self) {
        self.changed = None;
        if self.lib == self.saved { return; }
        match self.lib.save(&self.path) { Ok(()) => self.saved = self.lib.clone(), Err(e) => self.say(format!("Réglages non enregistrés : {e}")) }
    }
    fn command(&mut self, c: Cmd, ctx: &egui::Context) {
        match c {
            Cmd::Prefs => { self.outputs = audio::outputs(); self.dialog = Dialog::Prefs; }
            Cmd::Credits => self.dialog = Dialog::Credits,
            Cmd::Quit => ctx.send_viewport_cmd(egui::ViewportCommand::Close),
            Cmd::Save => { self.dialog = Dialog::Save(self.lib.name(&self.lib.current)); self.fresh = true; }
            Cmd::Next => self.step(1, ctx),
            Cmd::Prev => self.step(-1, ctx),
            Cmd::Favorite => { let id = self.lib.current.clone(); self.lib.toggle_favorite(&id); }
            Cmd::Panic => self.panic(),
            Cmd::Full => { let f = ctx.input(|i| i.viewport().fullscreen.unwrap_or(false)); ctx.send_viewport_cmd(egui::ViewportCommand::Fullscreen(!f)); }
            Cmd::Import => if let Some(p) = rfd::FileDialog::new().set_title("Importer des réglages").add_filter("Réglages Tine73", &["json"]).pick_file() {
                match self.lib.import(&p) { Ok(n) => self.say(if n == 1 { "1 réglage ajouté dans « Mes réglages ».".into() } else { format!("{n} réglages ajoutés dans « Mes réglages ».") }), Err(e) => self.say(format!("Import impossible : {e}.")) }
            },
            Cmd::Export => {
                if self.lib.presets.is_empty() { self.say(format!("Enregistre d'abord un réglage ({}), puis exporte-le.", platform::SAVE_KEY)); return; }
                if let Some(p) = rfd::FileDialog::new().set_title("Exporter mes réglages").set_file_name("Mes réglages Tine73.json").save_file() {
                    let ids: Vec<String> = self.lib.presets.iter().map(|p| p.id.clone()).collect();
                    match self.lib.export(&ids, &p) { Ok(()) => self.say("Réglages exportés."), Err(e) => self.say(format!("Export impossible : {e}")) }
                }
            }
        }
    }

    fn note(&self, n: u8, v: u8) {
        self.keys[n as usize].store(v, Relaxed);
        self.send(if v > 0 { Msg::On(n, v) } else { Msg::Off(n) });
    }
    fn typing(&mut self, ctx: &egui::Context) {
        use egui::Key::*;
        // Rangées physiques en disposition AZERTY.
        const MAP: [(egui::Key, i32); 13] = [(Q, 0), (Z, 1), (S, 2), (E, 3), (D, 4), (F, 5), (T, 6), (G, 7), (Y, 8), (H, 9), (U, 10), (J, 11), (K, 12)];
        let (events, focused) = ctx.input(|i| (i.events.clone(), i.focused));
        let busy = ctx.memory(|m| m.focused().is_some()) && ctx.wants_keyboard_input();
        for e in events {
            let egui::Event::Key { key, pressed, repeat: false, modifiers, .. } = e else { continue };
            let free = !busy && !modifiers.command && !modifiers.ctrl;
            if pressed && free && key == W { self.octave = (self.octave - 1).max(-2); }
            if pressed && free && key == X { self.octave = (self.octave + 1).min(2); }
            if let Some((_, s)) = MAP.iter().find(|(k, _)| *k == key) {
                if pressed && free {
                    let n = (60 + self.octave * 12 + s) as u8;
                    self.typed.push((key, n));
                    self.note(n, 90);
                } else if !pressed { if let Some(i) = self.typed.iter().position(|(k, _)| *k == key) { let n = self.typed.remove(i).1; self.note(n, 0); } }
            }
        }
        if !focused || busy { for (_, n) in std::mem::take(&mut self.typed) { self.note(n, 0); } }
    }
    fn mouse(&mut self, ui: &egui::Ui, keys: &[(u8, egui::Rect)]) {
        // On lit chaque événement, et non l'état en fin d'image : un tapotement sur le trackpad
        // peut commencer et finir entre deux images.
        let layer = ui.layer_id();
        let hit = |q: egui::Pos2| keys.iter().filter(|k| black(k.0)).chain(keys.iter().filter(|k| !black(k.0))).find(|k| k.1.contains(q))
            .map(|k| (k.0, (40.0 + 80.0 * (q.y - k.1.top()) / k.1.height()) as u8));
        for e in ui.input(|i| i.events.clone()) {
            match e {
                egui::Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed: true, .. } if ui.ctx().layer_id_at(pos).map_or(true, |l| l == layer) => {
                    if let Some(n) = self.mouse.take() { self.note(n, 0); }
                    if let Some((n, v)) = hit(pos) { self.note(n, v); self.mouse = Some(n); }
                }
                egui::Event::PointerButton { button: egui::PointerButton::Primary, pressed: false, .. } | egui::Event::PointerGone | egui::Event::WindowFocused(false) => if let Some(n) = self.mouse.take() { self.note(n, 0); },
                egui::Event::PointerMoved(pos) => if let (Some(old), Some((n, v))) = (self.mouse, hit(pos)) { if n != old { self.note(old, 0); self.note(n, v); self.mouse = Some(n); } },
                _ => {}
            }
        }
    }

    /// Un potard relié à un réglage.
    fn control(&mut self, ui: &mut egui::Ui, key: &'static str, label: &str, hue: Color32) {
        let mut v = self.value(key);
        let cur = self.lib.current.clone();
        let mut orig = self.lib.original(&cur);
        let reset = match key { "volume" => 0.7, "touch" => 0.5, _ => *orig.values()[CONTROLS.iter().position(|c| c.0 == key).unwrap()] };
        let text = match key {
            "bass" | "treble" => format!("{:+.0} dB", (v - 0.5) * 24.0),
            "trem_rate" => format!("{:.1} Hz", 0.5 + v * 8.5),
            "phaser_rate" => format!("{:.2} Hz", 0.08 * 2f32.powf(v * 6.0)),
            "delay_time" => format!("{:.0} ms", 60.0 + 840.0 * v),
            "release" => format!("x {:.1}", 8f32.powf(v * 2.0 - 1.0)),
            _ => format!("{:.0} %", v * 100.0),
        };
        let cc = self.lib.knobs.iter().find(|k| k.1 == key).map(|k| *k.0);
        let r = knob(ui, &mut v, Knob { label, text, hue, reset, center: matches!(key, "bass" | "treble" | "release"), cc, learning: self.learn == Some(key) });
        if r.changed() { self.set(key, v); }
        r.context_menu(|ui| {
            if ui.button("Associer un potard").clicked() { self.learn = Some(key); ui.close_menu(); }
            if cc.is_some() && ui.button("Retirer le potard").clicked() { self.lib.knobs.retain(|_, k| k != key); ui.close_menu(); }
        });
    }
    fn row(&mut self, ui: &mut egui::Ui, id: &str, pad: Option<usize>) {
        let on = self.lib.current == id;
        let hue = HUES[SOUNDS[self.lib.sound(id)].family];
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 4.0;
            let fav = self.lib.favorites.iter().any(|f| f == id);
            let w = ui.available_width() - 28.0;
            let (r, resp) = ui.allocate_exact_size(vec2(w, 28.0), egui::Sense::click());
            let p = ui.painter();
            if on { p.rect_filled(r, 7.0, hue); } else if resp.hovered() { p.rect_filled(r, 7.0, CARD); }
            let name = self.lib.name(id);
            let col = if on { Color32::from_rgb(28, 22, 18) } else { TEXT };
            let mut job = egui::text::LayoutJob::simple_singleline(name.clone(), if on { bold(14.0) } else { egui::FontId::proportional(14.0) }, col);
            job.wrap = egui::text::TextWrapping::truncate_at_width(r.width() - if pad.is_some() { 58.0 } else { 20.0 });
            let g = p.layout_job(job);
            p.galley(egui::pos2(r.left() + 10.0, r.center().y - g.size().y / 2.0), g, col);
            if let Some(n) = pad { p.text(egui::pos2(r.right() - 9.0, r.center().y), egui::Align2::RIGHT_CENTER, format!("Pad {}", n + 1), egui::FontId::proportional(11.5), if on { col } else { SOFT }); }
            resp.widget_info(|| egui::WidgetInfo::selected(egui::WidgetType::SelectableLabel, true, on, &name));
            if resp.clicked() { self.select(id, ui.ctx()); }
            if star(ui, fav, hue).clicked() { self.lib.toggle_favorite(id); }
        });
    }
    fn sidebar(&mut self, ui: &mut egui::Ui) {
        ui.add(egui::TextEdit::singleline(&mut self.search).hint_text("Rechercher un son").desired_width(f32::INFINITY).margin(vec2(10.0, 7.0)));
        ui.add_space(4.0);
        let q = plain(&self.search);
        egui::ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 2.0;
            let title = |ui: &mut egui::Ui, t: &str, c: Color32| { ui.add_space(10.0); ui.label(RichText::new(t).font(bold(13.0)).color(c)); ui.add_space(2.0); };
            let mut any = false;
            if q.is_empty() {
                title(ui, "Favoris", SOFT);
                if self.lib.favorites.is_empty() { ui.label(RichText::new("Clique sur une étoile pour jouer un son avec les pads.").small().color(SOFT)); }
                for (i, id) in self.lib.favorites.clone().iter().enumerate() { ui.push_id(("fav", i), |ui| self.row(ui, id, (i < 16).then_some(i))); }
            }
            let mine: Vec<String> = self.lib.presets.iter().filter(|p| q.is_empty() || plain(&p.name).contains(&q)).map(|p| p.id.clone()).collect();
            if !mine.is_empty() { any = true; title(ui, "Mes réglages", SOFT); for id in &mine { self.row(ui, id, None); } }
            for (f, name) in FAMILIES.iter().enumerate() {
                let ids: Vec<&str> = SOUNDS.iter().filter(|s| s.family == f && (q.is_empty() || plain(s.name).contains(&q) || plain(name).contains(&q) || plain(s.about).contains(&q))).map(|s| s.id).collect();
                if ids.is_empty() { continue; }
                any = true;
                title(ui, name, HUES[f]);
                for id in ids { self.row(ui, id, None); }
            }
            if !any { ui.add_space(10.0); ui.label(RichText::new("Aucun son ne correspond.").color(SOFT)); }
            ui.add_space(12.0);
        });
    }
    fn header(&mut self, ui: &mut egui::Ui, hue: Color32) {
        let id = self.lib.current.clone();
        let snd = &SOUNDS[self.lib.sound(&id)];
        let mine = self.lib.preset(&id).is_some();
        let edited = self.lib.edits.contains_key(&id);
        ui.horizontal(|ui| {
            ui.vertical(|ui| {
                ui.label(RichText::new(self.lib.name(&id)).font(bold(30.0)).color(hue));
                let about = if mine { format!("Ton réglage, à partir de {}", snd.name) } else { snd.about.to_string() };
                ui.label(RichText::new(if !self.ready() { "Chargement…".to_string() } else if edited { format!("{about}  (modifié)") } else { about }).color(SOFT));
            });
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if mine { ui.menu_button("Plus", |ui| {
                    if ui.button("Renommer…").clicked() { self.dialog = Dialog::Rename(id.clone(), self.lib.name(&id)); self.fresh = true; ui.close_menu(); }
                    if ui.button("Dupliquer").clicked() { let n = self.lib.name(&id); self.lib.save_as(&n); self.sync(ui.ctx()); ui.close_menu(); }
                    if ui.button("Supprimer…").clicked() { self.dialog = Dialog::Delete(id.clone()); ui.close_menu(); }
                }); }
                if ui.button("Enregistrer sous…").clicked() { self.command(Cmd::Save, ui.ctx()); }
                if mine && edited && ui.button("Enregistrer").clicked() { self.lib.update(); }
                if edited && ui.button("Revenir à l'origine").clicked() { let p = self.lib.original(&id); self.set_patch(p); }
            });
        });
    }
    fn group(&mut self, ui: &mut egui::Ui, title: &str, hue: Color32, keys: &[&'static str]) {
        Frame::none().fill(CARD).rounding(12.0).inner_margin(Margin::symmetric(12.0, 10.0)).show(ui, |ui| {
            ui.vertical(|ui| {
                ui.label(RichText::new(title).font(bold(13.5)).color(SOFT));
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 2.0;
                    for k in keys {
                        let l = match *k { "volume" => "Volume", "touch" => "Toucher léger", _ => CONTROLS.iter().find(|c| c.0 == *k).unwrap().1 };
                        self.control(ui, k, l, hue);
                    }
                });
                let mut p = self.lib.patch(&self.lib.current);
                let old = p;
                match title {
                    "Mouvement" => { ui.horizontal(|ui| { ui.checkbox(&mut p.trem_stereo, "Trémolo stéréo"); ui.checkbox(&mut p.leslie_fast, "Leslie rapide"); }); }
                    "Jeu" => { let mut f = self.lib.params.fixed; if ui.checkbox(&mut f, "Force constante").on_hover_text("Toutes les notes au même volume").changed() { self.lib.params.fixed = f; self.send(Msg::Params(self.lib.params)); } }
                    _ => {}
                }
                if p != old { self.set_patch(p); }
            });
        });
    }
    fn dialogs(&mut self, ctx: &egui::Context) {
        let mut d = std::mem::replace(&mut self.dialog, Dialog::None);
        let mut open = true;
        let mut done = ctx.input(|i| i.key_pressed(egui::Key::Escape));
        let win = |t: &str| egui::Window::new(RichText::new(t).font(bold(16.0))).id(egui::Id::new("dialogue")).collapsible(false).resizable(false).anchor(egui::Align2::CENTER_CENTER, [0.0, -30.0]);
        let field = |ui: &mut egui::Ui, s: &mut String, ok: &str, fresh: &mut bool| {
            let r = ui.add(egui::TextEdit::singleline(s).desired_width(300.0).char_limit(60).margin(vec2(10.0, 7.0)));
            if std::mem::take(fresh) { r.request_focus(); }
            let enter = r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
            ui.add_space(6.0);
            let mut res = None;
            ui.horizontal(|ui| {
                if (ui.add_enabled(!s.trim().is_empty(), egui::Button::new(ok)).clicked() || enter) && !s.trim().is_empty() { res = Some(true); }
                if ui.button("Annuler").clicked() { res = Some(false); }
            });
            res
        };
        match &mut d {
            Dialog::None => return,
            Dialog::Save(name) => { win("Enregistrer ce réglage").open(&mut open).show(ctx, |ui| match field(ui, name, "Enregistrer", &mut self.fresh) {
                Some(true) => { self.lib.save_as(name); self.sync(ctx); done = true; } Some(false) => done = true, None => {} }); }
            Dialog::Rename(id, name) => { win("Renommer").open(&mut open).show(ctx, |ui| match field(ui, name, "Renommer", &mut self.fresh) {
                Some(true) => { self.lib.rename(id, name); done = true; } Some(false) => done = true, None => {} }); }
            Dialog::Delete(id) => { win("Supprimer ce réglage ?").open(&mut open).show(ctx, |ui| {
                ui.label(format!("« {} » sera supprimé. Le son d'usine reste disponible.", self.lib.name(id)));
                ui.add_space(6.0);
                ui.horizontal(|ui| { if ui.button("Supprimer").clicked() { self.lib.delete(id); self.sync(ctx); done = true; } if ui.button("Annuler").clicked() { done = true; } });
            }); }
            Dialog::Prefs => { win("Préférences").open(&mut open).show(ctx, |ui| self.prefs(ui)); }
            Dialog::Credits => { win("Crédits et licences").open(&mut open).show(ctx, |ui| {
                ui.set_width(600.0);
                ui.label(RichText::new(concat!("Tine73 ", env!("CARGO_PKG_VERSION"))).color(SOFT));
                egui::ScrollArea::vertical().max_height(380.0).show(ui, |ui| for l in include_str!("../CREDITS.md").lines() {
                    if l.starts_with("https://") { ui.hyperlink(l); } else if l.is_empty() { ui.add_space(6.0); } else { ui.label(l); }
                });
            }); }
        }
        // Un dialogue peut en ouvrir un autre ; sinon il reste jusqu'à sa fermeture.
        if open && !done && matches!(self.dialog, Dialog::None) { self.dialog = d; }
    }
    fn prefs(&mut self, ui: &mut egui::Ui) {
        let (mut out, mut buf, mut midi) = (self.lib.output.clone(), self.lib.buffer, self.lib.midi.clone());
        egui::Grid::new("prefs").num_columns(2).spacing([18.0, 12.0]).show(ui, |ui| {
            ui.label("Sortie audio");
            egui::ComboBox::from_id_salt("sortie").width(300.0).selected_text(out.clone().unwrap_or(platform::SYSTEM_OUTPUT.into())).show_ui(ui, |ui| {
                ui.selectable_value(&mut out, None, platform::SYSTEM_OUTPUT);
                for o in &self.outputs { ui.selectable_value(&mut out, Some(o.clone()), o); }
            });
            ui.end_row();
            ui.label("Réactivité");
            egui::ComboBox::from_id_salt("tampon").width(300.0).selected_text(platform::buffer_name(buf)).show_ui(ui, |ui| for b in platform::BUFFERS { ui.selectable_value(&mut buf, *b, platform::buffer_name(*b)); });
            ui.end_row();
            ui.label("Clavier MIDI");
            egui::ComboBox::from_id_salt("midi").width(300.0).selected_text(midi.clone().unwrap_or("Automatique".into())).show_ui(ui, |ui| {
                ui.selectable_value(&mut midi, None, "Automatique");
                for p in &self.midi.ports { ui.selectable_value(&mut midi, Some(p.clone()), p); }
            });
            ui.end_row();
            ui.label("Potards");
            if ui.button("Remettre l'association d'origine").clicked() { self.lib.knobs = Library::default().knobs; }
            ui.end_row();
        });
        ui.add_space(4.0);
        ui.label(RichText::new("Si le son craque, choisis une réactivité plus lente.").small().color(SOFT));
        ui.label(RichText::new("Pour associer un potard : clic droit sur un réglage, puis tourne le potard.").small().color(SOFT));
        if midi != self.lib.midi { self.lib.midi = midi; self.midi.drop_link(); self.panic(); }
        if out != self.lib.output || buf != self.lib.buffer { self.lib.output = out; self.lib.buffer = buf; self.open_audio(); }
    }
}

/// Minuscules sans accents, pour la recherche.
fn plain(s: &str) -> String {
    s.trim().to_lowercase().chars().map(|c| match c { 'é' | 'è' | 'ê' | 'ë' => 'e', 'à' | 'â' => 'a', 'î' | 'ï' => 'i', 'ô' => 'o', 'ù' | 'û' => 'u', 'ç' => 'c', c => c }).collect()
}

impl eframe::App for App {
    fn on_exit(&mut self, _: Option<&eframe::glow::Context>) { self.store(); }
    fn update(&mut self, ctx: &egui::Context, _: &mut eframe::Frame) {
        self.events(ctx);
        self.typing(ctx);
        let hue = HUES[SOUNDS[self.lib.sound(&self.lib.current)].family];
        let peak = f32::from_bits(self.meter.peak.swap(0, Relaxed));
        self.level = peak.max(self.level * 0.86);

        #[cfg(not(target_os = "macos"))]
        {
            let hit = egui::TopBottomPanel::top("menus").frame(Frame::none().fill(BG).inner_margin(Margin::symmetric(12.0, 2.0))).show(ctx, |ui| self.menu.as_ref().and_then(|m| m.show(ui))).inner;
            if let Some(c) = hit { self.command(c, ctx); }
        }
        egui::TopBottomPanel::top("haut").frame(Frame::none().fill(SIDE).inner_margin(Margin::symmetric(18.0, 10.0))).show(ctx, |ui| ui.horizontal(|ui| {
            ui.label(RichText::new("Tine73").font(bold(22.0)));
            ui.add_space(14.0);
            meter(ui, self.level);
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui.button("Préférences").clicked() { self.command(Cmd::Prefs, ctx); }
                if ui.button("Crédits").clicked() { self.command(Cmd::Credits, ctx); }
                if ui.button("Couper les notes").clicked() { self.panic(); }
            });
        }));
        egui::TopBottomPanel::bottom("bas").frame(Frame::none().fill(SIDE).inner_margin(Margin::symmetric(18.0, 10.0))).show(ctx, |ui| {
            ui.horizontal(|ui| {
                let dot = |ui: &mut egui::Ui, ok: bool| { let (r, _) = ui.allocate_exact_size(vec2(9.0, 9.0), egui::Sense::hover()); ui.painter().circle_filled(r.center(), 4.0, if ok { HUES[3] } else { HUES[0] }); };
                dot(ui, self.midi.name().is_some());
                let m = match self.midi.name() { Some(n) => format!("Clavier MIDI : {n}"), None if !self.midi.err.is_empty() => self.midi.err.clone(), None => "Clavier MIDI : aucun, branche-le en USB".into() };
                ui.label(RichText::new(m).small());
                ui.add_space(12.0);
                dot(ui, self.audio.is_ok());
                let a = match &self.audio { Ok(a) => format!("Son : {}{}", a.name, self.latency(a).map_or(String::new(), |b| format!(", {:.0} ms", b as f32 * 1000.0 / a.rate as f32))), Err(e) => format!("Pas de son : {e}") };
                ui.label(RichText::new(a).small());
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| ui.label(RichText::new(format!("{} : Q S D F G H J K, octave W et X", platform::KEYBOARD)).small().color(SOFT)));
            });
            ui.add_space(4.0);
            let k = keyboard(ui, &self.keys, hue, 120.0);
            self.mouse(ui, &k);
        });
        egui::SidePanel::left("sons").resizable(false).exact_width(262.0).frame(Frame::none().fill(SIDE).inner_margin(Margin { left: 18.0, right: 10.0, top: 8.0, bottom: 0.0 })).show(ctx, |ui| self.sidebar(ui));
        egui::CentralPanel::default().frame(Frame::none().fill(BG).inner_margin(Margin::symmetric(22.0, 16.0))).show(ctx, |ui| {
            if let Some((n, _)) = &self.notice {
                Frame::none().fill(CARD).stroke(Stroke::new(1.0_f32, HUES[1])).rounding(8.0).inner_margin(10.0).show(ui, |ui| ui.label(n));
                ui.add_space(6.0);
            }
            egui::ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
                self.header(ui, hue);
                ui.add_space(10.0);
                ui.spacing_mut().item_spacing = vec2(12.0, 12.0);
                const GROUPS: [(&str, &[&str]); 5] = [("Jeu", &["volume", "touch"]), ("Timbre", &["tone", "bass", "treble", "drive", "lofi"]),
                    ("Mouvement", &["trem_depth", "trem_rate", "phaser", "phaser_rate", "chorus", "leslie"]), ("Enveloppe", &["attack", "release"]), ("Espace", &["delay", "delay_time", "delay_fb", "reverb", "reverb_size"])];
                // Les blocs passent à la ligne selon la largeur de la fenêtre.
                let width = |g: &(&str, &[&str])| g.1.len() as f32 * 84.0 + 22.0;
                let (room, mut i) = (ui.available_width() + 1.0, 0);
                while i < GROUPS.len() {
                    let (mut n, mut w) = (i + 1, width(&GROUPS[i]));
                    while n < GROUPS.len() && w + 12.0 + width(&GROUPS[n]) <= room { w += 12.0 + width(&GROUPS[n]); n += 1; }
                    ui.horizontal_top(|ui| for g in &GROUPS[i..n] { self.group(ui, g.0, hue, g.1); });
                    i = n;
                }
            });
        });
        self.dialogs(ctx);
        ctx.request_repaint_after(Duration::from_millis(33));
    }
}

fn main() {
    let v = egui::ViewportBuilder::default().with_title("Tine73").with_inner_size([1180.0, 800.0]).with_min_inner_size([960.0, 620.0]);
    #[cfg(windows)]
    let v = match eframe::icon_data::from_png_bytes(include_bytes!("../outils/icone-windows.png")) { Ok(i) => v.with_icon(i), Err(_) => v };
    if let Err(e) = eframe::run_native("Tine73", eframe::NativeOptions { viewport: v, centered: cfg!(windows) && !Library::default_path().exists(), ..Default::default() }, Box::new(|cc| Ok(Box::new(App::new(cc))))) {
        rfd::MessageDialog::new().set_level(rfd::MessageLevel::Error).set_title("Tine73 n'a pas pu démarrer").set_description(e.to_string()).show();
    }
}
