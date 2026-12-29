#![cfg_attr(windows, windows_subsystem = "windows")]
#![cfg_attr(target_os = "macos", allow(non_snake_case))]
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use crossbeam_channel::{bounded, Receiver, Sender};
use eframe::egui::{self, Color32, RichText};
use std::sync::{atomic::{AtomicBool, AtomicU32, AtomicU8, Ordering::Relaxed}, Arc};
use std::time::{Duration, Instant};
use tine73_engine::{bank::{load_all, Bank}, Engine, Msg, Params};

const LO: u8 = 28;
const HI: u8 = 100;

/// État partagé avec le fil MIDI, pour l'affichage.
struct Shared { keys: [AtomicU8; 128], knobs: [AtomicU32; 5], knob_new: AtomicBool, audio_err: AtomicBool }

/// cpal référence cette fonction (capture du son système, jamais utilisée ici), absente avant macOS 14.2 :
/// la définir localement permet à l'application de s'ouvrir sur les versions antérieures.
#[cfg(target_os = "macos")]
#[no_mangle]
pub extern "C" fn AudioHardwareDestroyProcessTap(_tap: u32) -> i32 { -4 }

#[cfg(target_os = "macos")]
fn hz(c: &cpal::StreamConfig) -> u32 { c.sample_rate }
#[cfg(not(target_os = "macos"))]
fn hz(c: &cpal::StreamConfig) -> u32 { c.sample_rate.0 }

#[cfg_attr(target_os = "macos", allow(deprecated))] // Device::name
fn start_audio(banks: &[Arc<Bank>], rx: Receiver<Msg>, sh: Arc<Shared>) -> Result<(cpal::Stream, String), String> {
    let dev = cpal::default_host().default_output_device().ok_or("aucune sortie audio trouvée")?;
    let name = dev.name().unwrap_or_default();
    let sup = dev.default_output_config().map_err(|e| e.to_string())?;
    let fmt = sup.sample_format();
    let mut cfg = sup.config();
    let default_cfg = cfg.clone();
    if let cpal::SupportedBufferSize::Range { min, max } = sup.buffer_size() {
        cfg.buffer_size = cpal::BufferSize::Fixed(256.clamp(*min, *max));
    }
    let build = |cfg: &cpal::StreamConfig| match fmt {
        cpal::SampleFormat::F32 => stream::<f32>(&dev, cfg, banks, rx.clone(), sh.clone()),
        cpal::SampleFormat::I16 => stream::<i16>(&dev, cfg, banks, rx.clone(), sh.clone()),
        cpal::SampleFormat::I32 => stream::<i32>(&dev, cfg, banks, rx.clone(), sh.clone()),
        f => Err(format!("format audio non géré : {f}")),
    };
    let s = build(&cfg).or_else(|_| build(&default_cfg))?;
    s.play().map_err(|e| e.to_string())?;
    Ok((s, format!("{name} ({} Hz)", hz(&cfg))))
}

fn stream<T: cpal::SizedSample + cpal::FromSample<f32>>(dev: &cpal::Device, cfg: &cpal::StreamConfig, banks: &[Arc<Bank>],
    rx: Receiver<Msg>, sh: Arc<Shared>) -> Result<cpal::Stream, String> {
    let ch = cfg.channels as usize;
    let mut eng = Engine::new(banks.to_vec(), hz(cfg) as f32);
    let mut buf = [0.0f32; 512];
    dev.build_output_stream(cfg, move |out: &mut [T], _| {
        while let Ok(m) = rx.try_recv() { eng.handle(m); }
        for part in out.chunks_mut(256 * ch) {
            let n = part.len() / ch;
            eng.render(&mut buf[..n * 2]);
            for (i, fr) in part.chunks_mut(ch).enumerate() {
                if ch == 1 { fr[0] = T::from_sample((buf[i * 2] + buf[i * 2 + 1]) * 0.5); continue; }
                for (c, s) in fr.iter_mut().enumerate() {
                    *s = T::from_sample(if c < 2 { buf[i * 2 + c] } else { 0.0 });
                }
            }
        }
    }, move |_| sh.audio_err.store(true, Relaxed), None).map_err(|e| e.to_string())
}

fn on_midi(d: &[u8], tx: &Sender<Msg>, sh: &Shared) {
    // Le canal 10 est celui des pads du MPK Mini : ignoré.
    if d.len() < 3 || d[0] & 0x0F == 9 { return; }
    let (a, b) = (d[1] & 127, d[2] & 127);
    let _ = match d[0] & 0xF0 {
        0x90 if b > 0 => { sh.keys[a as usize].store(b, Relaxed); tx.try_send(Msg::On(a, b)) }
        0x80 | 0x90 => { sh.keys[a as usize].store(0, Relaxed); tx.try_send(Msg::Off(a)) }
        0xE0 => tx.try_send(Msg::Bend((((b as i32) << 7 | a as i32) - 8192) as f32 / 8192.0 * 2.0)),
        0xB0 => match a {
            64 => tx.try_send(Msg::Pedal(b >= 64)),
            120 | 123 => tx.try_send(Msg::Panic),
            70..=74 => { sh.knobs[a as usize - 70].store((b as f32 / 127.0).to_bits(), Relaxed); sh.knob_new.store(true, Relaxed); Ok(()) }
            _ => Ok(()),
        },
        _ => Ok(()),
    };
}

struct App {
    banks: Vec<Arc<Bank>>, piano: usize, params: Params, tx: Sender<Msg>, sh: Arc<Shared>,
    stream: Option<cpal::Stream>, audio: String, audio_retry: Instant,
    ports: Vec<String>, midi: Option<(String, midir::MidiInputConnection<()>)>, choice: Option<String>, midi_err: String, scan: Instant, scanner: Option<midir::MidiInput>,
    mouse: Option<u8>, octave: i32, typed: Vec<(egui::Key, u8)>, credits: bool,
}

impl App {
    fn new(cc: &eframe::CreationContext, banks: Vec<Arc<Bank>>) -> Self {
        cc.egui_ctx.set_theme(egui::Theme::Dark);
        let (tx, _) = bounded(1);
        let sh = Arc::new(Shared { keys: std::array::from_fn(|_| AtomicU8::new(0)), knobs: std::array::from_fn(|_| AtomicU32::new(u32::MAX)),
            knob_new: AtomicBool::new(false), audio_err: AtomicBool::new(false) });
        let mut a = App { banks, piano: 0, params: Params::default(), tx, sh, stream: None, audio: String::new(), audio_retry: Instant::now(),
            ports: vec![], midi: None, choice: None, midi_err: String::new(), scan: Instant::now(), scanner: None, mouse: None, octave: 0, typed: vec![], credits: false };
        if let Some(st) = cc.storage {
            if let Some(p) = st.get_string("params").and_then(|s| serde_json::from_str(&s).ok()) { a.params = p; }
            if let Some(p) = st.get_string("piano").and_then(|s| s.parse().ok()).filter(|p| *p < a.banks.len()) { a.piano = p; }
        }
        a.open_audio();
        a.scan_midi();
        a
    }
    fn open_audio(&mut self) {
        self.stream = None;
        self.sh.audio_err.store(false, Relaxed);
        self.audio_retry = Instant::now();
        let (tx, rx) = bounded(1024);
        match start_audio(&self.banks, rx, self.sh.clone()) {
            Ok((s, n)) => { self.stream = Some(s); self.audio = n; }
            Err(e) => self.audio = format!("Erreur audio : {e}"),
        }
        self.tx = tx;
        self.midi = None; // sera reconnecté sur le nouveau canal
        self.send(Msg::Piano(self.piano));
        self.send(Msg::Params(self.params));
    }
    fn send(&self, m: Msg) { let _ = self.tx.try_send(m); }
    fn scan_midi(&mut self) {
        self.scan = Instant::now();
        // Le même client MIDI sert à toutes les recherches ; il n'est consommé que par une connexion.
        let Some(input) = self.scanner.take().or_else(|| midir::MidiInput::new("Tine73").ok()) else { self.midi_err = "MIDI indisponible".into(); return };
        let ports = input.ports();
        self.ports = ports.iter().map(|p| input.port_name(p).unwrap_or_default()).collect();
        if let Some((n, _)) = &self.midi {
            if self.ports.contains(n) && self.choice.as_ref().map_or(true, |c| c == n) { self.scanner = Some(input); return; }
            self.midi = None;
            self.send(Msg::Panic);
            for k in &self.sh.keys { k.store(0, Relaxed); }
        }
        let want = match &self.choice {
            Some(c) => self.ports.iter().position(|p| p == c),
            None => self.ports.iter().position(|p| p.to_lowercase().contains("mpk"))
                .or_else(|| self.ports.iter().position(|p| !p.contains("Midi Through"))),
        };
        let Some(i) = want else { self.scanner = Some(input); return };
        let (tx, sh) = (self.tx.clone(), self.sh.clone());
        match input.connect(&ports[i], "Tine73", move |_, d, _| on_midi(d, &tx, &sh), ()) {
            Ok(c) => { self.midi = Some((self.ports[i].clone(), c)); self.midi_err.clear(); }
            Err(e) => self.midi_err = format!("Connexion impossible : {e} (clavier utilisé par un autre logiciel ?)"),
        }
    }
    fn note(&self, n: u8, v: u8) {
        self.sh.keys[n as usize].store(v, Relaxed);
        self.send(if v > 0 { Msg::On(n, v) } else { Msg::Off(n) });
    }
    fn typing(&mut self, ctx: &egui::Context) {
        use egui::Key::*;
        // Rangées physiques en disposition AZERTY.
        const MAP: [(egui::Key, i32); 13] = [(Q, 0), (Z, 1), (S, 2), (E, 3), (D, 4), (F, 5), (T, 6), (G, 7), (Y, 8), (H, 9), (U, 10), (J, 11), (K, 12)];
        let (events, focused) = ctx.input(|i| (i.events.clone(), i.focused));
        for e in events {
            let egui::Event::Key { key, pressed, repeat: false, .. } = e else { continue };
            if pressed && key == W { self.octave = (self.octave - 1).max(-2); }
            if pressed && key == X { self.octave = (self.octave + 1).min(2); }
            if let Some((_, s)) = MAP.iter().find(|(k, _)| *k == key) {
                if pressed {
                    let n = (60 + self.octave * 12 + s) as u8;
                    self.typed.push((key, n));
                    self.note(n, 90);
                } else if let Some(i) = self.typed.iter().position(|(k, _)| *k == key) {
                    let n = self.typed.remove(i).1;
                    self.note(n, 0);
                }
            }
        }
        if !focused { for (_, n) in std::mem::take(&mut self.typed) { self.note(n, 0); } }
    }
    fn keyboard(&mut self, ui: &mut egui::Ui) {
        let black = |n: u8| matches!(n % 12, 1 | 3 | 6 | 8 | 10);
        let whites = (LO..=HI).filter(|n| !black(*n)).count() as f32;
        let (rect, _) = ui.allocate_exact_size(egui::vec2(ui.available_width(), 150.0), egui::Sense::click_and_drag());
        let w = rect.width() / whites;
        let mut keys = vec![];
        let mut x = rect.left();
        for n in LO..=HI {
            if black(n) {
                keys.push((n, egui::Rect::from_min_size(egui::pos2(x - w * 0.3, rect.top()), egui::vec2(w * 0.6, 92.0))));
            } else {
                keys.push((n, egui::Rect::from_min_size(egui::pos2(x, rect.top()), egui::vec2(w, 150.0))));
                x += w;
            }
        }
        let p = ui.painter_at(rect);
        for pass in [false, true] {
            for (n, r) in keys.iter().filter(|k| black(k.0) == pass) {
                let c = if self.sh.keys[*n as usize].load(Relaxed) > 0 { Color32::from_rgb(232, 116, 59) }
                    else if pass { Color32::from_gray(24) } else { Color32::from_rgb(240, 234, 220) };
                p.rect_filled(r.shrink(0.8), 2.0, c);
                if n % 12 == 0 {
                    p.text(r.center_bottom() - egui::vec2(0.0, 4.0), egui::Align2::CENTER_BOTTOM, format!("Do{}", n / 12 - 2), egui::FontId::proportional(10.0), Color32::from_gray(90));
                }
            }
        }
        // On lit chaque événement, et non l'état en fin d'image : un tapotement sur le trackpad
        // peut commencer et finir entre deux images.
        let layer = ui.layer_id();
        let hit = |q: egui::Pos2| keys.iter().filter(|k| black(k.0)).chain(keys.iter().filter(|k| !black(k.0))).find(|k| k.1.contains(q))
            .map(|k| (k.0, (40.0 + 80.0 * (q.y - k.1.top()) / k.1.height()) as u8));
        for e in ui.input(|i| i.events.clone()) {
            match e {
                egui::Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed: true, .. }
                    if ui.ctx().layer_id_at(pos).map_or(true, |l| l == layer) => {
                        if let Some(n) = self.mouse.take() { self.note(n, 0); }
                        if let Some((n, v)) = hit(pos) { self.note(n, v); self.mouse = Some(n); }
                    }
                egui::Event::PointerButton { button: egui::PointerButton::Primary, pressed: false, .. } | egui::Event::PointerGone | egui::Event::WindowFocused(false) => {
                    if let Some(n) = self.mouse.take() { self.note(n, 0); }
                }
                egui::Event::PointerMoved(pos) => if let (Some(old), Some((n, v))) = (self.mouse, hit(pos)) {
                    if n != old { self.note(old, 0); self.note(n, v); self.mouse = Some(n); }
                },
                _ => {}
            }
        }
    }
}

impl eframe::App for App {
    fn save(&mut self, st: &mut dyn eframe::Storage) {
        if let Ok(s) = serde_json::to_string(&self.params) { st.set_string("params", s); }
        st.set_string("piano", self.piano.to_string());
    }
    fn update(&mut self, ctx: &egui::Context, _: &mut eframe::Frame) {
        if (self.sh.audio_err.load(Relaxed) || self.stream.is_none()) && self.audio_retry.elapsed() > Duration::from_secs(3) { self.open_audio(); }
        if self.scan.elapsed() > Duration::from_secs(2) { self.scan_midi(); }
        self.typing(ctx);
        let before = self.params;
        if self.sh.knob_new.swap(false, Relaxed) {
            let k = |i: usize| f32::from_bits(self.sh.knobs[i].load(Relaxed));
            // Seuls les potentiomètres déjà tournés (valeur connue) s'appliquent.
            for (i, p) in [&mut self.params.volume, &mut self.params.trem_depth, &mut self.params.trem_rate, &mut self.params.reverb, &mut self.params.touch].into_iter().enumerate() {
                if self.sh.knobs[i].load(Relaxed) != u32::MAX { *p = k(i); }
            }
        }
        let accent = Color32::from_rgb(232, 116, 59);
        egui::CentralPanel::default().show(ctx, |ui| {
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                ui.label(RichText::new("Tine73").size(30.0).strong().color(accent));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.button("Crédits").clicked() { self.credits = !self.credits; }
                    if ui.button("Couper les notes").clicked() { self.send(Msg::Panic); for k in &self.sh.keys { k.store(0, Relaxed); } }
                });
            });
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                for i in 0..self.banks.len() {
                    let on = self.piano == i;
                    let b = egui::Button::new(RichText::new(&self.banks[i].name).size(16.0).color(if on { Color32::BLACK } else { Color32::LIGHT_GRAY }))
                        .fill(if on { accent } else { Color32::from_gray(50) }).min_size(egui::vec2(ui.available_width() / (self.banks.len() - i) as f32 - 4.0, 40.0));
                    if ui.add(b).clicked() { self.piano = i; self.send(Msg::Piano(i)); }
                }
            });
            ui.add_space(12.0);
            ui.columns(5, |c| {
                for (i, (t, v)) in [("Volume", &mut self.params.volume), ("Trémolo", &mut self.params.trem_depth), ("Vitesse", &mut self.params.trem_rate), ("Réverbe", &mut self.params.reverb), ("Toucher léger", &mut self.params.touch)].into_iter().enumerate() {
                    c[i].label(format!("{t} (potard {})", i + 1));
                    c[i].add(egui::Slider::new(v, 0.0..=1.0).custom_formatter(|x, _| format!("{:.0} %", x * 100.0)).custom_parser(|s| s.trim_end_matches(['%', ' ']).parse::<f64>().ok().map(|x| x / 100.0)));
                }
            });
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                ui.checkbox(&mut self.params.fixed, "Force constante");
                ui.label(RichText::new("Toucher léger : plus il est élevé, moins il faut appuyer fort. Force constante : toutes les notes au même volume.").small().weak());
            });
            ui.add_space(8.0);
            self.keyboard(ui);
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                ui.label("Clavier MIDI :");
                let cur = self.midi.as_ref().map(|m| m.0.clone()).unwrap_or("aucun détecté, branchez-le".into());
                let old = self.choice.clone();
                egui::ComboBox::from_id_salt("midi").width(260.0).selected_text(cur).show_ui(ui, |ui| {
                    ui.selectable_value(&mut self.choice, None, "Automatique");
                    for p in &self.ports { ui.selectable_value(&mut self.choice, Some(p.clone()), p); }
                });
                if self.choice != old { self.scan_midi(); }
                ui.label(format!("Son : {}", self.audio));
            });
            if self.midi.is_none() && !self.midi_err.is_empty() { ui.colored_label(accent, &self.midi_err); }
            ui.label(RichText::new("Sans clavier MIDI : cliquez sur les touches, ou jouez avec Q S D F G H J K (noires : Z E T Y U). W / X changent d'octave.").small().weak());
        });
        egui::Window::new("Crédits").open(&mut self.credits).default_width(520.0).show(ctx, |ui| {
            for b in &self.banks { ui.label(&b.credit); ui.add_space(8.0); }
            ui.label("Modifications : conversion de format, réglage des niveaux et de la justesse, transposition, effets.");
        });
        if self.params != before { self.send(Msg::Params(self.params)); }
        ctx.request_repaint_after(Duration::from_millis(33));
    }
}

/// Sans console sous Windows, une erreur au démarrage serait invisible : on l'affiche.
fn alert(msg: &str) {
    #[cfg(windows)]
    {
        #[link(name = "user32")]
        extern "system" { fn MessageBoxW(h: *mut core::ffi::c_void, t: *const u16, c: *const u16, u: u32) -> i32; }
        let w = |s: &str| s.encode_utf16().chain([0]).collect::<Vec<u16>>();
        let (t, c) = (w(msg), w("Tine73"));
        // SAFETY : chaînes UTF-16 terminées par zéro, valides pendant l'appel.
        unsafe { MessageBoxW(std::ptr::null_mut(), t.as_ptr(), c.as_ptr(), 0x10); }
    }
    #[cfg(not(windows))]
    eprintln!("{msg}");
}

fn main() {
    let banks = match load_all() {
        Ok(b) => b.into_iter().map(Arc::new).collect::<Vec<_>>(),
        Err(e) => return alert(&format!("Les sons n'ont pas pu être chargés : {e}")),
    };
    let opt = eframe::NativeOptions { viewport: egui::ViewportBuilder::default().with_inner_size([1000.0, 430.0]).with_min_inner_size([860.0, 410.0]), ..Default::default() };
    if let Err(e) = eframe::run_native("Tine73", opt, Box::new(move |cc| Ok(Box::new(App::new(cc, banks))))) {
        alert(&format!("Tine73 n'a pas pu démarrer : {e}\n\nMettez à jour le pilote de la carte graphique, puis réessayez."));
    }
}
