//! Dessine l'icône de Tine73 (PNG 1024 x 1024) : une note jouée, son onde et le clavier.
type C = [f32; 3];
fn mix(a: C, b: C, t: f32) -> C { let t = t.clamp(0.0, 1.0); [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t, a[2] + (b[2] - a[2]) * t] }
/// Distance au bord d'un rectangle arrondi (négative à l'intérieur).
fn rect(x: f32, y: f32, x0: f32, y0: f32, x1: f32, y1: f32, r: f32) -> f32 {
    let (dx, dy) = ((x - (x0 + x1) / 2.0).abs() - (x1 - x0) / 2.0 + r, (y - (y0 + y1) / 2.0).abs() - (y1 - y0) / 2.0 + r);
    dx.max(dy).min(0.0) + dx.max(0.0).hypot(dy.max(0.0)) - r
}
/// Part du pixel couverte, pour des bords lisses.
fn cover(d: f32) -> f32 { (0.5 - d).clamp(0.0, 1.0) }

fn main() {
    let n = 1024usize;
    let wave: Vec<(f32, f32)> = (0..=240).map(|i| {
        let t = i as f32 / 240.0;
        let env = (std::f32::consts::PI * t).sin().powi(2);
        (196.0 + 632.0 * t, 306.0 - 122.0 * env * (std::f32::consts::TAU * 4.0 * (t - 0.5)).cos())
    }).collect();
    let (orange, gold) = ([0.95, 0.42, 0.17], [1.0, 0.80, 0.42]);
    let color = |x: f32, y: f32| -> C {
        // Fond brun sombre, avec une lueur derrière l'onde.
        let mut c = mix([0.25, 0.17, 0.14], [0.09, 0.065, 0.06], (y - 100.0) / 420.0);
        c = mix(c, orange, 0.34 * (-((x - 512.0) / 300.0).powi(2) - ((y - 306.0) / 150.0).powi(2)).exp());
        let d = wave.windows(2).map(|w| {
            let (ax, ay, bx, by) = (w[0].0, w[0].1, w[1].0, w[1].1);
            let t = (((x - ax) * (bx - ax) + (y - ay) * (by - ay)) / ((bx - ax).powi(2) + (by - ay).powi(2))).clamp(0.0, 1.0);
            (x - ax - t * (bx - ax)).hypot(y - ay - t * (by - ay))
        }).fold(f32::MAX, f32::min);
        c = mix(c, orange, 0.55 * (-(d / 34.0)).exp());
        c = mix(c, mix(gold, orange, (x - 512.0).abs() / 330.0), cover(d - 13.0));
        // Clavier : cinq touches, celle du milieu est jouée.
        if y > 484.0 {
            c = [0.05, 0.035, 0.03];
            for k in 0..5 {
                let (x0, lit) = (100.0 + 164.8 * k as f32, k == 2);
                let low = if lit { 12.0 } else { 0.0 };
                let d = rect(x, y, x0 + 4.0, 440.0, x0 + 160.8, 902.0 + low, 20.0);
                let v = (y - 500.0) / 400.0;
                let mut w = if lit { mix(gold, orange, v) } else { mix([0.99, 0.96, 0.90], [0.90, 0.84, 0.76], v) };
                w = mix(w, [1.0, 1.0, 1.0], 0.35 * cover((d + 4.0).abs() - 2.0)); // arête claire
                w = mix(w, [0.05, 0.03, 0.02], 0.55 * (1.0 - (y - 500.0) / 46.0).clamp(0.0, 1.0)); // ombre du capot
                c = mix(c, w, cover(d));
            }
            for k in [1, 2, 4] {
                let m = 100.0 + 164.8 * k as f32;
                let shade = rect(x - 8.0, y - 14.0, m - 50.0, 440.0, m + 50.0, 748.0, 16.0);
                c = mix(c, [0.10, 0.05, 0.03], 0.45 * (1.0 - shade / 18.0).clamp(0.0, 1.0));
                c = mix(c, [0.07, 0.05, 0.045], cover(rect(x, y, m - 50.0, 440.0, m + 50.0, 748.0, 14.0)));
                c = mix(c, mix([0.13, 0.10, 0.09], [0.30, 0.24, 0.21], (y - 500.0) / 220.0), cover(rect(x, y, m - 38.0, 440.0, m + 38.0, 722.0, 12.0)));
            }
            // Filet orange entre le capot et les touches.
            c = mix(c, orange, cover((y - 491.0).abs() - 7.0));
        }
        c
    };
    let mut px = vec![0u8; n * n * 4];
    std::thread::scope(|s| for (y, row) in px.chunks_mut(n * 4 * 128).enumerate() {
        let color = &color;
        s.spawn(move || for (i, p) in row.chunks_mut(4).enumerate() {
            let (fx, fy) = ((i % n) as f32 + 0.5, (y * 128 + i / n) as f32 + 0.5);
            let a = cover(rect(fx, fy, 100.0, 100.0, 924.0, 924.0, 186.0));
            if a > 0.0 { let c = color(fx, fy); for k in 0..3 { p[k] = (c[k].clamp(0.0, 1.0) * 255.0).round() as u8; } p[3] = (a * 255.0).round() as u8; }
        });
    });
    let f = std::fs::File::create(std::env::args().nth(1).expect("chemin du PNG")).unwrap();
    let mut e = png::Encoder::new(std::io::BufWriter::new(f), n as u32, n as u32);
    e.set_color(png::ColorType::Rgba); e.set_depth(png::BitDepth::Eight);
    e.write_header().unwrap().write_image_data(&px).unwrap();
}
