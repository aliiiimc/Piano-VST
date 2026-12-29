//! Dessine l'icône de Tine73 (PNG 1024 x 1024) : clavier de Rhodes et onde sonore.
fn main() {
    let (n, ss) = (1024usize, 3usize);
    let mix = |a: [f32; 3], b: [f32; 3], t: f32| [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t, a[2] + (b[2] - a[2]) * t];
    // Rectangle arrondi : vrai si le point est dedans.
    let rr = |x: f32, y: f32, x0: f32, y0: f32, x1: f32, y1: f32, r: f32| { let (dx, dy) = ((x0 + r - x).max(x - x1 + r).max(0.0), (y0 + r - y).max(y - y1 + r).max(0.0)); x >= x0 && x <= x1 && y >= y0 && y <= y1 && dx * dx + dy * dy <= r * r };
    let color = |x: f32, y: f32| -> Option<[f32; 3]> {
        if !rr(x, y, 100.0, 100.0, 924.0, 924.0, 186.0) { return None; }
        let mut c = mix([0.98, 0.56, 0.27], [0.80, 0.29, 0.13], (y - 100.0) / 824.0);
        // Onde qui s'éteint, comme une lame de Rhodes.
        let t = (x - 190.0) / 644.0;
        if (0.0..=1.0).contains(&t) {
            let (a, w) = (120.0 * (-2.3 * t).exp(), std::f32::consts::TAU * 3.5);
            let (h, d) = (318.0 - a * (w * t).sin(), a * (2.3 * (w * t).sin() - w * (w * t).cos()) / 644.0);
            if (y - h).abs() / (1.0 + d * d).sqrt() < 13.0 { c = [1.0, 0.95, 0.87]; }
        }
        // Cinq touches blanches et leurs noires.
        if y > 492.0 {
            c = [0.13, 0.10, 0.09];
            for k in 0..5 { let x0 = 100.0 + 164.8 * k as f32; if rr(x, y, x0 + 6.0, 480.0, x0 + 158.8, 1100.0, 10.0) { c = mix([0.98, 0.95, 0.89], [0.88, 0.83, 0.75], (y - 492.0) / 432.0); } }
            for k in [1, 2, 4] { let m = 100.0 + 164.8 * k as f32; if rr(x, y, m - 50.0, 440.0, m + 50.0, 752.0, 14.0) { c = [0.13, 0.10, 0.09]; } }
        }
        Some(c)
    };
    let mut px = vec![0u8; n * n * 4];
    for y in 0..n { for x in 0..n {
        let (mut s, mut a) = ([0.0f32; 3], 0.0f32);
        for k in 0..ss * ss { if let Some(c) = color(x as f32 + ((k % ss) as f32 + 0.5) / ss as f32, y as f32 + ((k / ss) as f32 + 0.5) / ss as f32) { for i in 0..3 { s[i] += c[i]; } a += 1.0; } }
        let p = &mut px[(y * n + x) * 4..][..4];
        if a > 0.0 { for i in 0..3 { p[i] = (s[i] / a * 255.0) as u8; } p[3] = (a / (ss * ss) as f32 * 255.0) as u8; }
    } }
    let f = std::fs::File::create(std::env::args().nth(1).expect("chemin du PNG")).unwrap();
    let mut e = png::Encoder::new(std::io::BufWriter::new(f), n as u32, n as u32);
    e.set_color(png::ColorType::Rgba); e.set_depth(png::BitDepth::Eight);
    e.write_header().unwrap().write_image_data(&px).unwrap();
}
