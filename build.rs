//! Windows : icône et informations de version dans l'exécutable. Rien à faire sur Mac.
fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    #[cfg(windows)]
    if std::env::var_os("CARGO_CFG_WINDOWS").is_some() {
        println!("cargo:rerun-if-changed=outils/Tine73.ico");
        let mut r = winresource::WindowsResource::new();
        r.set_icon("outils/Tine73.ico").set("ProductName", "Tine73").set("FileDescription", "Tine73").set("LegalCopyright", "Voir Crédits et licences");
        r.compile().expect("icône de l'application");
    }
}
