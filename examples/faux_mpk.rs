//! Simule un MPK Mini 3 pour vérifier l'application sans le clavier. Lit des messages « 90 60 100 » ou « attendre 500 » sur l'entrée.
//! Mac seulement : Windows ne permet pas de créer un clavier MIDI virtuel sans pilote.
#[cfg(not(unix))]
fn main() { eprintln!("Cet outil ne fonctionne que sur Mac."); }
#[cfg(unix)]
fn main() {
    use midir::os::unix::VirtualOutput;
    let mut c = midir::MidiOutput::new("Faux MPK").unwrap().create_virtual("MPK mini 3").unwrap();
    for l in std::io::stdin().lines().map(|l| l.unwrap()) {
        let w: Vec<&str> = l.split_whitespace().collect();
        if let ["attendre", t] = w[..] { std::thread::sleep(std::time::Duration::from_millis(t.parse().unwrap())); continue; }
        let b: Vec<u8> = w.iter().enumerate().map(|(i, x)| if i == 0 { u8::from_str_radix(x, 16).unwrap() } else { x.parse().unwrap() }).collect();
        if !b.is_empty() { c.send(&b).unwrap(); }
    }
}
