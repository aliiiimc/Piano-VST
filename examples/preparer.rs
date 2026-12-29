//! Prépare les enregistrements libres pour Tine73 : conversion 16 bits, coupe des silences, niveaux et table des notes.
//! Usage : cargo run --release --example preparer -- <dossier des sources> <dossier temporaire>
use std::{collections::HashMap, fs, path::{Path, PathBuf}, process::Command};

struct Src { file: PathBuf, root: u8, lo: u8, hi: u8, lv: u8, hv: u8, cents: f32, vol: f32, end: usize }
struct Out { src: Src, name: String, cents: f32, level: f32, scale: f32, secs: f32, lp: Option<(usize, usize, f32)> }

fn sfz(dir: &Path, name: &str) -> Vec<Src> {
    let text = fs::read_to_string(dir.join(format!("{name}.sfz"))).unwrap();
    let (mut group, mut out) = (HashMap::new(), vec![]);
    for line in text.lines() {
        let kv: HashMap<&str, &str> = line.split_whitespace().filter_map(|t| t.split_once('=')).collect();
        if line.starts_with("<group>") { group.clear(); }
        if !line.starts_with("<region>") { group.extend(kv); continue; }
        if group.get("trigger").is_some_and(|t| t.starts_with("release")) { continue; }
        let num = |k: &str| kv.get(k).or(group.get(k)).and_then(|v| v.parse::<f32>().ok());
        let Some(f) = kv.get("sample") else { continue };
        if f.contains("release") { continue; }
        out.push(Src { file: dir.join("Samples").join(f.replace("$EXT", "flac")), root: num("pitch_keycenter").unwrap() as u8, lo: num("lokey").unwrap() as u8, hi: num("hikey").unwrap() as u8,
            lv: num("lovel").unwrap_or(1.0) as u8, hv: num("hivel").unwrap_or(127.0) as u8, cents: num("tune").unwrap_or(0.0), vol: num("volume").unwrap_or(0.0), end: num("end").unwrap_or(0.0) as usize });
    }
    out
}
/// Partage l'étendue entre des notes enregistrées à intervalles réguliers.
fn spread(mut roots: Vec<(u8, Vec<(PathBuf, u8, u8)>)>) -> Vec<Src> {
    roots.sort_by_key(|r| r.0);
    let r: Vec<u8> = roots.iter().map(|r| r.0).collect();
    roots.into_iter().enumerate().flat_map(|(i, (root, layers))| {
        let lo = if i == 0 { 21 } else { (r[i - 1] + root) / 2 + 1 };
        let hi = if i + 1 == r.len() { 108 } else { (root + r[i + 1]) / 2 };
        layers.into_iter().map(move |(file, lv, hv)| Src { file, root, lo, hi, lv, hv, cents: 0.0, vol: 0.0, end: 0 })
    }).collect()
}
fn note(s: &str) -> u8 { let i = "C C#D D#E F F#G G#A A#B ".find(&format!("{:<2}", &s[..s.len() - 1])).unwrap() / 2; i as u8 + 12 * (s[s.len() - 1..].parse::<u8>().unwrap() + 1) }
fn convert(from: &Path, to: &Path, args: &[&str]) {
    let o = Command::new("/usr/bin/afconvert").args(args).arg(from).arg(to).output().unwrap();
    assert!(o.status.success(), "{} : {}", from.display(), String::from_utf8_lossy(&o.stderr));
}
/// Points de boucle rangés dans les métadonnées FLAC (bloc « smpl »).
fn loop_of(p: &Path) -> Option<(usize, usize)> {
    let b = fs::read(p).unwrap();
    if &b[..4] != b"fLaC" { return None; }
    let mut i = 4;
    loop {
        let n = u32::from_be_bytes([0, b[i + 1], b[i + 2], b[i + 3]]) as usize;
        let c = &b[i + 4..i + 4 + n];
        if b[i] & 127 == 2 {
            if let Some(j) = c.windows(4).position(|w| w == b"smpl") {
                let g = |k: usize| u32::from_le_bytes(c[j + 8 + k..j + 12 + k].try_into().unwrap()) as usize;
                if g(28) > 0 { return Some((g(44), g(48) + 1)); }
            }
        }
        if b[i] & 128 != 0 { return None; }
        i += 4 + n;
    }
}
fn wav(p: &Path) -> (usize, Vec<f32>) {
    let b = fs::read(p).unwrap();
    let (mut i, mut ch) = (12, 1);
    loop {
        let n = u32::from_le_bytes(b[i + 4..i + 8].try_into().unwrap()) as usize;
        if &b[i..i + 4] == b"fmt " { ch = b[i + 10] as usize; }
        if &b[i..i + 4] == b"data" { return (ch, b[i + 8..(i + 8 + n).min(b.len())].chunks_exact(4).map(|c| f32::from_le_bytes(c.try_into().unwrap())).collect()); }
        i += 8 + n + n % 2;
    }
}
fn db(m: &[f32]) -> f32 { 10.0 * (m.iter().map(|x| x * x).sum::<f32>() / m.len().max(1) as f32 + 1e-12).log10() }
fn save(p: &Path, ch: usize, d: &[i16]) {
    let n = d.len() as u32 * 2;
    let mut b = vec![];
    b.extend(b"RIFF"); b.extend((36 + n).to_le_bytes()); b.extend(b"WAVEfmt "); b.extend(16u32.to_le_bytes()); b.extend(1u16.to_le_bytes()); b.extend((ch as u16).to_le_bytes());
    b.extend(44100u32.to_le_bytes()); b.extend((44100 * ch as u32 * 2).to_le_bytes()); b.extend((ch as u16 * 2).to_le_bytes()); b.extend(16u16.to_le_bytes()); b.extend(b"data"); b.extend(n.to_le_bytes());
    for x in d { b.extend(x.to_le_bytes()); }
    fs::write(p, b).unwrap();
}
/// Écart de justesse en cents, mesuré sur une harmonique audible.
fn pitch(m: &[f32], root: u8) -> f32 {
    let h = if root < 45 { 2.0 } else { 1.0 };
    let f0 = 440.0 * 2f64.powf((root as f64 - 69.0) / 12.0) * h;
    let a = &m[(m.len() / 10).min(4410)..m.len().min(44100)];
    let pw = |c: f64| {
        let w = std::f64::consts::TAU * f0 * 2f64.powf(c / 1200.0) / 44100.0;
        let (mut re, mut im) = (0.0, 0.0);
        for (i, x) in a.iter().enumerate() { let h = 0.5 - 0.5 * (std::f64::consts::TAU * i as f64 / a.len() as f64).cos(); re += *x as f64 * h * (w * i as f64).cos(); im += *x as f64 * h * (w * i as f64).sin(); }
        re * re + im * im
    };
    let best = |lo: i32, hi: i32, st: usize| (lo..=hi).step_by(st).max_by(|a, b| pw(*a as f64).total_cmp(&pw(*b as f64))).unwrap();
    let c = best(-80, 80, 8);
    best(c - 8, c + 8, 1) as f32
}

fn run(id: &str, name: &str, credit: &str, srcs: Vec<Src>, max: f32, tmp: &Path, measured: bool) {
    let dir = PathBuf::from("assets").join(id);
    fs::create_dir_all(&dir).unwrap();
    let work = tmp.join(id);
    fs::create_dir_all(&work).unwrap();
    let mut srcs = srcs.into_iter().enumerate().collect::<Vec<_>>();
    let mut parts: Vec<Vec<(usize, Src)>> = (0..4).map(|_| vec![]).collect();
    while let Some(x) = srcs.pop() { let k = x.0 % 4; parts[k].push(x); }
    let mut outs: Vec<(usize, Out)> = std::thread::scope(|s| {
        let h: Vec<_> = parts.into_iter().map(|p| { let (dir, work) = (&dir, &work); s.spawn(move || p.into_iter().map(|(i, src)| {
            let name = format!("n{:03}_v{:03}.flac", src.root, src.hv);
            let w = work.join(format!("{i}.wav"));
            convert(&src.file, &w, &["-f", "WAVE", "-d", "LEF32@44100"]);
            let (ch, mut d) = wav(&w);
            if src.end > 0 { d.truncate(src.end * ch); }
            let pk = d.iter().fold(0f32, |a, x| a.max(x.abs()));
            let on = (d.iter().position(|x| x.abs() > pk * 0.02).unwrap() / ch).saturating_sub(40);
            let mut lp = loop_of(&src.file).filter(|l| l.1 * ch <= d.len() && l.0 > on).map(|l| (l.0 - on, l.1 - on, 0.0));
            d.drain(..on * ch);
            if let Some((a, b, t)) = &mut lp {
                d.truncate(*b * ch);
                // Quelques échantillons de reprise pour l'interpolation.
                for k in *a * ch..(*a + 4) * ch { d.push(d[k]); }
                // La boucle continue de s'éteindre au rythme mesuré avant elle.
                let (w, p) = (4410.min(*a / 4), *a / 3);
                let slope = (db(&d[p * ch..(p + w) * ch]) - db(&d[(*a - w) * ch..*a * ch])) / ((*a - w - p) as f32 / 44100.0);
                *t = (60.0 / slope.max(0.1)).clamp(3.0, 18.0);
            } else {
                let end = d.iter().rposition(|x| x.abs() > pk * 0.0006).unwrap() / ch + 1;
                // Les graves résonnent plus longtemps.
                let keep = (max * 44100.0 * if src.root < 60 { 1.0 } else { 0.75 }) as usize;
                d.truncate(end.min(keep) * ch);
            }
            let m: Vec<f32> = d.chunks_exact(ch).map(|c| c.iter().map(|x| *x).sum::<f32>() / ch as f32).collect();
            let a = &m[..m.len().min(17640)];
            let level = db(a) + src.vol;
            let c = -pitch(&m, src.root);
            // Pleine échelle avant le passage en 16 bits : les nuances douces gardent leur finesse.
            let scale = 0.95 / pk;
            save(&w, ch, &d.iter().map(|x| (x * scale * 32767.0).round().clamp(-32768.0, 32767.0) as i16).collect::<Vec<_>>());
            convert(&w, &dir.join(&name), &["-f", "flac", "-d", "flac"]);
            fs::remove_file(&w).unwrap();
            (i, Out { cents: if measured { c } else { src.cents }, level, scale, lp, secs: m.len() as f32 / 44100.0, name, src: Src { cents: c - src.cents, ..src } })
        }).collect::<Vec<_>>()) }).collect();
        h.into_iter().flat_map(|h| h.join().unwrap()).collect()
    });
    outs.sort_by_key(|o| o.0);
    // Par nuance : niveau moyen commun, équilibre naturel graves/aigus conservé, écarts isolés entre notes voisines réduits.
    let mut fit: HashMap<u8, Vec<(f32, f32)>> = HashMap::new();
    for (_, o) in &outs { if (36..=88).contains(&o.src.root) { fit.entry(o.src.hv).or_default().push((o.src.root as f32, o.level)); } }
    let zones: Vec<_> = outs.iter().map(|(_, o)| {
        let v = fit.get(&o.src.hv).or(fit.get(&127)).unwrap();
        let n = v.len() as f32;
        let (mx, my) = (v.iter().map(|p| p.0).sum::<f32>() / n, v.iter().map(|p| p.1).sum::<f32>() / n);
        let k = v.iter().map(|p| (p.0 - mx) * (p.1 - my)).sum::<f32>() / v.iter().map(|p| (p.0 - mx).powi(2)).sum::<f32>();
        let odd = o.level - (my + k * (o.src.root as f32 - mx));
        let g = -20.0 - my + o.src.vol - (odd * 0.7).clamp(-7.0, 7.0) - 20.0 * o.scale.log10();
        println!("{id} {} écart={:.0}c niveau={:.1} isolé={odd:.1} gain={g:.1} {:.1}s {:?}", o.name, o.src.cents, o.level, o.secs, o.lp);
        let mut z = serde_json::json!({"file": o.name, "root_midi": o.src.root, "lo": o.src.lo, "hi": o.src.hi, "lovel": o.src.lv, "hivel": o.src.hv, "tune_cents": o.cents, "gain_db": (g * 10.0).round() / 10.0, "start_ms": 0});
        if let Some((a, b, t)) = o.lp { z["loop"] = serde_json::json!([a, b]); z["loop_t60"] = serde_json::json!((t * 10.0).round() / 10.0); }
        z }).collect();
    let map = serde_json::json!({"name": name, "credit": credit, "velocity_layers": fit.len(), "zones": zones});
    fs::write(dir.join("mapping.json"), serde_json::to_string_pretty(&map).unwrap()).unwrap();
}

fn main() {
    let a: Vec<String> = std::env::args().collect();
    let (s, tmp) = (PathBuf::from(&a[1]), PathBuf::from(&a[2]));
    let g = s.join("GregSullivan.E-Pianos");
    let by = "CC BY 3.0 (http://creativecommons.org/licenses/by/3.0/)";
    for (id, d, n) in [("wurlitzer", "Wurlitzer EP200", "Wurlitzer EP200"), ("pianet", "Pianet T", "Hohner Pianet T"), ("cp80", "CP80", "Yamaha CP80")] {
        run(id, n, &format!("{n} : Greg Sullivan, « E-Pianos », converti en SFZ par kinwie, https://github.com/sfzinstruments/GregSullivan.E-Pianos, {by}."), sfz(&g.join(d), d), 40.0, &tmp, false);
    }
    let q = s.join("SalamanderGrandPiano/Samples");
    let roots = (0..30).map(|i| { let n = 21 + 3 * i as u8; let nm = format!("{}{}", ["C", "C#", "D", "D#", "E", "F", "F#", "G", "G#", "A", "A#", "B"][n as usize % 12], n / 12 - 1);
        (n, [(4, 1, 50), (8, 51, 82), (12, 83, 110), (15, 111, 127)].map(|(l, lo, hi)| (q.join(format!("{nm}v{l}.flac")), lo, hi)).to_vec()) }).collect();
    run("queue", "Piano à queue", &format!("Piano à queue Yamaha C5 : Alexander Holm, « Salamander Grand Piano » V3, https://github.com/sfzinstruments/SalamanderGrandPiano, {by}."), spread(roots), 16.0, &tmp, false);
    let u = s.join("VCSL/Chordophones/Zithers/Upright Piano, Yamaha/Sustains");
    let mut m: HashMap<u8, Vec<(PathBuf, u8, u8)>> = HashMap::new();
    for f in fs::read_dir(&u).unwrap().map(|f| f.unwrap().path()) {
        let n = f.file_name().unwrap().to_str().unwrap().to_string();
        let p: Vec<&str> = n.split('_').collect();
        // Le Do 3 de cette banque est le Do central (MIDI 60).
        let (lo, hi) = match (p[3], p[2]) { ("vl1", _) => (1, 58), ("vl2", "C6") => (1, 98), ("vl2", _) => (59, 98), _ => (99, 127) };
        m.entry(note(p[2]) + 12).or_default().push((f, lo, hi));
    }
    run("droit", "Piano droit", "Piano droit Yamaha : Versilian Studios, « Versilian Community Sample Library », https://github.com/sgossner/VCSL, CC0 1.0 (domaine public).", spread(m.into_iter().collect()), 16.0, &tmp, false);
}
