//! Clavier MIDI : connexion automatique, reconnexion et traduction des messages.
use crossbeam_channel::Sender;
use eframe::egui;
use std::{sync::{atomic::{AtomicU8, Ordering::Relaxed}, Arc}, time::{Duration, Instant}};
use tine73_engine::Msg;

/// Ce que le clavier demande à l'interface.
pub enum Ui { Knob(u8, f32), Pad(u8), Program(u8) }
pub type Keys = Arc<[AtomicU8; 128]>;

pub fn translate(d: &[u8], tx: &Sender<Msg>, ui: &Sender<Ui>, keys: &[AtomicU8; 128]) -> bool {
    let Some(&st) = d.first() else { return false };
    if st & 0xF0 == 0xC0 && d.len() >= 2 { return ui.try_send(Ui::Program(d[1] & 127)).is_ok(); }
    if d.len() < 3 { return false; }
    let (a, b) = (d[1] & 127, d[2] & 127);
    // Le canal 10 est celui des pads du MPK Mini : ils choisissent un favori.
    if st & 0x0F == 9 && matches!(st & 0xF0, 0x80 | 0x90 | 0xA0) { return st & 0xF0 == 0x90 && b > 0 && ui.try_send(Ui::Pad(a)).is_ok(); }
    let _ = match st & 0xF0 {
        0x90 if b > 0 => { keys[a as usize].store(b, Relaxed); tx.try_send(Msg::On(a, b)) }
        0x80 | 0x90 => { keys[a as usize].store(0, Relaxed); tx.try_send(Msg::Off(a)) }
        0xE0 => tx.try_send(Msg::Bend((((b as i32) << 7 | a as i32) - 8192) as f32 / 8192.0 * 2.0)),
        0xB0 => match a {
            1 => tx.try_send(Msg::Mod(b as f32 / 127.0)),
            64 => tx.try_send(Msg::Pedal(b >= 64)),
            120 | 123 => tx.try_send(Msg::Panic),
            _ => return ui.try_send(Ui::Knob(a, b as f32 / 127.0)).is_ok(),
        },
        _ => return false,
    };
    true
}

pub struct Midi {
    pub ports: Vec<String>, conn: Option<(String, midir::MidiInputConnection<()>)>, pub err: String, last: Option<Instant>, scanner: Option<midir::MidiInput>,
}
impl Midi {
    pub fn new() -> Self { Self { ports: vec![], conn: None, err: String::new(), last: None, scanner: None } }
    pub fn name(&self) -> Option<&str> { self.conn.as_ref().map(|c| c.0.as_str()) }
    pub fn due(&self) -> bool { self.last.map_or(true, |t| t.elapsed() > Duration::from_secs(2)) }
    pub fn drop_link(&mut self) { self.conn = None; self.last = None; }
    /// Cherche le clavier voulu. Renvoie vrai si le clavier précédent a disparu.
    pub fn scan(&mut self, choice: Option<&str>, tx: &Sender<Msg>, ui: &Sender<Ui>, keys: &Keys, ctx: &egui::Context) -> bool {
        self.last = Some(Instant::now());
        // Le même client MIDI sert à toutes les recherches ; il n'est consommé que par une connexion.
        let Some(input) = self.scanner.take().or_else(|| midir::MidiInput::new("Tine73").ok()) else { self.err = "MIDI indisponible".into(); return false };
        let ports = input.ports();
        self.ports = ports.iter().map(|p| input.port_name(p).unwrap_or_default()).collect();
        let mut lost = false;
        if let Some((n, _)) = &self.conn {
            if self.ports.contains(n) && choice.map_or(true, |c| c == n || !self.ports.iter().any(|p| p == c)) { self.scanner = Some(input); return false; }
            self.conn = None;
            lost = true;
        }
        let want = choice.and_then(|c| self.ports.iter().position(|p| p == c)).or_else(|| self.ports.iter().position(|p| p.to_lowercase().contains("mpk"))).or(if self.ports.is_empty() { None } else { Some(0) });
        let Some(i) = want else { self.scanner = Some(input); self.err.clear(); return lost };
        let (tx, ui, keys, ctx) = (tx.clone(), ui.clone(), keys.clone(), ctx.clone());
        match input.connect(&ports[i], "Tine73", move |_, d, _| if translate(d, &tx, &ui, &keys) { ctx.request_repaint(); }, ()) {
            Ok(c) => { self.conn = Some((self.ports[i].clone(), c)); self.err.clear(); }
            Err(e) => self.err = format!("Connexion impossible : {e} (clavier utilisé par un autre logiciel ?)"),
        }
        lost
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crossbeam_channel::unbounded;
    #[test]
    fn mpk_messages() {
        let (tx, rx) = unbounded(); let (ut, ur) = unbounded();
        let keys: [AtomicU8; 128] = std::array::from_fn(|_| AtomicU8::new(0));
        let go = |d: &[u8]| translate(d, &tx, &ut, &keys);
        go(&[0x90, 60, 80]); assert!(matches!(rx.try_recv(), Ok(Msg::On(60, 80)))); assert_eq!(keys[60].load(Relaxed), 80);
        go(&[0x90, 60, 0]); assert!(matches!(rx.try_recv(), Ok(Msg::Off(60)))); assert_eq!(keys[60].load(Relaxed), 0);
        go(&[0xB0, 72, 127]); assert!(matches!(ur.try_recv(), Ok(Ui::Knob(72, v)) if v == 1.0));
        go(&[0x99, 38, 90]); assert!(matches!(ur.try_recv(), Ok(Ui::Pad(38))));
        go(&[0x89, 38, 0]); assert!(ur.try_recv().is_err() && rx.try_recv().is_err());
        go(&[0xC0, 5]); assert!(matches!(ur.try_recv(), Ok(Ui::Program(5))));
        go(&[0xB0, 64, 127]); assert!(matches!(rx.try_recv(), Ok(Msg::Pedal(true))));
        go(&[0xE0, 0, 64]); assert!(matches!(rx.try_recv(), Ok(Msg::Bend(b)) if b == 0.0));
        for d in [&[][..], &[0x90], &[0x90, 60], &[0xF8]] { go(d); }
        assert!(rx.try_recv().is_err());
    }
}
