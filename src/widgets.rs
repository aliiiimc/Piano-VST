//! Éléments d'interface dessinés pour Tine73 : couleurs, potard, vumètre, clavier.
use eframe::egui::{self, pos2, vec2, Align2, Color32, FontFamily, FontId, Pos2, Rect, Response, Sense, Shape, Stroke, Ui};
use std::sync::atomic::{AtomicU8, Ordering::Relaxed};

pub const BG: Color32 = Color32::from_rgb(24, 21, 20);
pub const SIDE: Color32 = Color32::from_rgb(31, 27, 25);
pub const CARD: Color32 = Color32::from_rgb(40, 35, 32);
pub const LINE: Color32 = Color32::from_rgb(62, 54, 49);
pub const TEXT: Color32 = Color32::from_rgb(240, 232, 222);
pub const SOFT: Color32 = Color32::from_rgb(176, 163, 151);
/// Une couleur par famille de sons.
pub const HUES: [Color32; 4] = [Color32::from_rgb(238, 124, 62), Color32::from_rgb(226, 178, 66), Color32::from_rgb(214, 202, 182), Color32::from_rgb(86, 186, 176)];

pub fn bold(size: f32) -> FontId { FontId::new(size, FontFamily::Name("gras".into())) }

pub fn style(ctx: &egui::Context) {
    let mut f = egui::FontDefinitions::default();
    let base = f.families[&FontFamily::Proportional].clone();
    let mut heavy = base.clone();
    // Police du système si elle est là ; sinon, celle d'egui.
    if let Ok(b) = std::fs::read("/System/Library/Fonts/Avenir Next.ttc") {
        if b.len() > 16 && &b[..4] == b"ttcf" && u32::from_be_bytes([b[8], b[9], b[10], b[11]]) >= 8 {
            for (n, i, list) in [("moyen", 5, f.families.get_mut(&FontFamily::Proportional).unwrap()), ("gras", 2, &mut heavy)] {
                let mut d = egui::FontData::from_owned(b.clone());
                d.index = i;
                f.font_data.insert(n.into(), d);
                list.insert(0, n.into());
            }
        }
    }
    f.families.insert(FontFamily::Name("gras".into()), heavy);
    ctx.set_fonts(f);
    ctx.set_theme(egui::Theme::Dark);
    ctx.style_mut(|s| {
        use egui::TextStyle::*;
        for (t, z) in [(Body, 14.0), (Button, 14.0), (Small, 12.0), (Heading, 20.0)] { s.text_styles.insert(t, FontId::proportional(z)); }
        s.spacing.item_spacing = vec2(8.0, 6.0);
        s.spacing.button_padding = vec2(12.0, 6.0);
        s.spacing.interact_size.y = 28.0;
        let v = &mut s.visuals;
        v.panel_fill = BG; v.window_fill = CARD; v.extreme_bg_color = Color32::from_rgb(20, 17, 16); v.override_text_color = Some(TEXT);
        v.window_stroke = Stroke::new(1.0_f32, LINE); v.window_rounding = 12.0.into(); v.selection.bg_fill = HUES[0].gamma_multiply(0.45); v.selection.stroke = Stroke::new(1.0_f32, TEXT);
        for (w, c) in [(&mut v.widgets.inactive, Color32::from_rgb(54, 47, 43)), (&mut v.widgets.hovered, Color32::from_rgb(70, 61, 55)), (&mut v.widgets.active, Color32::from_rgb(86, 74, 66)), (&mut v.widgets.open, Color32::from_rgb(62, 54, 49))] {
            w.bg_fill = c; w.weak_bg_fill = c; w.bg_stroke = Stroke::NONE; w.rounding = 7.0.into(); w.expansion = 0.0;
        }
        v.widgets.inactive.bg_stroke = Stroke::new(1.0_f32, Color32::from_rgb(84, 74, 67));
        v.widgets.hovered.bg_stroke = Stroke::new(1.0_f32, LINE);
    });
}

fn arc(c: Pos2, r: f32, a: f32, b: f32, s: Stroke) -> Shape {
    // 0 = en bas à gauche, 1 = en bas à droite.
    let p = |t: f32| { let x = (0.375 + 0.75 * t) * std::f32::consts::TAU; c + r * vec2(x.cos(), x.sin()) };
    let n = ((b - a).abs() * 40.0).ceil().max(1.0) as usize;
    Shape::line((0..=n).map(|i| p(a + (b - a) * i as f32 / n as f32)).collect(), s)
}

pub struct Knob<'a> { pub label: &'a str, pub text: String, pub hue: Color32, pub reset: f32, pub center: bool, pub cc: Option<u8>, pub learning: bool }
/// Potard : glisser vers le haut ou le bas, double-clic pour revenir à la valeur d'origine.
pub fn knob(ui: &mut Ui, v: &mut f32, k: Knob) -> Response {
    let (rect, mut r) = ui.allocate_exact_size(vec2(82.0, 98.0), Sense::click_and_drag());
    let before = *v;
    if r.dragged() {
        let fine = if ui.input(|i| i.modifiers.shift) { 0.25 } else { 1.0 };
        let d = r.drag_delta();
        *v = (*v + (d.x - d.y) * 0.0055 * fine).clamp(0.0, 1.0);
    }
    if r.double_clicked() { *v = k.reset; }
    if r.has_focus() {
        let d = ui.input(|i| i.num_presses(egui::Key::ArrowUp) as f32 - i.num_presses(egui::Key::ArrowDown) as f32);
        *v = (*v + d * 0.05).clamp(0.0, 1.0);
    }
    if *v != before { r.mark_changed(); }
    r.widget_info(|| egui::WidgetInfo::slider(true, *v as f64 * 100.0, k.label));
    let c = pos2(rect.center().x, rect.top() + 32.0);
    let p = ui.painter();
    let hot = r.hovered() || r.dragged();
    p.add(arc(c, 26.0, 0.0, 1.0, Stroke::new(4.0_f32, LINE)));
    let from = if k.center { 0.5 } else { 0.0 };
    if (*v - from).abs() > 0.004 { p.add(arc(c, 26.0, from, *v, Stroke::new(4.0_f32, k.hue))); }
    p.circle_filled(c, 19.0, if hot { Color32::from_rgb(74, 65, 59) } else { Color32::from_rgb(58, 51, 46) });
    let a = (0.375 + 0.75 * *v) * std::f32::consts::TAU;
    let d = vec2(a.cos(), a.sin());
    p.line_segment([c + d * 9.0, c + d * 17.0], Stroke::new(2.5_f32, TEXT));
    if r.has_focus() { p.circle_stroke(c, 31.0, Stroke::new(1.0_f32, SOFT)); }
    p.text(pos2(c.x, rect.top() + 66.0), Align2::CENTER_CENTER, k.label, FontId::proportional(13.0), TEXT);
    let (t, col) = if k.learning { ("tourne un potard".to_string(), k.hue) } else { (k.text, SOFT) };
    p.text(pos2(c.x, rect.top() + 83.0), Align2::CENTER_CENTER, t, FontId::proportional(if k.learning { 11.0 } else { 12.0 }), col);
    if let Some(cc) = k.cc {
        // Numéro du potard du MPK Mini associé.
        let t = if (70..=77).contains(&cc) { format!("{}", cc - 69) } else { format!("CC{cc}") };
        p.text(pos2(rect.right() - 3.0, rect.top() + 6.0), Align2::RIGHT_CENTER, t, bold(11.0), SOFT);
    }
    r.on_hover_text("Glisser pour régler, Maj pour affiner, double-clic pour revenir à l'origine, clic droit pour associer un potard")
}

pub fn meter(ui: &mut Ui, level: f32) {
    let (r, _) = ui.allocate_exact_size(vec2(110.0, 8.0), Sense::hover());
    let db = 20.0 * level.max(1e-5).log10();
    let x = ((db + 48.0) / 48.0).clamp(0.0, 1.0);
    let p = ui.painter();
    p.rect_filled(r, 4.0, LINE);
    if x > 0.02 { p.rect_filled(Rect::from_min_size(r.min, vec2(r.width() * x, r.height())), 4.0, if db > -1.5 { HUES[0] } else { HUES[3] }); }
}

pub const LO: u8 = 28;
pub const HI: u8 = 100;
pub fn black(n: u8) -> bool { matches!(n % 12, 1 | 3 | 6 | 8 | 10) }
/// Dessine le clavier et renvoie la surface de chaque touche.
pub fn keyboard(ui: &mut Ui, keys: &[AtomicU8; 128], hue: Color32, h: f32) -> Vec<(u8, Rect)> {
    let whites = (LO..=HI).filter(|n| !black(*n)).count() as f32;
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), h), Sense::hover());
    let w = rect.width() / whites;
    let mut out = vec![];
    let mut x = rect.left();
    for n in LO..=HI {
        if black(n) { out.push((n, Rect::from_min_size(pos2(x - w * 0.3, rect.top()), vec2(w * 0.6, h * 0.61)))); }
        else { out.push((n, Rect::from_min_size(pos2(x, rect.top()), vec2(w, h)))); x += w; }
    }
    let p = ui.painter_at(rect);
    for pass in [false, true] {
        for (n, r) in out.iter().filter(|k| black(k.0) == pass) {
            let on = keys[*n as usize].load(Relaxed) > 0;
            let c = if on { hue } else if pass { Color32::from_rgb(30, 26, 25) } else { Color32::from_rgb(238, 231, 218) };
            p.rect_filled(r.shrink2(vec2(0.8, 0.0)), egui::Rounding { sw: 4.0, se: 4.0, nw: 0.0, ne: 0.0 }, c);
            if n % 12 == 0 { p.text(r.center_bottom() - vec2(0.0, 5.0), Align2::CENTER_BOTTOM, format!("Do{}", n / 12 - 2), FontId::proportional(11.0), Color32::from_rgb(100, 90, 82)); }
        }
    }
    out
}

pub fn star(ui: &mut Ui, on: bool, hue: Color32) -> Response {
    let (r, resp) = ui.allocate_exact_size(vec2(22.0, 26.0), Sense::click());
    let c = r.center();
    let pts: Vec<Pos2> = (0..10).map(|i| { let a = (i as f32 / 10.0 - 0.25) * std::f32::consts::TAU; c + if i % 2 == 0 { 7.0 } else { 3.1 } * vec2(a.cos(), a.sin()) }).collect();
    if on {
        // Une étoile n'est pas convexe : on la remplit en triangles.
        for i in 0..5 { let k = i * 2; ui.painter().add(Shape::convex_polygon(vec![c, pts[(k + 9) % 10], pts[k], pts[k + 1]], hue, Stroke::NONE)); }
    } else { ui.painter().add(Shape::closed_line(pts, Stroke::new(1.2_f32, if resp.hovered() { TEXT } else { Color32::from_rgb(112, 100, 91) }))); }
    resp.widget_info(|| egui::WidgetInfo::selected(egui::WidgetType::Checkbox, true, on, "Favori"));
    resp.on_hover_text(if on { "Retirer des favoris" } else { "Ajouter aux favoris" })
}
