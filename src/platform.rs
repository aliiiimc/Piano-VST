//! Ce qui change entre macOS et Windows : textes, polices et choix de réactivité.
#[cfg(target_os = "macos")]
mod os {
    pub const SYSTEM_OUTPUT: &str = "Celle du Mac";
    pub const KEYBOARD: &str = "Clavier du Mac";
    pub const SAVE_KEY: &str = "Cmd+S";
    pub const BUFFERS: &[u32] = &[64, 128, 256, 512, 1024];
    /// Polices « moyen » et « gras » : fichier et numéro dans le fichier.
    pub fn fonts() -> Option<[(Vec<u8>, u32); 2]> {
        let b = std::fs::read("/System/Library/Fonts/Avenir Next.ttc").ok()?;
        let ok = b.len() > 16 && &b[..4] == b"ttcf" && u32::from_be_bytes([b[8], b[9], b[10], b[11]]) >= 8;
        ok.then(|| [(b.clone(), 5), (b, 2)])
    }
}
#[cfg(not(target_os = "macos"))]
mod os {
    pub const SYSTEM_OUTPUT: &str = "Celle de Windows";
    pub const KEYBOARD: &str = "Clavier du PC";
    pub const SAVE_KEY: &str = "Ctrl+S";
    /// Windows impose un tampon d'environ 22 ms : les tailles plus petites n'y changent rien.
    pub const BUFFERS: &[u32] = &[256, 2048, 4096];
    pub fn fonts() -> Option<[(Vec<u8>, u32); 2]> {
        let dir = std::path::PathBuf::from(std::env::var_os("WINDIR")?).join("Fonts");
        let read = |f: &str| std::fs::read(dir.join(f)).ok().filter(|b| b.starts_with(&[0, 1, 0, 0]));
        Some([(read("segoeui.ttf")?, 0), (read("seguisb.ttf").or_else(|| read("segoeuib.ttf"))?, 0)])
    }
}
pub use os::*;

pub fn buffer_name(b: u32) -> String {
    if cfg!(target_os = "macos") {
        let t = match b { 64 => "Très rapide", 128 => "Rapide", 256 => "Normale", 512 => "Lente", _ => "Très lente" };
        format!("{t} ({:.0} ms)", b as f32 / 48.0)
    } else {
        match b { 0..=1024 => "Rapide (environ 22 ms)", 2048 => "Lente (environ 43 ms)", _ => "Très lente (environ 85 ms)" }.into()
    }
}
