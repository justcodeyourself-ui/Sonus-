mod browse;
mod shell;
use super::*;
pub(crate) use shell::Desktop;
use shell::is_glass;
mod library;
mod playlist;
mod network;
mod stage;
mod words;
use egui::{Color32 as C, FontFamily as Family, FontId as F, Frame as Pad, *};
use std::sync::Arc;
fn bold(n: f32) -> F {
    F::new(n, Family::Name("bold".into()))
}
fn ico(n: f32) -> F {
    F::new(n, Family::Name("icons".into()))
}
fn body(n: f32) -> F {
    F::proportional(n)
}
fn title(s: impl Into<String>, n: f32) -> RichText {
    RichText::new(s).font(bold(n))
}
fn accent(ui: &Ui) -> C {
    if ui.visuals().dark_mode {
        C::from_rgb(250, 36, 60)
    } else {
        C::from_rgb(214, 0, 23)
    }
}
fn fg(ui: &Ui) -> C {
    ui.visuals().text_color()
}
fn muted(ui: &Ui) -> C {
    if ui.visuals().dark_mode {
        C::from_gray(190)
    } else {
        C::from_gray(84)
    }
}
const GRAPHITE:C=C::from_gray(44);
fn surface(ui: &Ui) -> C {
    if ui.visuals().panel_fill==GRAPHITE {return C::from_gray(64)}
    if is_glass(ui) {
        if ui.visuals().dark_mode {
            C::from_rgba_unmultiplied(14, 14, 18, 92)
        } else {
            C::from_rgba_unmultiplied(248, 248, 250, 140)
        }
    } else if ui.visuals().dark_mode {
        C::from_rgb(18, 18, 20)
    } else {
        C::from_rgb(245, 245, 247)
    }
}
fn tint(ui: &Ui, n: u8) -> C {
    if ui.visuals().dark_mode {
        C::from_white_alpha(n)
    } else {
        C::from_black_alpha(n)
    }
}
fn clock(t: f32) -> String {
    let s = t as u32;
    format!("{}:{:02}", s / 60, s % 60)
}
fn script(name:&str)->u8 {
 match name {"indic"=>1,"hangul"=>2,"japanese"=>4,"cjk"=>if cfg!(unix){14}else{8},_=>0}
}
fn scripts(text:&str)->u8{
 if text.is_ascii(){return 0}
 text.chars().fold(0,|mask,c|mask|match c as u32{
 0x900..=0xdff|0x1cd0..=0x1cff=>1,
 0x1100..=0x11ff|0x3130..=0x318f|0xac00..=0xd7ff=>2,
 0x3040..=0x30ff|0xff66..=0xff9f=>4,
 0x3000..=0x303f|0x3400..=0x9fff|0xf900..=0xfaff|0xff01..=0xff60=>8,_=>0})
}
pub fn visible_fonts(ctx:&Context,light:bool){
 let id=Id::new("script-fonts");
 let old=ctx.data(|d|d.get_temp::<u8>(id).unwrap_or_default());
 if old==15{return}
 let layers=ctx.memory(|m|m.layer_ids().collect::<Vec<_>>());
 let mut mask=old;
 ctx.graphics(|g|{
 for layer in layers.into_iter().chain([LayerId::background()]){
 if let Some(list)=g.get(layer){
 for item in list.all_entries(){
 if let Shape::Text(t)=&item.shape {mask|=scripts(&t.galley.job.text);}
 }
 }
 }
 });
 if mask!=old{
 ctx.data_mut(|d|d.insert_temp(id,mask));
 style(ctx,light);
 ctx.request_repaint();
 }
}
pub fn style(ctx: &Context, light: bool) {
    let mask=ctx.data(|d|d.get_temp::<u8>(Id::new("script-fonts")).unwrap_or_default());
    let mut f = FontDefinitions::default();
    let mut stack = f.families[&Family::Proportional].clone();
    for (name, path) in [
        ("body", "segoeui.ttf"),
        ("bold", "segoeuib.ttf"),
        ("icons", "segmdl2.ttf"),
        ("indic", "Nirmala.ttc"),
        ("hangul", "malgun.ttf"),
        ("japanese", "YuGothR.ttc"),
        ("cjk", "msyh.ttc"),
    ] {
        if script(name)!=0 && mask&script(name)==0 {continue}
        if let Ok(bytes) = fs::read(Path::new("C:/Windows/Fonts").join(path)) {
            f.font_data
                .insert(name.into(), Arc::new(FontData::from_owned(bytes)));
            if name == "body" {
                stack.insert(0, name.into())
            } else if matches!(name, "indic" | "hangul" | "japanese" | "cjk") {
                stack.push(name.into())
            }
        }
    }
    #[cfg(unix)]{
    f.font_data.insert("icons".into(),Arc::new(FontData::from_static(include_bytes!("../assets/sonus-symbols.ttf"))));
    let body_paths: &[&str] = &[
        "/System/Library/Fonts/Supplemental/Arial.ttf",
        "/System/Library/Fonts/SFNS.ttf",
        "/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf",
        "/usr/share/fonts/TTF/DejaVuSans.ttf",
        "/usr/share/fonts/dejavu-sans-fonts/DejaVuSans.ttf",
        "/usr/share/fonts/noto/NotoSans-Regular.ttf",
    ];
    let bold_paths: &[&str] = &[
        "/System/Library/Fonts/Supplemental/Arial Bold.ttf",
        "/System/Library/Fonts/SFNS.ttf",
        "/usr/share/fonts/truetype/dejavu/DejaVuSans-Bold.ttf",
        "/usr/share/fonts/TTF/DejaVuSans-Bold.ttf",
        "/usr/share/fonts/dejavu-sans-fonts/DejaVuSans-Bold.ttf",
        "/usr/share/fonts/noto/NotoSans-Bold.ttf",
    ];
    let indic_paths: &[&str] = &[
        "/System/Library/Fonts/Kohinoor.ttc",
        "/usr/share/fonts/truetype/noto/NotoSansDevanagari-Regular.ttf",
        "/usr/share/fonts/noto/NotoSansDevanagari-Regular.ttf",
    ];
    let cjk_paths: &[&str] = &[
        "/System/Library/Fonts/PingFang.ttc",
        "/usr/share/fonts/opentype/noto/NotoSansCJK-Regular.ttc",
        "/usr/share/fonts/noto-cjk/NotoSansCJK-Regular.ttc",
    ];
    for (name, paths) in [
        ("body", body_paths),
        ("bold", bold_paths),
        ("indic", indic_paths),
        ("cjk", cjk_paths),
    ] {
       if script(name)!=0 && mask&script(name)==0 {continue}
       if let Some(bytes)=paths.iter().find_map(|p|fs::read(p).ok()){
        f.font_data.insert(name.into(),Arc::new(FontData::from_owned(bytes)));
        if name=="body"{stack.insert(0,name.into())}else if name!="bold"{stack.push(name.into())}
       }
    }}
    f.families.insert(Family::Proportional, stack.clone());
    for name in ["bold", "icons"] {
        let mut list = stack.clone();
        if f.font_data.contains_key(name) {
            list.insert(0, name.into())
        }
        f.families.insert(Family::Name(name.into()), list);
    }
    ctx.set_fonts(f);
    theme(ctx, light);
}
pub(crate) fn theme(ctx: &Context, light: bool) {
    ctx.set_theme(if light { Theme::Light } else { Theme::Dark });
    let mut v = if light {
        Visuals::light()
    } else {
        Visuals::dark()
    };
    v.override_text_color = Some(if light {
        C::from_rgb(24, 24, 28)
    } else {
        C::from_rgb(248, 248, 250)
    });
    v.panel_fill = if light {
        C::from_gray(248)
    } else {
        C::from_rgb(0, 0, 0)
    };
    v.window_fill = if light {
        C::WHITE
    } else {
        C::from_rgb(16, 16, 18)
    };
    v.extreme_bg_color = if light {
        C::from_gray(237)
    } else {
        C::from_rgb(8, 8, 10)
    };
    v.selection.bg_fill = C::from_rgb(250, 36, 60);
    v.hyperlink_color = v.selection.bg_fill;
    v.warn_fg_color = v.selection.bg_fill;
    v.error_fg_color = v.selection.bg_fill;
    v.selection.stroke = Stroke::new(1_f32, C::WHITE);
    for w in [
        &mut v.widgets.active,
        &mut v.widgets.hovered,
        &mut v.widgets.inactive,
    ] {
        w.corner_radius = 10.into();
        w.bg_stroke = Stroke::new(
            0.8_f32,
            if light {
                C::from_black_alpha(22)
            } else {
                C::from_white_alpha(28)
            },
        );
    }
    v.widgets.inactive.bg_fill = if light {
        C::from_rgb(255, 255, 255)
    } else {
        C::from_rgb(22, 22, 24)
    };
    v.widgets.hovered.bg_fill = if light {
        C::from_gray(246)
    } else {
        C::from_rgb(32, 32, 35)
    };
    v.widgets.hovered.bg_stroke = Stroke::new(
        1.0_f32,
        if light {
            C::from_black_alpha(45)
        } else {
            C::from_white_alpha(76)
        },
    );
    v.widgets.active.bg_fill = if light {
        C::from_gray(235)
    } else {
        C::from_rgb(42, 42, 46)
    };
    ctx.set_visuals_of(if light { Theme::Light } else { Theme::Dark }, v.clone());
    ctx.set_visuals(v);
    ctx.style_mut(|s| {
        s.text_styles.insert(TextStyle::Body, body(14.));
        s.text_styles.insert(TextStyle::Button, bold(13.5));
        s.spacing.button_padding = vec2(14., 7.);
        s.spacing.item_spacing = vec2(8., 6.);
        s.spacing.slider_width = 190.;
    });
}
#[derive(Clone, Copy)]
pub(super) enum Emblem {
    SpotifyArcs,
    Waveform,
    FolderAdd,
    CloudStream,
    WebServer,
    SparkMix,
    SearchGlass,
    Headphones,
    Flame,
    Moon,
    Bolt,
}
pub(super) fn paint_vector_emblem(ui: &Ui, rect: Rect, kind: Emblem, accent_col: C) {
    let p = ui.painter();
    let c = rect.center();
    let r = rect.width().min(rect.height()) * 0.48;
    match kind {
        Emblem::SpotifyArcs => {
            p.circle_filled(c, r, accent_col);
            p.circle_stroke(c, r, Stroke::new(1.0_f32, C::from_white_alpha(105)));
            for (cy_off, span, radius, stroke_w) in [
                (-0.22_f32, 0.56_f32, 0.85_f32, 2.2_f32),
                (0.06, 0.46, 0.72, 1.9),
                (0.32, 0.34, 0.58, 1.7),
            ] {
                let mut arc_pts = Vec::with_capacity(9);
                for i in 0..=8 {
                    let t = (i as f32 / 8.0) * 2.0 - 1.0;
                    let x = c.x + t * r * span;
                    let sag = (1.0 - t * t) * r * (radius * 0.22);
                    let y = c.y + r * cy_off - sag + r * 0.08;
                    arc_pts.push(pos2(x, y));
                }
                if let (Some(&first), Some(&last)) = (arc_pts.first(), arc_pts.last()) {
                    p.circle_filled(first, stroke_w * 0.45, C::WHITE);
                    p.circle_filled(last, stroke_w * 0.45, C::WHITE);
                }
                p.add(Shape::line(arc_pts, Stroke::new(stroke_w, C::WHITE)));
            }
        }
        Emblem::Waveform => {
            for (i, h) in [0.42f32, 0.85, 1.0, 0.68, 0.45].into_iter().enumerate() {
                let x = c.x + (i as f32 - 2.0) * (r * 0.34);
                let bh = r * 1.15 * h;
                p.rect_filled(
                    Rect::from_center_size(pos2(x, c.y), vec2((r * 0.19).max(2.5), bh)),
                    2.,
                    if i == 2 { C::WHITE } else { accent_col },
                );
            }
        }
        Emblem::FolderAdd => {
            let body = Rect::from_center_size(c + vec2(0., r * 0.12), vec2(r * 1.55, r * 1.08));
            let tab = Rect::from_min_size(body.min - vec2(0., r * 0.24), vec2(r * 0.68, r * 0.32));
            p.rect_filled(tab, 3., accent_col);
            p.rect_filled(body, 5., C::from_rgb(28, 28, 34));
            p.rect_stroke(
                body,
                5.,
                Stroke::new(1.3_f32, accent_col),
                StrokeKind::Inside,
            );
            p.line_segment(
                [
                    pos2(body.center().x - r * 0.26, body.center().y),
                    pos2(body.center().x + r * 0.26, body.center().y),
                ],
                Stroke::new(2.0_f32, C::WHITE),
            );
            p.line_segment(
                [
                    pos2(body.center().x, body.center().y - r * 0.26),
                    pos2(body.center().x, body.center().y + r * 0.26),
                ],
                Stroke::new(2.0_f32, C::WHITE),
            );
        }
        Emblem::CloudStream => {
            let cy = c.y + r * 0.04;
            p.circle_filled(pos2(c.x - r * 0.32, cy + r * 0.10), r * 0.32, accent_col);
            p.circle_filled(pos2(c.x + r * 0.02, cy - r * 0.14), r * 0.42, accent_col);
            p.circle_filled(pos2(c.x + r * 0.36, cy + r * 0.12), r * 0.28, accent_col);
            p.rect_filled(
                Rect::from_min_max(
                    pos2(c.x - r * 0.34, cy + r * 0.06),
                    pos2(c.x + r * 0.38, cy + r * 0.40),
                ),
                4.,
                accent_col,
            );
            let tri = [
                pos2(c.x - r * 0.08, cy - r * 0.04),
                pos2(c.x + r * 0.22, cy + r * 0.12),
                pos2(c.x - r * 0.08, cy + r * 0.28),
            ];
            p.add(Shape::convex_polygon(tri.to_vec(), C::WHITE, Stroke::NONE));
        }
        Emblem::WebServer => {
            p.circle_stroke(c, r * 0.78, Stroke::new(1.8_f32, accent_col));
            p.line_segment(
                [pos2(c.x - r * 0.76, c.y), pos2(c.x + r * 0.76, c.y)],
                Stroke::new(1.3_f32, C::WHITE),
            );
            for dir in [-1.0_f32, 1.0] {
                let mut arc = Vec::with_capacity(9);
                for i in 0..=8 {
                    let a = -std::f32::consts::FRAC_PI_2 + (i as f32 / 8.) * std::f32::consts::PI;
                    arc.push(pos2(c.x + dir * a.cos() * r * 0.38, c.y + a.sin() * r * 0.76));
                }
                p.add(Shape::line(arc, Stroke::new(1.2_f32, C::from_white_alpha(195))));
            }
        }
        Emblem::SparkMix => {
            p.circle_stroke(c, r * 0.80, Stroke::new(1.3_f32, C::from_white_alpha(90)));
            p.circle_stroke(c, r * 0.46, Stroke::new(1.6_f32, accent_col));
            let d = r * 0.18;
            for (tip, a, b) in [
                (pos2(c.x, c.y - r * 0.72), pos2(c.x - d, c.y - d), pos2(c.x + d, c.y - d)),
                (pos2(c.x + r * 0.72, c.y), pos2(c.x + d, c.y - d), pos2(c.x + d, c.y + d)),
                (pos2(c.x, c.y + r * 0.72), pos2(c.x + d, c.y + d), pos2(c.x - d, c.y + d)),
                (pos2(c.x - r * 0.72, c.y), pos2(c.x - d, c.y + d), pos2(c.x - d, c.y - d)),
            ] {
                p.add(Shape::convex_polygon(vec![c, tip, a], C::WHITE, Stroke::NONE));
                p.add(Shape::convex_polygon(vec![c, tip, b], C::WHITE, Stroke::NONE));
            }
        }
        Emblem::SearchGlass => {
            let lens = c - vec2(r * 0.12, r * 0.12);
            p.circle_stroke(lens, r * 0.48, Stroke::new(2.2_f32, accent_col));
            p.circle_filled(lens, r * 0.22, C::from_white_alpha(45));
            p.line_segment(
                [
                    lens + vec2(r * 0.34, r * 0.34),
                    c + vec2(r * 0.66, r * 0.66),
                ],
                Stroke::new(2.5_f32, C::WHITE),
            );
        }
        Emblem::Headphones => {
            let cy = c.y + r * 0.04;
            let mut arc = Vec::with_capacity(11);
            for i in 0..=10 {
                let a = std::f32::consts::PI + (i as f32 / 10.) * std::f32::consts::PI;
                arc.push(pos2(c.x + a.cos() * r * 0.66, cy + a.sin() * r * 0.66));
            }
            p.add(Shape::line(arc, Stroke::new(2.2_f32, C::WHITE)));
            p.rect_filled(
                Rect::from_center_size(pos2(c.x - r * 0.64, cy + r * 0.18), vec2(r * 0.28, r * 0.52)),
                4.,
                accent_col,
            );
            p.rect_filled(
                Rect::from_center_size(pos2(c.x + r * 0.64, cy + r * 0.18), vec2(r * 0.28, r * 0.52)),
                4.,
                accent_col,
            );
        }
        Emblem::Flame => {
            let pts = [
                pos2(c.x, c.y - r * 0.78),
                pos2(c.x + r * 0.50, c.y + r * 0.08),
                pos2(c.x, c.y + r * 0.76),
                pos2(c.x - r * 0.50, c.y + r * 0.08),
            ];
            p.add(Shape::convex_polygon(pts.to_vec(), accent_col, Stroke::NONE));
            p.circle_filled(c + vec2(0., r * 0.16), r * 0.22, C::WHITE);
        }
        Emblem::Moon => {
            let steps = 12usize;
            let a_start = 0.65_f32;
            let a_end = std::f32::consts::TAU - 0.65_f32;
            let mut mesh = egui::Mesh::default();
            for i in 0..=steps {
                let t = i as f32 / steps as f32;
                let a = a_start + t * (a_end - a_start);
                let outer = pos2(c.x + a.cos() * r * 0.72, c.y + a.sin() * r * 0.72);
                let inner_x = c.x + r * 0.28 + a.cos() * r * 0.56;
                let inner_y = c.y - r * 0.12 + a.sin() * r * 0.56;
                let inner = pos2(inner_x.max(c.x - r * 0.16), inner_y);
                mesh.colored_vertex(outer, accent_col);
                mesh.colored_vertex(inner, accent_col);
                if i > 0 {
                    let b = i as u32 * 2;
                    mesh.add_triangle(b - 2, b - 1, b);
                    mesh.add_triangle(b, b - 1, b + 1);
                }
            }
            p.add(mesh);
            p.circle_filled(c + vec2(r * 0.44, -r * 0.36), r * 0.11, C::WHITE);
        }
        Emblem::Bolt => {
            let top_tri = [
                pos2(c.x + r * 0.14, c.y - r * 0.78),
                pos2(c.x + r * 0.10, c.y + r * 0.04),
                pos2(c.x - r * 0.44, c.y + r * 0.04),
            ];
            let bot_tri = [
                pos2(c.x + r * 0.44, c.y - r * 0.04),
                pos2(c.x - r * 0.14, c.y + r * 0.78),
                pos2(c.x - r * 0.10, c.y - r * 0.04),
            ];
            p.add(Shape::convex_polygon(top_tri.to_vec(), accent_col, Stroke::NONE));
            p.add(Shape::convex_polygon(bot_tri.to_vec(), accent_col, Stroke::NONE));
        }
    }
}
pub(super) fn zoom_rect(r: Rect, hover: f32, press: f32) -> Rect {
    let scale = 1.0 + 0.042 * hover - 0.025 * press;
    Rect::from_center_size(r.center(), r.size() * scale)
}
pub(super) fn paint_liquid_drop(ui: &Ui, rect: Rect, radius: f32, intensity: f32, active: bool) {
    if rect.width() < 8. || rect.height() < 8. || intensity <= 0.01 {
        return;
    }
    let intensity = intensity.clamp(0., 1.);
    let dark = ui.visuals().dark_mode;
    let ac = accent(ui);
    let p = ui.painter();
    let rad = radius.min(rect.height() * 0.5).min(rect.width() * 0.5);

    // Clear water-drop optical lens body sitting directly over the text
    let body = if active {
        if dark {
            C::from_rgba_unmultiplied(ac.r(), ac.g(), ac.b(), (42. + 32. * intensity) as u8)
        } else {
            C::from_rgba_unmultiplied(ac.r(), ac.g(), ac.b(), (24. + 22. * intensity) as u8)
        }
    } else if dark {
        C::from_white_alpha((18. * intensity) as u8)
    } else {
        C::from_rgba_unmultiplied(255, 255, 255, (145. * intensity) as u8)
    };
    p.rect_filled(rect, rad, body);

    // Upper convex dome specular refraction fading halfway down the droplet
    let inset_x = (rad * 0.35).min(rect.width() * 0.18);
    let top_y = rect.top() + 1.2;
    let mid_y = (rect.top() + rect.height() * 0.58).min(rect.bottom() - 1.5);
    if rect.right() - inset_x > rect.left() + inset_x && mid_y > top_y {
        let mut dome = egui::Mesh::default();
        let hi_l = C::from_white_alpha(((if dark { 58. } else { 155. }) * intensity) as u8);
        let hi_r = C::from_white_alpha(((if dark { 24. } else { 85. }) * intensity) as u8);
        dome.colored_vertex(pos2(rect.left() + inset_x, top_y), hi_l);
        dome.colored_vertex(pos2(rect.right() - inset_x, top_y), hi_r);
        dome.colored_vertex(pos2(rect.left() + inset_x, mid_y), C::TRANSPARENT);
        dome.colored_vertex(pos2(rect.right() - inset_x, mid_y), C::TRANSPARENT);
        dome.add_triangle(0, 1, 2);
        dome.add_triangle(1, 3, 2);
        p.add(dome);
    }

    // Subtle bottom meniscus caustic bounce
    let bot_mid_y = (rect.bottom() - rect.height() * 0.34).max(rect.top() + 1.5);
    let bot_y = rect.bottom() - 1.2;
    if rect.right() - inset_x > rect.left() + inset_x && bot_y > bot_mid_y {
        let mut caustic = egui::Mesh::default();
        let bounce = if active {
            C::from_rgba_unmultiplied(255, 190, 200, (34. * intensity) as u8)
        } else {
            C::from_white_alpha(((if dark { 22. } else { 70. }) * intensity) as u8)
        };
        caustic.colored_vertex(pos2(rect.left() + inset_x, bot_mid_y), C::TRANSPARENT);
        caustic.colored_vertex(pos2(rect.right() - inset_x, bot_mid_y), C::TRANSPARENT);
        caustic.colored_vertex(pos2(rect.left() + inset_x, bot_y), bounce);
        caustic.colored_vertex(pos2(rect.right() - inset_x, bot_y), bounce);
        caustic.add_triangle(0, 1, 2);
        caustic.add_triangle(1, 3, 2);
        p.add(caustic);
    }

    // Refractive outer glass rim
    let rim = if active {
        C::from_rgba_unmultiplied(
            ((ac.r() as u16 + 255) / 2) as u8,
            ((ac.g() as u16 + 175) / 2) as u8,
            ((ac.b() as u16 + 185) / 2) as u8,
            ((if dark { 112. } else { 95. }) * intensity) as u8,
        )
    } else if dark {
        C::from_white_alpha((54. * intensity) as u8)
    } else {
        C::from_black_alpha((32. * intensity) as u8)
    };
    p.rect_stroke(rect, rad, Stroke::new(1.0_f32, rim), StrokeKind::Inside);

    // Crisp top-left meniscus glint like light catching a droplet edge
    let glint_l = rect.left() + rad.max(6.) * 0.55;
    let glint_r = (glint_l + (rect.width() * 0.42).min(64.)).min(rect.right() - rad.max(6.) * 0.55);
    if glint_r > glint_l + 4. {
        p.line_segment(
            [pos2(glint_l, rect.top() + 1.4), pos2(glint_r, rect.top() + 1.4)],
            Stroke::new(
                1.2_f32,
                C::from_white_alpha(((if dark { 128. } else { 200. }) * intensity) as u8),
            ),
        );
    }
}
fn lerp_rgba(a: C, b: C, t: f32) -> C {
    let t = t.clamp(0., 1.);
    C::from_rgba_unmultiplied(
        (a.r() as f32 + (b.r() as f32 - a.r() as f32) * t).round() as u8,
        (a.g() as f32 + (b.g() as f32 - a.g() as f32) * t).round() as u8,
        (a.b() as f32 + (b.b() as f32 - a.b() as f32) * t).round() as u8,
        (a.a() as f32 + (b.a() as f32 - a.a() as f32) * t).round() as u8,
    )
}
fn paint_rounded_fade_scrim(ui: &Ui, rect: Rect, radius: f32, left: C, mid: C, right: C) {
    let w = rect.width();
    let h = rect.height();
    if w <= 2. || h <= 2. {
        return;
    }
    let rad = radius.min(w * 0.5).min(h * 0.5).max(0.);
    // Sample vertical slice x positions including rounded corner arcs on left and right.
    let mut xs: Vec<f32> = Vec::with_capacity(14);
    for i in 0..=4 {
        xs.push(rect.left() + rad * (i as f32 / 4.));
    }
    xs.push(rect.left() + w * 0.50);
    for i in 0..=4 {
        xs.push((rect.right() - rad) + rad * (i as f32 / 4.));
    }
    xs.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    xs.dedup_by(|a, b| (*a - *b).abs() < 0.25);
    let mut mesh = Mesh::default();
    for &x in &xs {
        let dx = if x < rect.left() + rad {
            (rect.left() + rad) - x
        } else if x > rect.right() - rad {
            x - (rect.right() - rad)
        } else {
            0.
        };
        let inset_y = if rad > 0. && dx > 0. {
            rad - (rad * rad - dx * dx).max(0.).sqrt()
        } else {
            0.
        };
        let t = ((x - rect.left()) / w).clamp(0., 1.);
        let col = if t <= 0.52 {
            lerp_rgba(left, mid, t / 0.52)
        } else {
            lerp_rgba(mid, right, (t - 0.52) / 0.48)
        };
        mesh.colored_vertex(pos2(x, rect.top() + inset_y), col);
        mesh.colored_vertex(pos2(x, rect.bottom() - inset_y), col);
    }
    for i in 0..xs.len().saturating_sub(1) {
        let k = (i * 2) as u32;
        mesh.add_triangle(k, k + 2, k + 1);
        mesh.add_triangle(k + 1, k + 2, k + 3);
    }
    ui.painter().add(mesh);
}
pub(super) fn paint_gloss_overlay(ui: &Ui, rect: Rect, radius: f32, intense: bool) {
    if rect.width() < 8. || rect.height() < 8. {
        return;
    }
    let dark = ui.visuals().dark_mode;
    let p = ui.painter();
    p.rect_stroke(
        rect,
        radius,
        Stroke::new(
            if intense { 1.15_f32 } else { 0.9_f32 },
            if dark {
                C::from_white_alpha(if intense { 62 } else { 28 })
            } else {
                C::from_black_alpha(if intense { 34 } else { 20 })
            },
        ),
        StrokeKind::Inside,
    );
    if is_glass(ui) && rect.width() > 40. && rect.height() > 24. {
        let inset = radius.min(rect.height() / 2.).min(rect.width() / 2.);
        let a = pos2(rect.left() + inset, rect.top() + 1.5);
        let b = pos2(rect.right() - inset, rect.top() + 1.5);
        let c = pos2(rect.left() + 1.5, rect.top() + inset + 1.);
        let d = pos2(rect.right() - 1.5, rect.top() + inset + 1.);
        let mut shimmer = egui::Mesh::default();
        for (v, col) in [
            (a, C::from_white_alpha(if intense { 36 } else { 22 })),
            (b, C::from_white_alpha(5)),
            (c, C::TRANSPARENT),
            (d, C::TRANSPARENT),
        ] {
            shimmer.colored_vertex(v, col);
        }
        shimmer.add_triangle(0, 1, 2);
        shimmer.add_triangle(1, 3, 2);
        p.add(shimmer);
    }
    let inner = rect.shrink(1.0);
    if inner.width() > 6. && inner.height() > 6. {
        p.rect_stroke(
            inner,
            (radius - 1.0).max(1.0),
            Stroke::new(
                0.7_f32,
                if dark {
                    C::from_white_alpha(if intense { 24 } else { 11 })
                } else {
                    C::from_white_alpha(120)
                },
            ),
            StrokeKind::Inside,
        );
    }
}
pub(super) fn gloss_chip(ui: &mut Ui, active: bool, label: &str) -> bool {
    let dark = ui.visuals().dark_mode;
    let label_galley = ui.painter().layout_no_wrap(
        label.to_string(),
        if active { bold(12.5) } else { body(12.5) },
        if active {
            if dark { C::WHITE } else { accent(ui) }
        } else {
            fg(ui)
        },
    );
    let desired = vec2(label_galley.size().x + 24., 30.);
    let (r, res) = ui.allocate_exact_size(desired, Sense::click());
    let h = ui
        .ctx()
        .animate_bool_with_time(res.id, res.hovered(), ui.style().animation_time);
    let k = ui.ctx().animate_bool_with_time(
        res.id.with("k"),
        active || res.hovered(),
        ui.style().animation_time,
    );
    let zr = zoom_rect(
        r,
        h * 0.35,
        if res.is_pointer_button_down_on() {
            0.35
        } else {
            0.
        },
    );
    if k > 0.01 {
        paint_liquid_drop(ui, zr, zr.height() * 0.5, k, active);
    } else {
        ui.painter().rect_filled(
            zr,
            zr.height() * 0.5,
            if dark {
                C::from_white_alpha(12)
            } else {
                C::from_black_alpha(10)
            },
        );
        ui.painter().rect_stroke(
            zr,
            zr.height() * 0.5,
            Stroke::new(
                0.8_f32,
                if dark {
                    C::from_white_alpha(28)
                } else {
                    C::from_black_alpha(24)
                },
            ),
            StrokeKind::Inside,
        );
    }
    ui.painter().galley(
        zr.center() - label_galley.size() * 0.5,
        label_galley,
        fg(ui),
    );
    res.on_hover_cursor(CursorIcon::PointingHand).clicked()
}
pub(super) fn glass_card_tinted(
    ui: &mut Ui,
    tint_color: Option<C>,
    corner: f32,
    margin: i8,
    add_contents: impl FnOnce(&mut Ui),
) {
    let dark = ui.visuals().dark_mode;
    let avail_w = ui.available_width();
    let base = if ui.visuals().panel_fill==GRAPHITE {C::from_gray(55)}else if dark {
        C::from_rgb(16, 16, 18)
    } else {
        C::from_rgb(255, 255, 255)
    };
    let fill = if is_glass(ui) {
        C::from_rgba_unmultiplied(14, 14, 14, 136)
    } else {
        base
    };
    let _ = tint_color;
    let border = if dark {
        C::from_white_alpha(26)
    } else {
        C::from_black_alpha(24)
    };
    let res = Pad::new()
        .fill(fill)
        .stroke(Stroke::new(1.0_f32, border))
        .corner_radius(corner as u8)
        .inner_margin(margin)
        .shadow(epaint::Shadow {
            offset: [0, 6],
            blur: 18,
            spread: 0,
            color: C::from_black_alpha(if dark { 64 } else { 18 }),
        })
        .show(ui, |ui| {
            let inner_w = (avail_w - margin as f32 * 2. - 2.).max(90.);
            ui.set_width(inner_w);
            ui.with_layout(Layout::top_down(Align::Min), |ui| {
                add_contents(ui);
            });
        });
    paint_gloss_overlay(ui, res.response.rect, corner, false);
}
pub(super) fn glass_card(ui: &mut Ui, add_contents: impl FnOnce(&mut Ui)) {
    glass_card_tinted(ui, None, 16., 16, add_contents);
}
pub(super) fn gloss_switch(ui: &mut Ui, on: &mut bool) -> Response {
    let (r, mut res) = ui.allocate_exact_size(vec2(40., 22.), Sense::click());
    let anim = ui.ctx().animate_bool_with_time(
        res.id,
        *on,
        if ui.style().animation_time == 0. {
            0.
        } else {
            0.14
        },
    );
    let hover =
        ui.ctx()
            .animate_bool_with_time(res.id.with("h"), res.hovered(), ui.style().animation_time);
    let dark = ui.visuals().dark_mode;
    let ac = accent(ui);
    let off_col = if dark {
        C::from_rgb(42, 42, 46)
    } else {
        C::from_gray(208)
    };
    let track_col = C::from_rgb(
        (off_col.r() as f32 + (ac.r() as f32 - off_col.r() as f32) * anim) as u8,
        (off_col.g() as f32 + (ac.g() as f32 - off_col.g() as f32) * anim) as u8,
        (off_col.b() as f32 + (ac.b() as f32 - off_col.b() as f32) * anim) as u8,
    );
    let p = ui.painter();
    p.rect_filled(r, 11., track_col);
    p.rect_stroke(
        r,
        11.,
        Stroke::new(
            1.0_f32,
            C::from_white_alpha((32. + hover * 56. + anim * 30.) as u8),
        ),
        StrokeKind::Inside,
    );
    let knob_x = r.left() + 11. + anim * (r.width() - 22.);
    let knob_c = pos2(knob_x, r.center().y);
    p.circle_filled(knob_c + vec2(0., 1.), 8.5, C::from_black_alpha(55));
    p.circle_filled(knob_c, 8.0 + hover * 0.5, C::WHITE);
    if res.clicked() {
        *on = !*on;
        res.mark_changed();
    }
    res.on_hover_cursor(CursorIcon::PointingHand)
}
pub(super) fn setting_toggle(
    ui: &mut Ui,
    value: &mut bool,
    title_txt: &str,
    subtitle_txt: &str,
) -> bool {
    let mut changed = false;
    ui.horizontal(|ui| {
        ui.vertical(|ui| {
            ui.set_max_width((ui.available_width() - 60.).max(140.));
            ui.label(RichText::new(title_txt).font(body(14.)));
            if !subtitle_txt.is_empty() {
                ui.label(RichText::new(subtitle_txt).size(12.).color(muted(ui)));
            }
        });
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            changed = gloss_switch(ui, value).changed();
        });
    });
    changed
}
fn glyph_compact(ui: &mut Ui, g: &str, label: &str, on: bool) -> Response {
    glyph_sized(ui, g, label, on, 27., 14.5)
}
fn glyph(ui: &mut Ui, g: &str, label: &str, on: bool) -> Response {
    glyph_sized(ui, g, label, on, 32., 17.)
}
fn glyph_sized(ui: &mut Ui, g: &str, label: &str, on: bool, box_px: f32, font_px: f32) -> Response {
    let (r, res) = ui.allocate_exact_size(vec2(box_px, box_px), Sense::click());
    let h = ui
        .ctx()
        .animate_bool_with_time(res.id, res.hovered(), ui.style().animation_time);
    let press = if res.is_pointer_button_down_on() {
        1.0
    } else {
        0.0
    };
    let zr = zoom_rect(r, h * 0.85, press * 1.4);
    if h > 0.01 || on {
        let drop_k = if on { h.max(0.85) } else { h };
        paint_liquid_drop(ui, zr, zr.height() * 0.5, drop_k, on);
    }
    let color = if on {
        accent(ui)
    } else if res.hovered() {
        fg(ui)
    } else {
        muted(ui)
    };
    ui.painter().text(
        zr.center(),
        Align2::CENTER_CENTER,
        g,
        ico(font_px + h * 1.1 - press * 2.0),
        color,
    );
    res.on_hover_cursor(CursorIcon::PointingHand)
        .on_hover_text(label)
}
fn play_button(ui: &mut Ui, playing: bool) -> Response {
    let (rect, res) = ui.allocate_exact_size(vec2(38., 38.), Sense::click());
    let t = ui.ctx().animate_bool_with_time(
        res.id.with("morph"),
        playing,
        if ui.style().animation_time == 0. {
            0.
        } else {
            0.18
        },
    );
    let h =
        ui.ctx()
            .animate_bool_with_time(res.id.with("h"), res.hovered(), ui.style().animation_time);
    let press = if res.is_pointer_button_down_on() {
        1.0
    } else {
        0.0
    };
    let scale = 1.0 + 0.06 * h - 0.14 * press;
    let paint = ui.painter();
    let rad = (17.5 * (1.0 + 0.04 * h)).min(rect.width() * 0.5);
    let orb = Rect::from_center_size(rect.center(), Vec2::splat(rad * 2.0));
    paint.circle_filled(
        rect.center(),
        rad,
        if ui.visuals().dark_mode {
            C::from_rgb(26, 26, 29)
        } else {
            C::WHITE
        },
    );
    paint.circle_stroke(
        rect.center(),
        rad,
        Stroke::new(
            1.2_f32,
            if playing || h > 0.2 {
                C::from_rgba_unmultiplied(
                    accent(ui).r(),
                    accent(ui).g(),
                    accent(ui).b(),
                    (135. + 95. * h) as u8,
                )
            } else {
                C::from_white_alpha(68)
            },
        ),
    );
    paint.circle_filled(orb.center(), rad, accent(ui));
    let c = C::WHITE;
    for (a, b) in [
        (
            [(-4.6, -7.2), (1.0, -3.6), (1.0, 3.6), (-4.6, 7.2)],
            [(-5.2, -7.0), (-1.8, -7.0), (-1.8, 7.0), (-5.2, 7.0)],
        ),
        (
            [(0.6, -3.7), (7.4, -0.35), (7.4, 0.35), (0.6, 3.7)],
            [(1.8, -7.0), (5.2, -7.0), (5.2, 7.0), (1.8, 7.0)],
        ),
    ] {
        let points = a
            .into_iter()
            .zip(b)
            .map(|((x, y), (u, v))| rect.center() + vec2(x + (u - x) * t, y + (v - y) * t) * scale)
            .collect();
        paint.add(Shape::convex_polygon(points, c, Stroke::NONE));
    }
    res.on_hover_cursor(CursorIcon::PointingHand)
        .on_hover_text(if playing { "Pause" } else { "Play" })
}
fn pill(ui: &mut Ui, text: &str) -> bool {
    let resp = ui
        .add(
            Button::new(title(text, 13.5).color(C::WHITE))
                .fill(if ui.visuals().dark_mode {
                    C::from_rgba_unmultiplied(228, 34, 62, 206)
                } else {
                    accent(ui)
                })
                .stroke(Stroke::new(1.0_f32, C::from_white_alpha(110)))
                .corner_radius(19)
                .min_size(vec2(92., 36.)),
        )
        .on_hover_cursor(CursorIcon::PointingHand);
    paint_liquid_drop(
        ui,
        resp.rect,
        19.,
        if resp.hovered() { 0.95 } else { 0.58 },
        true,
    );
    resp.clicked()
}
fn text_at(ui: &Ui, p: Pos2, w: f32, s: &str, font: F, c: C) {
    if w < 1. {
        return;
    }
    let mut job = egui::text::LayoutJob::simple_singleline(s.to_string(), font, c);
    job.wrap = egui::text::TextWrapping {
        max_width: w,
        max_rows: 1,
        break_anywhere: true,
        ..Default::default()
    };
    let g = ui.painter().layout_job(job);
    ui.painter().galley(p - vec2(0., g.size().y * 0.5), g, c);
}
fn section(ui: &mut Ui, s: &str) {
    ui.add_space(13.);
    ui.label(title(s, 21.));
    ui.add_space(4.);
}
fn nav(ui: &mut Ui, label: &str, symbol: &str, selected: bool) -> bool {
    let (r, res) = ui.allocate_exact_size(vec2(ui.available_width(), 36.), Sense::click());
    #[cfg(feature="qa")] if label=="Albums"{ui.ctx().data_mut(|d|d.insert_temp(Id::new("qa-nav"),pos2(r.left()+22.,r.center().y)));}
    let zr=r;
    if selected || res.hovered(){
        ui.painter().rect_filled(r,10.,if selected{accent(ui).gamma_multiply(0.17)}else{tint(ui,20)});
        if selected{ui.painter().rect_filled(Rect::from_center_size(pos2(r.left()+2.,r.center().y),vec2(3.,17.)),2.,accent(ui));}
    }
    ui.painter().text(
        pos2(zr.min.x + 22., zr.center().y),
        Align2::CENTER_CENTER,
        symbol,
        ico(17.5),
        if selected { accent(ui) } else { fg(ui) },
    );
    text_at(
        ui,
        pos2(zr.left() + 45., zr.center().y),
        zr.width() - 54.,
        label,
        body(14.5),
        fg(ui),
    );
    res.on_hover_cursor(CursorIcon::PointingHand).clicked()
}
fn record(ui: &Ui, r: Rect, logo: TextureId) {
    let p = ui.painter().with_clip_rect(r.intersect(ui.clip_rect()));
    let rad = r.height() * 0.49;
    let center = pos2(r.right() - rad * 1.22, r.center().y + 9.);
    for i in (0..24).rev() {
        p.circle_filled(
            center + vec2(-7., 13.),
            rad + i as f32 * 0.9,
            C::from_black_alpha(6),
        );
    }
    p.circle_filled(center, rad, C::from_gray(12));
    for i in 0..82 {
        p.circle_stroke(
            center,
            rad * (0.32 + i as f32 * 0.0082),
            Stroke::new(
                0.55_f32,
                C::from_white_alpha(if i % 11 == 0 { 52 } else { 19 }),
            ),
        );
    }
    for i in 0..540 {
        let a = i as f32 * std::f32::consts::TAU / 540.;
        let dir = vec2(a.cos(), a.sin());
        let intensity =
            (a + 0.87).cos().abs().powi(14) * 0.33 + (a + 1.58).cos().abs().powi(35) * 0.1;
        p.line_segment(
            [center + dir * rad * 0.34, center + dir * rad * 0.995],
            Stroke::new(1.6_f32, C::from_white_alpha((intensity * 142.) as u8)),
        );
    }
    p.circle_stroke(center, rad, Stroke::new(1_f32, C::from_white_alpha(70)));
    p.circle_filled(center, rad * 0.335, C::from_rgb(247, 48, 78));
    p.image(
        logo,
        Rect::from_center_size(center, Vec2::splat(rad * 0.45)),
        Rect::from_min_max(Pos2::ZERO, pos2(1., 1.)),
        C::WHITE,
    );
}
impl App {
    fn sidebar(&mut self, ctx: &Context) {
        let width = if ctx.content_rect().width() >= 1100. {
            260.
        } else {
            202.
        };
        let is_light = !ctx.style().visuals.dark_mode;
        SidePanel::left("navigation")
            .resizable(false)
            .exact_width(width)
            .frame(
                Pad::new()
                    .fill(if self.db.glass {
                        if is_light {
                            C::from_rgba_unmultiplied(245, 245, 248, 88)
                        } else {
                            C::from_rgba_unmultiplied(9, 9, 12, 68)
                        }
                    } else if is_light {
                        C::from_gray(248)
                    } else {
                        if self.db.gray{C::from_gray(36)}else{C::from_gray(9)}
                    })
                    .stroke(Stroke::new(
                        1.0_f32,
                        if is_light {
                            C::from_black_alpha(18)
                        } else {
                            C::from_white_alpha(22)
                        },
                    ))
                    .inner_margin(Margin {
                        left: 13,
                        right: 13,
                        top: 22,
                        bottom: 14,
                    }),
            )
            .show(ctx, |ui| {
                ui.style_mut().animation_time=0.;
                ui.spacing_mut().item_spacing.y = 2.;
                ui.horizontal(|ui| {
                    ui.add_space(9.);
                    ui.image((self.logo.id(), vec2(28., 28.)));
                    ui.add_space(4.);
                    ui.label(title("Sonus", 21.));
                });
                ui.add_space(16.);
                let _rail_out = ScrollArea::vertical()
                    .max_height(ui.available_height() - 50.)
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        let l = crate::i18n::tr(&self.db.language);
                        let mut top_nav = vec![
                            (Search, l.search, "\u{e721}"),
                            (Home, l.home, "\u{e80f}"),
                            (Spotify, l.spotify, "\u{e93c}"),
                        ];
                        if self.db.show_listen_together_button {
                            top_nav.push((ListenTogether, l.listen_together, "\u{e716}"));
                        }
                        top_nav.push((Source, l.add_music, "\u{e710}"));
                        for (p, s, g) in top_nav {
                            if nav(ui, s, g, self.page == p) {
                                self.go(p)
                            }
                        }
                        if !self.sp.playlists.is_empty() {
                            ui.add_space(12.);
                            ui.label(title("  Spotify", 12.).color(muted(ui)));
                            ui.add_space(2.);
                            for pl in self.sp.playlists.clone().into_iter().take(6) {
                                let p = SpotifyPlaylist(pl.id.clone());
                                let sym = if pl.is_liked { "\u{e735}" } else { "\u{e90b}" };
                                if nav(ui, &pl.name, sym, self.page == p) {
                                    self.spotify_open_playlist(pl.id);
                                }
                            }
                        }
                        ui.add_space(14.);
                        ui.label(title(format!("  {}", l.library), 12.).color(muted(ui)));
                        ui.add_space(3.);
                        for (p, s, g) in [
                            (Songs, l.songs, "\u{e8d6}"),
                            (Favorites, l.favorites, "\u{e734}"),
                            (Downloads, l.downloads, "\u{e896}"),
                        ] {
                            if nav(ui, s, g, self.page == p) {
                                self.go(p)
                            }
                        }
                        if nav(
                            ui,
                            if self.ui_state.more_library {
                                "Show less"
                            } else {
                                "More"
                            },
                            if self.ui_state.more_library {
                                "\u{e70e}"
                            } else {
                                "\u{e70d}"
                            },
                            matches!(self.page, Albums | Artists | Replay | Mix | History),
                        ) {
                            self.ui_state.more_library = !self.ui_state.more_library;
                        }
                        if self.ui_state.more_library {
                            for (p, s, g) in [
                                (Albums, l.albums, "\u{e93c}"),
                                (Artists, l.artists, "\u{e716}"),
                                (History, l.history, "\u{e81c}"),
                                (Mix, l.made_for_you, "\u{e945}"),
                                (Replay, l.replay, "\u{e9d9}"),
                            ] {
                                if nav(ui, s, g, self.page == p) {
                                    self.go(p)
                                }
                            }
                        }
                        ui.add_space(13.);
                        ui.horizontal(|ui| {
                            ui.set_height(28.);
                            ui.label(title(format!("  {}", l.playlists), 12.).color(muted(ui)));
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                if glyph(ui, "\u{e710}", "New playlist", false).clicked() {
                                    self.new_list = Some(Default::default())
                                }
                            });
                        });
                        for s in self.db.playlist_names() {
                            let p = List(s.clone());
                            if nav(ui, &s, "\u{e90b}", self.page == p) {
                                self.go(p)
                            }
                        }
                    });
                #[cfg(feature = "qa")]
                if self.qa_active {
                    ui.ctx().data_mut(|d| {
                        d.insert_temp(Id::new(("offset", "rail")), _rail_out.state.offset.y)
                    });
                }
                ui.separator();
                ui.add_space(2.);
                let l = crate::i18n::tr(&self.db.language);
                if nav(ui, l.settings, "\u{e713}", self.page == Settings) {
                    self.go(Settings)
                }
            });
    }
    fn ensure_art_tex(&mut self,key:&str)->Option<(egui::TextureHandle,[C;4])>{
        self.load_cover(key,false)
    }
    fn load_cover(&mut self, source: &str, large:bool) -> Option<(egui::TextureHandle, [C; 4])> {
        let hd;
        let key=if large {hd=format!("hd:{source}");&hd}else{source};
        if let Some((tex, color)) = self.art.get(key) {
            self.art_used.insert(key.to_string(), self.frame_seq);
            return Some((tex.clone(), *color));
        }
        if !self.art_failed.contains(key)
            && self.art_pending.len() < 2
            && self.art_pending.insert(key.to_string())
        {
            let path = self.home.join("art").join(source);
            let source=source.to_owned();
            let side=if large{800}else{320};
            let ev = self.events.clone();
            let key = key.to_string();
            thread::spawn(move || {
                let loaded = if source.starts_with("https://") {
                    let fetch_url = source.rsplit_once("=w")
                        .filter(|(_,suffix)|source.contains("googleusercontent.com")&&suffix.contains("-h"))
                        .map_or(source.clone(),|(prefix,_)|format!("{prefix}=w{side}-h{side}"));
                    static CLIENT:std::sync::OnceLock<Option<reqwest::blocking::Client>>=std::sync::OnceLock::new();
                    CLIENT.get_or_init(||reqwest::blocking::Client::builder()
                        .https_only(true)
                        .timeout(Duration::from_secs(8))
                        .build()
                        .ok()).as_ref()
                        .and_then(|c| c.get(&fetch_url).send().ok())
                        .filter(|r| r.status().is_success())
                        .and_then(|r|{use std::io::Read;let mut bytes=Vec::new();r.take(8_000_001).read_to_end(&mut bytes).ok()?;(bytes.len()<=8_000_000).then_some(bytes)})
                        .and_then(|b|{
                            let mut reader=image::ImageReader::new(std::io::Cursor::new(b)).with_guessed_format().ok()?;
                            let mut limits=image::Limits::default();
                            limits.max_alloc=Some(32*1024*1024);
                            limits.max_image_width=Some(4096);
                            limits.max_image_height=Some(4096);
                            reader.limits(limits);
                            reader.decode().ok()
                        })
                        .map(crop_square_cover)
                        } else {
                    image::open(path).ok()
                }.map(|img|if img.width().max(img.height())>side{img.thumbnail(side,side)}else{img});
                if let Some(img) = loaded {
                    let palette = stage::palette(&img);
                    let pixels = img.into_rgba8();
                    ev.send(Event::Art(
                        key,
                        ColorImage::from_rgba_unmultiplied(
                            [pixels.width() as usize, pixels.height() as usize],
                            &pixels,
                        ),
                        palette,
                    ));
                } else {
                    ev.send(Event::MissingArt(key))
                }
            });
        }
        None
    }
    fn card_art_keys(&self, cache_key: &str, seed_idx: usize) -> Vec<String> {
        if let Some(urls) = self.card_covers.get(cache_key)
            && !urls.is_empty()
        {
            return urls.clone();
        }
        let mut pool: Vec<String> = Vec::new();
        for c in self
            .db
            .yt_recent
            .iter()
            .chain(self.db.yt_mix_cache.iter())
            .chain(self.db.yt_favorites.iter())
            .map(|t| &t.thumbnail_url)
            .chain(self.db.tracks.iter().filter_map(|t| t.cover.as_ref()))
        {
            if !c.is_empty() && !pool.contains(c) {
                pool.push(c.clone());
                if pool.len() >= 24 {
                    break;
                }
            }
        }
        if pool.is_empty() {
            return vec![];
        }
        let a = pool[seed_idx % pool.len()].clone();
        if pool.len() > 1 {
            let b = pool[(seed_idx + 1) % pool.len()].clone();
            vec![a, b]
        } else {
            vec![a]
        }
    }
    pub(super) fn paint_blended_art_card(
        &mut self,
        ui: &mut Ui,
        cz: Rect,
        radius: f32,
        ch: f32,
        title_txt: &str,
        sub_txt: &str,
        cache_key: &str,
        seed_idx: usize,
        seed_color: C,
        trailing_chevron: bool,
    ) {
        let dark = ui.visuals().dark_mode;
        if !ui.is_rect_visible(cz){return}
        let keys = self.card_art_keys(cache_key, seed_idx);
        let tex0 = keys.first().and_then(|k| self.ensure_art_tex(k));
        let tex1 = keys.get(1).and_then(|k| self.ensure_art_tex(k));

        ui.painter().rect_filled(cz, radius, surface(ui));
        let wash = tex0.as_ref().map_or(seed_color, |(_, pal)| pal[0]);

        if let Some((tex, _)) = &tex0 {
            let ratio = tex.size_vec2() / cz.size().max(Vec2::splat(1.));
            let base_span = Vec2::splat(ratio.x.min(ratio.y)) / ratio;
            let zoom_span = base_span / (1.03 + ch * 0.05);
            let uv = Rect::from_center_size(pos2(0.5, 0.5), zoom_span);
            egui::Image::new((tex.id(), cz.size()))
                .uv(uv)
                .corner_radius(radius)
                .tint(C::from_white_alpha(if dark {
                    (195. + ch * 32.) as u8
                } else {
                    (210. + ch * 25.) as u8
                }))
                .paint_at(ui, cz);
        } else {
            let glow = C::from_rgba_unmultiplied(
                wash.r(),
                wash.g(),
                wash.b(),
                if dark { 74 } else { 52 },
            );
            paint_rounded_fade_scrim(
                ui,
                cz,
                radius,
                surface(ui),
                surface(ui).gamma_multiply(0.85),
                glow,
            );
        }

        // Smooth left-to-right gradient scrim obeying the rounded card silhouette:
        // keeps left typography crisp while letting song artwork blend visibly across the right half.
        let tint_left = C::from_rgba_unmultiplied(
            ((wash.r() as u16 + 18 * 3) / 4) as u8,
            ((wash.g() as u16 + 14 * 3) / 4) as u8,
            ((wash.b() as u16 + 16 * 3) / 4) as u8,
            if dark { 236 } else { 224 },
        );
        let tint_mid = C::from_rgba_unmultiplied(
            tint_left.r(),
            tint_left.g(),
            tint_left.b(),
            if dark { 188 } else { 172 },
        );
        let tint_right = C::from_rgba_unmultiplied(
            tint_left.r(),
            tint_left.g(),
            tint_left.b(),
            if dark {
                (92. - ch * 22.).max(55.) as u8
            } else {
                (74. - ch * 18.).max(44.) as u8
            },
        );
        paint_rounded_fade_scrim(ui, cz, radius, tint_left, tint_mid, tint_right);

        // Optional layered song thumbnail preview on the right when enough horizontal room exists.
        let show_thumb = cz.width() >= 225. && tex0.is_some();
        let right_reserve = if show_thumb {
            92.
        } else if trailing_chevron {
            34.
        } else {
            24.
        };
        if show_thumb {
            let lead_x = if trailing_chevron {
                cz.right() - 56.
            } else {
                cz.right() - 40.
            };
            if let Some((t1, _)) = &tex1 {
                let back_r = Rect::from_center_size(pos2(lead_x - 14., cz.center().y + 3.), Vec2::splat(42.));
                let ratio = t1.size_vec2() / back_r.size();
                let uv = Rect::from_center_size(
                    pos2(0.5, 0.5),
                    Vec2::splat(ratio.x.min(ratio.y)) / ratio,
                );
                egui::Image::new((t1.id(), back_r.size()))
                    .uv(uv)
                    .corner_radius(8.)
                    .tint(C::from_white_alpha(205))
                    .paint_at(ui, back_r);
                ui.painter().rect_stroke(
                    back_r,
                    8.,
                    Stroke::new(0.8_f32, C::from_white_alpha(44)),
                    StrokeKind::Inside,
                );
            }
            if let Some((t0, _)) = &tex0 {
                let front_sz = 48. + ch * 2.5;
                let front_r = Rect::from_center_size(pos2(lead_x, cz.center().y), Vec2::splat(front_sz));
                let ratio = t0.size_vec2() / front_r.size();
                let uv = Rect::from_center_size(
                    pos2(0.5, 0.5),
                    Vec2::splat(ratio.x.min(ratio.y)) / ratio,
                );
                egui::Image::new((t0.id(), front_r.size()))
                    .uv(uv)
                    .corner_radius(10.)
                    .paint_at(ui, front_r);
                paint_gloss_overlay(ui, front_r, 10., ch > 0.25);
            }
        }

        paint_gloss_overlay(ui, cz, radius, ch > 0.25);

        let txt_w = (cz.width() - 20. - right_reserve).max(72.);
        let title_col = if tex0.is_some() { C::WHITE } else { fg(ui) };
        let sub_col = if tex0.is_some() {
            C::from_white_alpha(205)
        } else {
            muted(ui)
        };
        text_at(ui, pos2(cz.left() + 18., cz.center().y - 11.), txt_w, title_txt, bold(15.5), title_col);
        text_at(ui, pos2(cz.left() + 18., cz.center().y + 11.), txt_w, sub_txt, bold(12.), sub_col);
        if trailing_chevron {
            ui.painter().text(
                pos2(cz.right() - 18., cz.center().y),
                Align2::CENTER_CENTER,
                "\u{e768}",
                ico(14.),
                if ch > 0.2 { accent(ui) } else { C::from_white_alpha(200) },
            );
        }
    }
    fn art(&mut self, ui: &Ui, r: Rect, t: &Track, radius: u8) -> C {
        if ui.is_rect_visible(r) && let Some(key) = &t.cover
            && let Some((tex, color)) = self.load_cover(key,r.width()*ui.ctx().pixels_per_point()>350.).or_else(||self.art.get(key).cloned())
        {
            let ratio = tex.size_vec2() / r.size();
            let uv = Rect::from_center_size(
                pos2(0.5, 0.5),
                Vec2::splat(ratio.x.min(ratio.y)) / ratio,
            );
            let image = egui::Image::new((tex.id(), r.size()))
                .uv(uv)
                .corner_radius(radius);
            image.paint_at(ui, r);
            return color[0];
        }
        let n = t
            .title
            .bytes()
            .fold(0u32, |a, b| a.wrapping_mul(31).wrapping_add(b as u32));
        let c = [
            C::from_rgb(64, 14, 24),
            C::from_rgb(26, 26, 28),
            C::from_rgb(96, 18, 32),
            C::from_rgb(18, 18, 20),
            C::from_rgb(44, 12, 18),
        ][n as usize % 5];
        ui.painter().rect_filled(r, radius, c);
        ui.painter().text(
            r.center(),
            Align2::CENTER_CENTER,
            "\u{e8d6}",
            ico(r.height() * 0.42),
            C::from_white_alpha(163),
        );
        c
    }
    fn welcome(&mut self, ui: &mut Ui) {
        let w = ui.available_width();
        let h = if w < 700. { 224. } else { 268. };
        let (r, _) = ui.allocate_exact_size(vec2(w, h), Sense::hover());
        let mut mesh = Mesh::default();
        for i in 0..=38u32 {
            let x = if i <= 19 {
                r.left() + i as f32
            } else {
                r.right() - (38 - i) as f32
            };
            let k = (x - r.left()) / w;
            let inset = if k < 0.5 { x - r.left() } else { r.right() - x };
            let y = if inset >= 18. {
                0.
            } else {
                18. - (324. - (18. - inset.max(0.)).powi(2)).max(0.).sqrt()
            };
            let curve = k * k;
            let color = if self.db.light {
                C::from_rgb(
                    (28. + 178. * curve) as u8,
                    (12. + 14. * curve) as u8,
                    (16. + 28. * curve) as u8,
                )
            } else {
                C::from_rgb(
                    (11. + 172. * curve) as u8,
                    (11. + 11. * curve) as u8,
                    (14. + 22. * curve) as u8,
                )
            };
            mesh.colored_vertex(pos2(x, r.top() + y), color);
            mesh.colored_vertex(pos2(x, r.bottom() - y), color);
            if i > 0 {
                let a = i * 2;
                mesh.add_triangle(a - 2, a - 1, a);
                mesh.add_triangle(a, a - 1, a + 1);
            }
        }
        ui.painter().add(mesh);
        paint_gloss_overlay(ui, r, 18., true);
        ui.painter().rect_stroke(
            r,
            18.,
            Stroke::new(1.0_f32, C::from_white_alpha(44)),
            StrokeKind::Inside,
        );
        record(ui, r, self.logo.id());
        let x = r.left() + 26.;
        let y = r.center().y;
        let width = w - h * 1.1 - 32.;
        for (offset, text, font, color) in [
            (-64., "SONUS", bold(12.), C::from_rgb(255, 198, 204)),
            (
                -27.,
                "YouTube Music Desktop",
                bold(if w < 650. { 28. } else { 36. }),
                C::WHITE,
            ),
            (
                12.,
                "Stream songs, mixes & live lyrics. Local folders remain optional.",
                body(if w < 650. { 13. } else { 15. }),
                C::from_white_alpha(216),
            ),
        ] {
            text_at(ui, pos2(x, y + offset), width, text, font, color);
        }
        ui.scope_builder(
            UiBuilder::new()
                .max_rect(Rect::from_min_size(pos2(x, y + 43.), vec2(width, 38.)))
                .layout(Layout::left_to_right(Align::Center)),
            |ui| {
                let add_btn = ui.add(
                    Button::new(title("Search Music", 14.).color(C::WHITE))
                        .fill(C::from_rgb(250, 36, 60))
                        .stroke(Stroke::new(0.9_f32, C::from_white_alpha(95)))
                        .corner_radius(20)
                        .min_size(vec2(126., 38.)),
                );
                paint_gloss_overlay(ui, add_btn.rect, 20., add_btn.hovered());
                if add_btn.on_hover_cursor(CursorIcon::PointingHand).clicked() {
                    self.go(Search);
                    self.focus = true;
                }
                let files_btn = ui.add(
                    Button::new(title("Local folders", 14.).color(C::WHITE))
                        .fill(C::from_white_alpha(20))
                        .stroke(Stroke::new(0.8_f32, C::from_white_alpha(44)))
                        .corner_radius(20)
                        .min_size(vec2(116., 38.)),
                );
                paint_liquid_drop(
                    ui,
                    files_btn.rect,
                    20.,
                    if files_btn.hovered() { 0.88 } else { 0.42 },
                    false,
                );
                if files_btn
                    .on_hover_cursor(CursorIcon::PointingHand)
                    .clicked()
                {
                    self.pick(true)
                }
            },
        );
        ui.advance_cursor_after_rect(r);
        ui.add_space(11.);
        section(ui, "More ways to listen");
        for (emb, label, description, page) in [
            (
                Emblem::CloudStream,
                "Open a stream",
                "Play or save a direct audio link inside Sonus",
                Source,
            ),
            (
                Emblem::SearchGlass,
                "Search songs & artists",
                "Find tracks, albums, playlists & live lyrics",
                Search,
            ),
        ] {
            let (r, res) = ui.allocate_exact_size(vec2(w, 66.), Sense::click());
            let h_t = ui.ctx().animate_bool(res.id, res.hovered());
            ui.painter().rect_filled(
                r,
                12.,
                if h_t > 0.01 {
                    surface(ui)
                } else {
                    tint(ui, 10)
                },
            );
            paint_gloss_overlay(ui, r, 12., h_t > 0.25);
            let p = pos2(r.left() + 30., r.center().y);
            ui.painter().circle_filled(p, 20. + h_t * 1.5, tint(ui, 18));
            paint_vector_emblem(
                ui,
                Rect::from_center_size(p, Vec2::splat(24.)),
                emb,
                accent(ui),
            );
            text_at(ui, p + vec2(34., -10.), w - 114., label, bold(15.5), fg(ui));
            text_at(
                ui,
                p + vec2(34., 10.),
                w - 114.,
                description,
                bold(12.5),
                muted(ui),
            );
            ui.painter().text(
                pos2(r.right() - 20., p.y),
                Align2::CENTER_CENTER,
                "\u{e76c}",
                ico(13.),
                if h_t > 0.25 { fg(ui) } else { muted(ui) },
            );
            if res.on_hover_cursor(CursorIcon::PointingHand).clicked() {
                self.go(page)
            }
            ui.add_space(6.);
        }
    }
    fn home_page(&mut self, ui: &mut Ui) {
        self.ensure_home_recommendations();
        if let Some(info) = self.update_info.clone()
            && info.is_newer
            && !self.update_banner_dismissed
        {
            glass_card(ui, |ui| {
                ui.horizontal_wrapped(|ui| {
                    ui.label(
                        RichText::new(format!("Sonus {} is available on GitHub", info.version))
                            .font(bold(14.))
                            .color(accent(ui)),
                    );
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if ui.button("Dismiss").clicked() {
                            self.update_banner_dismissed = true;
                        }
                        if pill(ui, "Update on GitHub")
                            && let Err(e) = accounts::open(&info.url)
                        {
                            self.notify(e.to_string());
                        }
                    });
                });
            });
            ui.add_space(8.);
        }
        let all_ids = self.db.all();
        let picks = self.picks();
        let avail_w = ui.available_width();

        let mut seen = std::collections::HashSet::new();
        let local_recent: Vec<usize> = self
            .db
            .history
            .iter()
            .copied()
            .filter(|i| seen.insert(*i))
            .take(12)
            .collect();
        let yt_recent = self.yt.recent_tracks.clone();
        let yt_cached: Vec<innertube::YtTrack> =
            self.db.yt_mix_cache.iter().map(Into::into).collect();

        if all_ids.is_empty() && yt_recent.is_empty() && yt_cached.is_empty() {
            self.welcome(ui);
        } else {
            let hero_yt = yt_recent.first().or_else(|| yt_cached.first()).cloned();
            let hero_id = picks
                .first()
                .copied()
                .filter(|&i| i < self.db.tracks.len())
                .or_else(|| local_recent.first().copied())
                .or_else(|| all_ids.first().copied());
            let hero_track = hero_yt
                .as_ref()
                .map(|yt| Track {
                    title: yt.title.clone(),
                    artist: yt.artist.clone(),
                    cover: (!yt.thumbnail_url.is_empty()).then(|| yt.thumbnail_url.clone()),
                    ..Default::default()
                })
                .or_else(|| hero_id.and_then(|id| self.db.tracks.get(id).cloned()))
                .unwrap_or_default();
            let hero_color = hero_track
                .cover
                .as_ref()
                .and_then(|k| self.art.get(k).map(|(_, p)| p[0]));
            let card_h: f32 = if avail_w >= 1100. { 188. } else { 164. };
            glass_card_tinted(ui, hero_color, 18., 18, |ui| {
                ui.horizontal(|ui| {
                    let art_sz = (card_h - 32.).clamp(112., 156.);
                    let (ar, ares) = ui.allocate_exact_size(Vec2::splat(art_sz), Sense::click());
                    let a_h = ui.ctx().animate_bool(ares.id, ares.hovered());
                    let az = zoom_rect(ar, a_h, 0.);
                    self.art(ui, az, &hero_track, 14);
                    paint_gloss_overlay(ui, az, 14., a_h > 0.25);
                    if ares.on_hover_cursor(CursorIcon::PointingHand).clicked() {
                        if !yt_recent.is_empty() {
                            self.yt_play(yt_recent.clone(), 0, false);
                        } else if !yt_cached.is_empty() {
                            self.yt_play(yt_cached.clone(), 0, false);
                        } else if !picks.is_empty() {
                            self.play((*picks).clone(), 0);
                        }
                    }
                    ui.add_space(14.);
                    ui.vertical(|ui| {
                        ui.label(
                            RichText::new("PERSONAL MIX  ·  YOUTUBE MUSIC")
                                .font(bold(11.5))
                                .color(accent(ui)),
                        );
                        ui.add_space(2.);
                        ui.label(title("Your Daily Mix", 26.));
                        let sub_line = if !yt_recent.is_empty() || !yt_cached.is_empty() {
                            format!(
                                "{} recent YT tracks  •  {} saved favorites  •  {} mixes",
                                yt_recent.len(),
                                self.db.yt_favorites.len(),
                                yt_cached.len().max(picks.len()).max(4)
                            )
                        } else {
                            format!(
                                "{} library tracks  •  {} mixes & recommendations",
                                all_ids.len(),
                                picks.len()
                            )
                        };
                        ui.label(RichText::new(sub_line).color(muted(ui)).size(13.));
                        ui.add_space(10.);
                        ui.horizontal_wrapped(|ui| {
                            if !yt_recent.is_empty() && pill(ui, "Play Recent") {
                                self.yt_play(yt_recent.clone(), 0, false);
                            } else if !yt_cached.is_empty() && pill(ui, "Play Discovery Mix") {
                                self.yt_play(yt_cached.clone(), 0, false);
                            } else if !picks.is_empty() && pill(ui, "Play Mix") {
                                self.play((*picks).clone(), 0);
                            }
                            if yt_recent.len() > 1 && gloss_chip(ui, false, "Shuffle YT History") {
                                use rand::seq::SliceRandom;
                                let mut s = yt_recent.clone();
                                s.shuffle(&mut rand::thread_rng());
                                self.yt_play(s, 0, false);
                            } else if picks.len() > 1 && gloss_chip(ui, false, "Shuffle Mix") {
                                use rand::seq::SliceRandom;
                                let mut s = (*picks).clone();
                                s.shuffle(&mut rand::thread_rng());
                                self.play(s, 0);
                            }
                            if gloss_chip(ui, false, "Search") {
                                self.go(Search);
                                self.focus = true;
                            }
                        });
                    });
                });
            });
        }

        // ---- 1. MIX SECTION ----
        struct MixCard {
            title: String,
            sub: String,
            cover: Option<Track>,
            emblem: Emblem,
            play_ids: Option<Vec<usize>>,
            open_browse: Option<(String, Option<String>)>,
            search_q: Option<String>,
        }
        let mut mix_cards: Vec<MixCard> = Vec::new();
        if let Some(&first_pick) = picks.first()
            && let Some(cover_track) = self.db.tracks.get(first_pick).cloned()
        {
            mix_cards.push(MixCard {
                title: "Made for You".into(),
                sub: format!("{} tracks", picks.len()),
                cover: Some(cover_track),
                emblem: Emblem::SparkMix,
                play_ids: Some((*picks).clone()),
                open_browse: None,
                search_q: None,
            });
        }
        let favs: Vec<usize> = all_ids
            .iter()
            .copied()
            .filter(|&i| self.db.tracks[i].favorite)
            .collect();
        if let Some(&first_fav) = favs.first()
            && let Some(cover_track) = self.db.tracks.get(first_fav).cloned()
        {
            mix_cards.push(MixCard {
                title: "Favorites Mix".into(),
                sub: format!("{} favorites", favs.len()),
                cover: Some(cover_track),
                emblem: Emblem::Waveform,
                play_ids: Some(favs),
                open_browse: None,
                search_q: None,
            });
        }
        let mut by_genre: std::collections::BTreeMap<String, Vec<usize>> = Default::default();
        for &id in &all_ids {
            let g = self.db.tracks[id].genre.trim();
            if !g.is_empty() {
                by_genre.entry(g.to_string()).or_default().push(id);
            }
        }
        for (g, list) in by_genre {
            if list.len() >= 2 && mix_cards.len() < 6 {
                mix_cards.push(MixCard {
                    title: format!("{g} Mix"),
                    sub: format!("{} tracks", list.len()),
                    cover: Some(self.db.tracks[list[0]].clone()),
                    emblem: Emblem::Headphones,
                    play_ids: Some(list),
                    open_browse: None,
                    search_q: None,
                });
            }
        }
        if let Some(hr) = &self.yt.home_recs {
            for shelf in &hr.shelves {
                for item in &shelf.items {
                    if let innertube::YtEntry::Browse(b) = item
                        && mix_cards.len() < 12
                    {
                        mix_cards.push(MixCard {
                            title: b.title.clone(),
                            sub: if b.subtitle.is_empty() {
                                "Discovery Mix".into()
                            } else {
                                b.subtitle.clone()
                            },
                            cover: (!b.thumbnail_url.is_empty()).then(|| Track {
                                title: b.title.clone(),
                                cover: Some(b.thumbnail_url.clone()),
                                ..Default::default()
                            }),
                            emblem: Emblem::SparkMix,
                            play_ids: None,
                            open_browse: Some((b.browse_id.clone(), b.params.clone())),
                            search_q: None,
                        });
                    }
                }
            }
        }
        if !self.db.yt_favorites.is_empty() && mix_cards.len() < 8 {
            let first = &self.db.yt_favorites[0];
            mix_cards.push(MixCard {
                title: "YT Favorites Mix".into(),
                sub: format!("{} liked tracks", self.db.yt_favorites.len()),
                cover: (!first.thumbnail_url.is_empty()).then(|| Track {
                    title: first.title.clone(),
                    cover: Some(first.thumbnail_url.clone()),
                    ..Default::default()
                }),
                emblem: Emblem::Waveform,
                play_ids: None,
                open_browse: None,
                search_q: Some(format!("{} {}", first.title, first.artist)),
            });
        }
        if !yt_cached.is_empty() && mix_cards.len() < 8 {
            let first = &yt_cached[0];
            mix_cards.push(MixCard {
                title: "Discovery Replay".into(),
                sub: format!("{} YT picks cached", yt_cached.len()),
                cover: (!first.thumbnail_url.is_empty()).then(|| Track {
                    title: first.title.clone(),
                    cover: Some(first.thumbnail_url.clone()),
                    ..Default::default()
                }),
                emblem: Emblem::SparkMix,
                play_ids: None,
                open_browse: None,
                search_q: Some(first.title.clone()),
            });
        }
        for (q_title, q_sub, emb, q_str) in [
            (
                "Daily Discovery Mix",
                "Fresh trending hits",
                Emblem::SparkMix,
                "top hits 2025",
            ),
            (
                "Late Night Drive",
                "Dark synth & chill",
                Emblem::Moon,
                "late night chill synth",
            ),
            (
                "High Energy Mix",
                "Upbeat bass & pulse",
                Emblem::Bolt,
                "workout hip hop energy",
            ),
            (
                "Acoustic Focus",
                "Clean vocals & stripped",
                Emblem::Headphones,
                "acoustic chill hits",
            ),
        ] {
            if mix_cards.len() < 4 {
                mix_cards.push(MixCard {
                    title: q_title.into(),
                    sub: q_sub.into(),
                    cover: None,
                    emblem: emb,
                    play_ids: None,
                    open_browse: None,
                    search_q: Some(q_str.into()),
                });
            }
        }
        if !mix_cards.is_empty() {
            section(ui, "Mix");
            let cols = ((avail_w / 188.).floor() as usize).clamp(2, 6);
            let card_w = (avail_w - 14. * (cols - 1) as f32) / cols as f32;
            egui::Grid::new("home_mix_grid")
                .spacing(vec2(14., 16.))
                .show(ui, |ui| {
                    for (idx, m) in mix_cards.into_iter().take(cols * 2).enumerate() {
                        ui.vertical(|ui| {
                            ui.set_width(card_w);
                            let (r, res) = ui.allocate_exact_size(
                                vec2(card_w, card_w.min(210.)),
                                Sense::click(),
                            );
                            let alpha = ui.ctx().animate_bool(res.id, res.hovered());
                            let press = if res.is_pointer_button_down_on() {
                                1.0
                            } else {
                                0.0
                            };
                            let a = zoom_rect(r, alpha, press);
                            if let Some(cov) = m.cover {
                                self.art(ui, a, &cov, 14);
                            } else {
                                ui.painter().rect_filled(a, 14., surface(ui));
                                paint_vector_emblem(
                                    ui,
                                    Rect::from_center_size(
                                        a.center(),
                                        Vec2::splat(a.height() * 0.46),
                                    ),
                                    m.emblem,
                                    accent(ui),
                                );
                            }
                            paint_gloss_overlay(ui, a, 14., alpha > 0.25);
                            if alpha > 0.02 {
                                ui.painter().rect_filled(
                                    a,
                                    14.,
                                    C::from_black_alpha((alpha * 60.) as u8),
                                );
                                let orb = a.right_bottom() - vec2(24., 24.);
                                ui.painter().circle_filled(
                                    orb,
                                    16. * alpha.clamp(0.4, 1.0),
                                    accent(ui).gamma_multiply(alpha),
                                );
                                ui.painter().text(
                                    orb,
                                    Align2::CENTER_CENTER,
                                    "\u{e768}",
                                    ico(14.),
                                    C::from_white_alpha((255. * alpha) as u8),
                                );
                            }
                            ui.add_space(6.);
                            ui.add(Label::new(title(&m.title, 14.)).truncate());
                            ui.add(
                                Label::new(RichText::new(&m.sub).font(bold(12.)).color(muted(ui)))
                                    .truncate(),
                            );
                            if res.on_hover_cursor(CursorIcon::PointingHand).clicked() {
                                if let Some(ids) = m.play_ids {
                                    self.play(ids, 0);
                                } else if let Some((bid, params)) = m.open_browse {
                                    self.go(YtMusic);
                                    self.yt_browse(bid, params, true);
                                } else if let Some(q) = m.search_q {
                                    self.go(Search);
                                    self.search_scope = SearchScope::YouTubeMusic;
                                    self.unified_yt_search(q, innertube::SearchFilter::All);
                                }
                            }
                        });
                        if idx % cols == cols - 1 {
                            ui.end_row();
                        }
                    }
                });
        }

        // ---- 2. RECENT SECTION ----
        if !self.db.hide_recents && (!yt_recent.is_empty() || !local_recent.is_empty()) {
            section(ui, "Recently Played");
            let cols = ((avail_w / 185.).floor() as usize).clamp(2, 7);
            let card_w = (avail_w - 14. * (cols - 1) as f32) / cols as f32;
            let mut entries: Vec<(Track, Option<usize>, Option<usize>)> = Vec::new();
            let mut seen_titles = std::collections::HashSet::new();
            for (yi, yt) in yt_recent.iter().enumerate() {
                if entries.len() >= cols * 2 {
                    break;
                }
                if !seen_titles.insert(behavior::identity(&yt.title, &yt.artist)) {
                    continue;
                }
                entries.push((
                    Track {
                        title: yt.title.clone(),
                        artist: yt.artist.clone(),
                        seconds: yt.duration_secs,
                        cover: (!yt.thumbnail_url.is_empty()).then(|| yt.thumbnail_url.clone()),
                        ..Default::default()
                    },
                    None,
                    Some(yi),
                ));
            }
            for &id in &local_recent {
                if entries.len() >= cols * 2 {
                    break;
                }
                let tr = &self.db.tracks[id];
                if !tr.title.trim().is_empty()
                    && !seen_titles.insert(behavior::identity(&tr.title, &tr.artist))
                {
                    continue;
                }
                entries.push((tr.clone(), Some(id), None));
            }
            egui::Grid::new("home_recent_grid")
                .spacing(vec2(14., 16.))
                .show(ui, |ui| {
                    for (idx, (tr, loc_id, yt_idx)) in entries.into_iter().enumerate() {
                        ui.vertical(|ui| {
                            ui.set_width(card_w);
                            let (r, res) =
                                ui.allocate_exact_size(Vec2::splat(card_w), Sense::click());
                            let alpha = ui.ctx().animate_bool(res.id, res.hovered());
                            let press = if res.is_pointer_button_down_on() {
                                1.0
                            } else {
                                0.0
                            };
                            let a = zoom_rect(r, alpha, press);
                            self.art(ui, a, &tr, 12);
                            paint_gloss_overlay(ui, a, 12., alpha > 0.25);
                            if alpha > 0.02 {
                                ui.painter().rect_filled(
                                    a,
                                    12.,
                                    C::from_black_alpha((alpha * 65.) as u8),
                                );
                                let orb = a.right_bottom() - vec2(24., 24.);
                                ui.painter().circle_filled(
                                    orb,
                                    16. * alpha.clamp(0.4, 1.0),
                                    accent(ui).gamma_multiply(alpha),
                                );
                                ui.painter().text(
                                    orb,
                                    Align2::CENTER_CENTER,
                                    "\u{e768}",
                                    ico(14.),
                                    C::from_white_alpha((255. * alpha) as u8),
                                );
                            }
                            ui.add_space(6.);
                            ui.add(Label::new(title(&tr.title, 13.5)).truncate());
                            let sub = if tr.artist.is_empty() {
                                if tr.seconds > 0. {
                                    clock(tr.seconds)
                                } else {
                                    tr.format.clone()
                                }
                            } else if tr.seconds > 0. {
                                format!("{} · {}", tr.artist, clock(tr.seconds))
                            } else {
                                tr.artist.clone()
                            };
                            ui.add(
                                Label::new(RichText::new(&sub).font(bold(12.)).color(muted(ui)))
                                    .truncate(),
                            );
                            if res.on_hover_cursor(CursorIcon::PointingHand).clicked() {
                                if let Some(id) = loc_id {
                                    self.play(vec![id], 0);
                                } else if let Some(yi) = yt_idx {
                                    self.yt_play(yt_recent.clone(), yi, false);
                                }
                            }
                        });
                        if idx % cols == cols - 1 {
                            ui.end_row();
                        }
                    }
                });
        }

        // ---- 3. RECOMMENDATIONS SECTION ----
        if !self.db.hide_picks {
            let mut rec_yt: Vec<innertube::YtTrack> = Vec::new();
            if let Some(hr) = &self.yt.home_recs {
                for shelf in &hr.shelves {
                    for item in &shelf.items {
                        if let innertube::YtEntry::Track(t) = item
                            && !rec_yt.iter().any(|x| behavior::same(x, t))
                        {
                            rec_yt.push(t.clone());
                        }
                    }
                }
            }
            if rec_yt.is_empty() {
                for saved in &self.db.yt_mix_cache {
                    let t: innertube::YtTrack = saved.into();
                    if !rec_yt.iter().any(|x| behavior::same(x, &t)) {
                        rec_yt.push(t);
                    }
                }
            }
            if !picks.is_empty() {
                self.shelf(ui, "Recommended for You", &picks);
            }
            if !rec_yt.is_empty() {
                section(
                    ui,
                    if picks.is_empty() {
                        "Recommended for You"
                    } else {
                        "Discover More"
                    },
                );
                let cols = ((avail_w / 185.).floor() as usize).clamp(2, 7);
                let card_w = (avail_w - 14. * (cols - 1) as f32) / cols as f32;
                egui::Grid::new("home_discover_grid")
                    .spacing(vec2(14., 16.))
                    .show(ui, |ui| {
                        for (idx, yt) in rec_yt.iter().take(cols * 2).enumerate() {
                            ui.vertical(|ui| {
                                ui.set_width(card_w);
                                let thumb = Track {
                                    title: yt.title.clone(),
                                    cover: (!yt.thumbnail_url.is_empty())
                                        .then(|| yt.thumbnail_url.clone()),
                                    ..Default::default()
                                };
                                let (r, res) =
                                    ui.allocate_exact_size(Vec2::splat(card_w), Sense::click());
                                let alpha = ui.ctx().animate_bool(res.id, res.hovered());
                                let press = if res.is_pointer_button_down_on() {
                                    1.0
                                } else {
                                    0.0
                                };
                                let a = zoom_rect(r, alpha, press);
                                self.art(ui, a, &thumb, 12);
                                paint_gloss_overlay(ui, a, 12., alpha > 0.25);
                                if alpha > 0.02 {
                                    ui.painter().rect_filled(
                                        a,
                                        12.,
                                        C::from_black_alpha((alpha * 65.) as u8),
                                    );
                                    let orb = a.right_bottom() - vec2(24., 24.);
                                    ui.painter().circle_filled(
                                        orb,
                                        16. * alpha.clamp(0.4, 1.0),
                                        accent(ui).gamma_multiply(alpha),
                                    );
                                    ui.painter().text(
                                        orb,
                                        Align2::CENTER_CENTER,
                                        "\u{e768}",
                                        ico(14.),
                                        C::from_white_alpha((255. * alpha) as u8),
                                    );
                                }
                                ui.add_space(6.);
                                ui.add(Label::new(title(&yt.title, 13.5)).truncate());
                                ui.add(
                                    Label::new(
                                        RichText::new(&yt.artist).size(12.).color(muted(ui)),
                                    )
                                    .truncate(),
                                );
                                if res.on_hover_cursor(CursorIcon::PointingHand).clicked() {
                                    self.yt_play(rec_yt.clone(), idx, false);
                                }
                            });
                            if idx % cols == cols - 1 {
                                ui.end_row();
                            }
                        }
                    });
            }
        }
        if !all_ids.is_empty() {
            let mut recent_added = all_ids;
            recent_added.reverse();
            self.shelf(ui, "Recently Added", &recent_added);
        }
    }
    fn shelf(&mut self, ui: &mut Ui, name: &str, ids: &[usize]) {
        if ids.is_empty() {
            return;
        }
        section(ui, name);
        let avail = ui.available_width();
        let cols = ((avail / 185.).floor() as usize)
            .clamp(2, 7)
            .min(ids.len().max(2));
        let w = (avail - 14. * (cols - 1) as f32) / cols as f32;
        let show_count = ids.len().min(cols * 2);
        egui::Grid::new(ui.id().with(("shelf_grid", name)))
            .spacing(vec2(14., 16.))
            .show(ui, |ui| {
                for (idx, &i) in ids.iter().take(show_count).enumerate() {
                    ui.vertical(|ui| {
                        ui.set_width(w);
                        let t = self.db.tracks[i].clone();
                        let (r, res) = ui.allocate_exact_size(Vec2::splat(w), Sense::click());
                        let alpha = ui.ctx().animate_bool_with_time(
                            res.id,
                            res.hovered(),
                            ui.style().animation_time,
                        );
                        let press = if res.is_pointer_button_down_on() {
                            1.0
                        } else {
                            0.0
                        };
                        let a = zoom_rect(r, alpha, press);
                        self.art(ui, a, &t, 12);
                        paint_gloss_overlay(ui, a, 12., alpha > 0.25);
                        if alpha > 0.01 {
                            ui.painter().rect_filled(
                                a,
                                12.,
                                C::from_black_alpha((alpha * 60.) as u8),
                            );
                            let orb = a.right_bottom() - vec2(24., 24.);
                            ui.painter().circle_filled(
                                orb,
                                16. * alpha.clamp(0.4, 1.0),
                                accent(ui).gamma_multiply(alpha),
                            );
                            ui.painter().text(
                                orb,
                                Align2::CENTER_CENTER,
                                "\u{e768}",
                                ico(14.),
                                C::from_white_alpha((255. * alpha) as u8),
                            );
                        }
                        ui.add_space(6.);
                        ui.add(Label::new(title(&t.title, 13.5)).truncate());
                        let sub = if t.artist.is_empty() {
                            &t.format
                        } else {
                            &t.artist
                        };
                        ui.add(
                            Label::new(RichText::new(sub).size(12.).color(muted(ui))).truncate(),
                        );
                        if res.on_hover_cursor(CursorIcon::PointingHand).clicked() {
                            self.play(ids.to_vec(), idx)
                        }
                    });
                    if idx % cols == cols - 1 {
                        ui.end_row();
                    }
                }
            });
    }
    fn group_cards(
        &mut self,
        ui: &mut Ui,
        groups: std::collections::BTreeMap<String, Vec<usize>>,
        album: bool,
    ) {
        self.group_tiles(ui, groups, album);
    }
    fn rows(&mut self, ui: &mut Ui, ids: &[usize]) {
        if ids.is_empty() {
            ui.add_space(14.);
            ui.label(match self.page {
                Search => "No matches in your library.",
                Queue => "Choose a song or add tracks from a song’s menu.",
                Favorites => {
                    "Right-click a song and choose Favorite, or use the star in the player."
                }
                Downloads => "Songs saved inside Sonus will appear here.",
                History => "Played tracks will appear here.",
                List(_) => "Choose Add songs to search your library or find a song online.",
                _ => "Add audio files or a music folder to get started.",
            });
            return;
        }
        let ordered = matches!(self.page, Queue | List(_));
        let w = ui.available_width();
        let pitch = 58.;
        let top = ui.cursor().top();
        let start = (((ui.clip_rect().top() - top) / pitch).floor() as usize).min(ids.len());
        let end = (((ui.clip_rect().bottom() - top) / pitch).ceil() as usize)
            .min(ids.len())
            .max(start);
        ui.add_space(start as f32 * pitch);
        for (j, &i) in ids.iter().enumerate().take(end).skip(start) {
            ui.push_id((j, i), |ui| {
                let t = self.db.tracks[i].clone();
                let active = self.remote.is_none()
                    && self.db.current() == Some(i)
                    && (!matches!(self.page, Queue) || self.db.cursor == j);
                let (r, _) = ui.allocate_exact_size(vec2(w, 53.), Sense::hover());
                let right = if ordered { 159. } else { 109. };
                let mut click = r;
                click.max.x -= right;
                let res = ui
                    .interact(click, ui.id().with("track"), Sense::click_and_drag())
                    .on_hover_cursor(CursorIcon::PointingHand);
                let h_r = ui.ctx().animate_bool(res.id.with("zr"), res.hovered());
                if h_r > 0.01
                    || active
                    || self.selection.as_ref().is_some_and(|set| set.contains(&j))
                {
                    let fill_a = if active { 22 } else { (14. * h_r) as u8 };
                    ui.painter().rect_filled(r, 9., tint(ui, fill_a));
                }
                if active {
                    ui.painter().rect_filled(
                        Rect::from_min_size(
                            pos2(r.left() + 2., r.top() + 10.),
                            vec2(3.0, (r.height() - 20.).max(8.)),
                        ),
                        1.5,
                        accent(ui),
                    );
                }
                let p = pos2(r.left() + 10., r.center().y);
                let art_base = Rect::from_center_size(p + vec2(20., 0.), Vec2::splat(40.));
                let art = zoom_rect(art_base, h_r * 0.65, 0.);
                self.art(ui, art, &t, 6);
                paint_gloss_overlay(ui, art, 6., h_r > 0.25);
                if self.selection.as_ref().is_some_and(|set| set.contains(&j)) {
                    ui.painter().rect_filled(art, 5., accent(ui));
                    ui.painter().text(
                        art.center(),
                        Align2::CENTER_CENTER,
                        "\u{e73e}",
                        ico(17.),
                        C::WHITE,
                    );
                } else if res.hovered() || active {
                    ui.painter().rect_filled(art, 5., C::from_black_alpha(120));
                    if active && self.engine.playing() && !res.hovered() {
                        let t = if self.db.reduce {
                            0.0
                        } else {
                            ui.ctx().request_repaint();
                            ui.input(|i| i.time) as f32
                        };
                        for k in 0..4 {
                            let h = 11. + 7. * (t * (6. + k as f32) + k as f32 * 2.4).sin();
                            ui.painter().rect_filled(
                                Rect::from_center_size(
                                    art.center() + vec2(k as f32 * 5. - 7.5, 0.),
                                    vec2(3., h),
                                ),
                                1.,
                                C::WHITE,
                            );
                        }
                    } else {
                        ui.painter().text(
                            art.center(),
                            Align2::CENTER_CENTER,
                            if active && self.engine.playing() {
                                "\u{e769}"
                            } else {
                                "\u{e768}"
                            },
                            ico(17.),
                            C::WHITE,
                        );
                    }
                }
                let col = if w > 660. { w * 0.4 } else { w - right - 64. };
                text_at(
                    ui,
                    p + vec2(52., -10.),
                    col,
                    &t.title,
                    body(14.5),
                    if active { accent(ui) } else { fg(ui) },
                );
                text_at(
                    ui,
                    p + vec2(52., 10.),
                    col,
                    if t.artist.is_empty() {
                        &t.format
                    } else {
                        &t.artist
                    },
                    body(12.5),
                    muted(ui),
                );
                if w > 660. {
                    text_at(
                        ui,
                        p + vec2(col + 76., 0.),
                        w - col - right - 87.,
                        &t.album,
                        body(13.),
                        muted(ui),
                    )
                }
                if res.drag_stopped() && res.drag_delta().x.abs() > 55. {
                    self.enqueue(i, res.drag_delta().x > 0.)
                }
                if res.clicked() {
                    if let Some(set) = &mut self.selection {
                        if !set.remove(&j) {
                            set.insert(j);
                        }
                    } else if active && self.engine.sink.is_some() {
                        self.action(Action::Toggle)
                    } else if self.page == Queue {
                        self.request(j, 0.)
                    } else {
                        self.play(ids.to_vec(), j)
                    }
                }
                let mut menu = false;
                ui.scope_builder(
                    UiBuilder::new()
                        .max_rect(Rect::from_min_size(
                            pos2(r.right() - right, p.y - 17.),
                            vec2(right, 34.),
                        ))
                        .layout(Layout::left_to_right(Align::Center)),
                    |ui| {
                        ui.spacing_mut().item_spacing.x = 0.;
                        if ordered && self.selection.is_none() {
                            for (up, g) in [(true, "\u{e70e}"), (false, "\u{e70d}")] {
                                let k = if up { j.wrapping_sub(1) } else { j + 1 };
                                if k < ids.len() {
                                    let (rect, r) =
                                        ui.allocate_exact_size(vec2(25., 30.), Sense::click());
                                    ui.painter().text(
                                        rect.center(),
                                        Align2::CENTER_CENTER,
                                        g,
                                        ico(12.),
                                        if r.hovered() { fg(ui) } else { muted(ui) },
                                    );
                                    if r.on_hover_cursor(CursorIcon::PointingHand).clicked() {
                                        if let List(name) = &self.page {
                                            if let Some(v) = self.db.lists.get_mut(name) {
                                                v.swap(j, k)
                                            }
                                        } else {
                                            self.db.queue.swap(j, k);
                                            self.db.original.clear();
                                            if self.db.cursor == j {
                                                self.db.cursor = k
                                            } else if self.db.cursor == k {
                                                self.db.cursor = j
                                            }
                                        }
                                        self.dirty();
                                    }
                                } else {
                                    ui.add_space(25.)
                                }
                            }
                        }
                        if glyph(
                            ui,
                            if t.favorite { "\u{e735}" } else { "\u{e734}" },
                            "Favorite",
                            t.favorite,
                        )
                        .clicked()
                        {
                            self.db.tracks[i].favorite = !t.favorite;
                            self.dirty()
                        }
                        ui.add_sized(
                            [46., 25.],
                            Label::new(RichText::new(clock(t.seconds)).size(12.).color(muted(ui))),
                        );
                        let more = glyph(ui, "\u{e712}", "Song menu", false);
                        if more.clicked() {
                            menu = true
                        }
                        Popup::menu(&more).show(|ui| self.song_menu(ui, i, j));
                    },
                );
                ui.advance_cursor_after_rect(r);
                if !menu {
                    res.context_menu(|ui| self.song_menu(ui, i, j));
                }
            });
        }
        ui.add_space((ids.len() - end) as f32 * pitch);
    }
    fn enqueue(&mut self, i: usize, next: bool) {
        let at = if next {
            (self.db.cursor + 1).min(self.db.queue.len())
        } else {
            self.db.queue.len()
        };
        self.db.queue.insert(at, i);
        self.db.original.clear();
        self.dirty();
        self.notify(if next {
            "Added to Play Next"
        } else {
            "Added to queue"
        });
    }
    fn song_menu(&mut self, ui: &mut Ui, id: usize, index: usize) {
        if ui
            .button(if self.db.tracks[id].favorite {
                "Remove favorite"
            } else {
                "Favorite"
            })
            .clicked()
        {
            self.db.tracks[id].favorite = !self.db.tracks[id].favorite;
            self.dirty();
            ui.close()
        }
        for (name, next) in [("Play next", true), ("Add to queue", false)] {
            if ui.button(name).clicked() {
                self.enqueue(id, next);
                ui.close()
            }
        }
        ui.menu_button("Add to playlist", |ui| {
            if ui.button("New playlist").clicked() {
                self.new_list = Some((String::new(), Some(id)));
                ui.close()
            }
            for (name, list) in &mut self.db.lists {
                if ui.button(name).clicked() {
                    list.push(id);
                    self.dirty();
                    ui.close();
                    break;
                }
            }
        });
        if let List(s) = &self.page
            && ui.button("Remove from playlist").clicked()
        {
            self.db.lists.get_mut(s).unwrap().remove(index);
            self.dirty();
            ui.close()
        }
        if self.page == Queue
            && self.db.queue.get(index) == Some(&id)
            && index != self.db.cursor
            && ui.button("Remove from queue").clicked()
        {
            self.db.queue.remove(index);
            self.db.original.clear();
            if index < self.db.cursor {
                self.db.cursor -= 1
            }
            self.dirty();
            ui.close()
        }
        let item = &self.db.tracks[id];
        if !item.artist.is_empty() && ui.button("Go to artist").clicked() {
            self.go(Group(self.db.tracks[id].artist.clone(), false));
            ui.close()
        }
        if !self.db.tracks[id].album.is_empty() && ui.button("Go to album").clicked() {
            self.go(Group(self.db.tracks[id].album.clone(), true));
            ui.close()
        }
        if ui.button("Song info").clicked() {
            self.info = Some(id);
            ui.close()
        }
        if ui.button("Remove from library").clicked() {
            if self.db.current() == Some(id) {
                self.action(Action::Stop)
            }
            self.db.hidden.insert(id);
            self.db.history.retain(|x| *x != id);
            for list in self.db.lists.values_mut() {
                list.retain(|x| *x != id)
            }
            self.db.cursor = self.db.queue[..self.db.cursor]
                .iter()
                .filter(|x| **x != id)
                .count();
            self.db.queue.retain(|x| *x != id);
            self.db.cursor = self.db.cursor.min(self.db.queue.len().saturating_sub(1));
            self.db.original.clear();
            self.dirty();
            ui.close();
        }
    }
}
use super::Event;
impl App {
    fn settings(&mut self, ui: &mut Ui) {
        let mut change = false;
        let l = crate::i18n::tr(&self.db.language);
        let sw = ui.available_width().min(890.);
        ui.vertical_centered(|ui|{
 ui.set_width(sw);ui.with_layout(Layout::top_down(Align::Min),|ui|{
 ui.horizontal(|ui|{
let width=(ui.available_width()-407.).max(140.);
    let r=ui.add(TextEdit::singleline(&mut self.settings_query).desired_width(width).font(body(15.)).hint_text("Search settings").margin(Margin::symmetric(12,10)));
    if r.has_focus()&&ui.input(|i|i.key_pressed(Key::Escape)){self.settings_query.clear()}
    if self.settings_query.is_empty(){ui.add_space(32.)}else if glyph(ui,"\u{e711}","Clear",false).clicked(){self.settings_query.clear()}
ui.with_layout(Layout::right_to_left(Align::Center),|ui|{
if ui.button("GitHub").on_hover_text(integrations::PROJECT_URL).clicked(){if let Err(e)=accounts::open(integrations::PROJECT_URL){self.notify(e.to_string())}}
if ui.button("Library & privacy").clicked(){self.go(Data)}
let accounts=ui.button("Accounts");
#[cfg(feature="qa")] if self.qa_active{ui.ctx().data_mut(|d|d.insert_temp(Id::new("verify-accounts"),accounts.rect.center()));}
if accounts.clicked(){self.go(Account)}
});
 });
 ui.add_space(8.);
 if self.settings_query.trim().is_empty(){
 ui.horizontal_wrapped(|ui|{
     ui.spacing_mut().item_spacing=vec2(5.,5.);
     for(tab,label) in [(4u8,"Appearance"),(1,"Output"),(2,"Playback"),(6,"Equalizer"),(3,"Content"),(5,"Language"),(7,"Storage"),(8,"Shortcuts"),(10,"Updates"),(0,"All")]{
        if gloss_chip(ui,self.settings_tab==tab,label){self.settings_tab=tab;}
     }
 });
 }
 let mut matches=0u8;

        let q = self.settings_query.trim().to_ascii_lowercase();
        let stab = self.settings_tab;
let mut show_sec=|tab_id:u8,keywords:&str|{
 let hit=if q.is_empty(){stab==0||stab==tab_id}else{q.split_whitespace().all(|word|keywords.contains(word))};
 if hit{matches+=1}hit
};
if !q.is_empty()&&show_sec(9,"accounts sign in google spotify youtube music session drive sync discord scrobbling last.fm login connection"){
section(ui,"Accounts");glass_card(ui,|ui|{
 ui.label("Manage sign-in, connected services and Google Drive backups.");
 if pill(ui,"Open accounts"){self.go(Account)}
});}
let show_audio = show_sec(
            1,
"audio output device wasapi exclusive shared winmm pcm bit-perfect balance pipeline",
        );
        if show_audio {
            section(ui, l.audio_output);
            glass_card(ui, |ui| {
                let old_output = self.db.output.clone();
                let old_mode = self.db.output_mode;
                let old_pcm = self.db.output_pcm_mode;
                let old_bp = self.db.bit_perfect_mode;
                ui.horizontal_wrapped(|ui| {
                    ComboBox::from_id_salt("output")
                        .width(290.)
                        .selected_text(if old_output.is_empty() {
                            "System default"
                        } else {
                            &old_output
                        })
                        .show_ui(ui, |ui| {
                            ui.selectable_value(&mut self.db.output, String::new(), "System default");
                            for (_, name) in &self.devices {
                                ui.selectable_value(&mut self.db.output, name.clone(), name);
                            }
                        });
                    if ui.button("Refresh devices").clicked() {
                        self.devices = wave::devices();
                    }
                    if pill(ui, "Audio Pipeline…") {
                        self.pipeline_open = true;
                    }
                });
                ui.add_space(6.);
#[cfg(windows)]{
                ui.horizontal_wrapped(|ui| {
                    ui.add_sized([145., 26.], Label::new(RichText::new("Driver route").color(muted(ui))));
                    for (m, label) in [
                        (0u8, "Auto (WASAPI Shared)"),
                        (1u8, "WASAPI Exclusive"),
                        (2u8, "WinMM Legacy"),
                    ] {
                        if gloss_chip(ui, self.db.output_mode == m, label) {
                            self.db.output_mode = m;
                        }
                    }
                });
                ui.horizontal_wrapped(|ui| {
                    ui.add_sized(
                        [145., 26.],
                        Label::new(RichText::new("Exclusive PCM format").color(muted(ui))),
                    );
                    for (p, label) in [
                        (0u8, "Auto"),
                        (1u8, "16-bit"),
                        (2u8, "24-bit"),
                        (3u8, "32-bit float"),
                    ] {
                        if gloss_chip(ui, self.db.output_pcm_mode == p, label) {
                            self.db.output_pcm_mode = p;
                        }
                    }
                });
}
                ui.add_space(4.);
                setting_toggle(
                    ui,
                    &mut self.db.bit_perfect_mode,
                    "Bit-Perfect DSP Bypass",
                    "Bypass EQ, normalization, balance & speed; the audio device may still resample",
                );
                if old_output != self.db.output
                    || old_mode != self.db.output_mode
                    || old_pcm != self.db.output_pcm_mode
                    || old_bp != self.db.bit_perfect_mode
                {
                    change = true;
                    if self.engine.sink.is_some() && self.remote.is_none() && self.engine.playing() {
                        let t = self.engine.time();
                        self.request(self.db.cursor, 0.);
                        self.resume_pending = Some(t);
                    } else {
                        self.notify("Output configuration applies when playback opens or resumes.")
                    }
                }
                let route_summary = self
                    .engine
                    .output_info()
                    .as_ref()
                    .map(wave::OutputInfo::summary_line)
                    .unwrap_or_else(|| "System audio (opens on playback)".into());
                ui.add_space(2.);
                ui.label(RichText::new(route_summary).color(muted(ui)).size(12.5));
                ui.add_space(4.);
                ui.horizontal(|ui| {
                    ui.label("Left");
                    change |= ui
                        .add(
                            Slider::new(&mut self.db.balance, -1.0..=1.0)
                                .step_by(0.02)
                                .show_value(false),
                        )
                        .changed();
                    ui.label("Right");
                    if ui.button("Center").clicked() {
                        self.db.balance = 0.;
                        change = true;
                    }
                });
            });
        }
        let show_playback = show_sec(
            2,
            "playback loudness lufs normalize silence autoplay speed crossfade automix smart fade",
        );
        if show_playback {
            section(ui, l.playback);
            glass_card(ui, |ui| {
                change |= setting_toggle(
                    ui,
                    &mut self.db.loudness_normalization,
                    "Loudness normalization",
                    "-14 LUFS target with soft peak limiter",
                );
                change |= setting_toggle(
                    ui,
                    &mut self.db.skip_silence,
                    "Skip silent passages",
                    "Shorten gaps longer than 250 ms",
                );
                change |= setting_toggle(
                    ui,
                    &mut self.db.autoplay,
                    "Autoplay recommendations",
                    "Continue with recommendations when the queue finishes",
                );
                ui.add_space(4.);
                for (label, value, range, unit) in [
                    ("Speed", &mut self.db.speed, 0.5..=2., "×"),
                    ("Crossfade", &mut self.db.fade, 0.0..=12., " s"),
                ] {
                    ui.horizontal(|ui| {
                        ui.add_sized([110., 30.], Label::new(label));
                        change |= ui
                            .add(Slider::new(value, range).step_by(0.05).suffix(unit))
                            .changed();
                    });
                }
                ui.label(
                    RichText::new("Speed also changes pitch. Crossfade applies to local tracks longer than twice the fade.")
                        .color(muted(ui))
                        .size(12.5),
                );
                ui.add_space(4.);
                change |= setting_toggle(
                    ui,
                    &mut self.db.smart_fade,
                    "Smart Fade (AutoMix)",
                    "Beat-synced transitions with automatic phrase alignment",
                );
                if self.db.smart_fade {
                    ui.indent("automix_opts", |ui| {
                        change |= setting_toggle(
                            ui,
                            &mut self.db.automix_advanced,
                            "Advanced DJ transitions",
                            "Beatmatch, bass swap & filter sweeps between local tracks",
                        );
                        ui.horizontal_wrapped(|ui| {
                            ui.label("Phrase length");
                            for (bars, label) in [(0u8, "Auto"), (8, "8 bars"), (16, "16 bars")] {
                                if ui
                                    .selectable_label(self.db.automix_phrase_bars == bars, label)
                                    .clicked()
                                {
                                    self.db.automix_phrase_bars = bars;
                                    change = true;
                                }
                            }
                        });
                        change |= setting_toggle(
                            ui,
                            &mut self.db.automix_artwork,
                            "Show AutoMix transition window on scrubber",
                            "",
                        );
                        if self.remote.is_none()
                            && let Some(id) = self.db.current()
                        {
                            let path = &self.db.tracks[id].path;
                            if let Some(a) = self.analyzer.get(path) {
                                let status = if a.bpm > 0.0 {
                                    format!(
                                        "Current track: {:.1} BPM · grid confidence {:.0}% · content end {}",
                                        a.bpm,
                                        a.beat_confidence * 100.0,
                                        clock(a.content_end_time as f32)
                                    )
                                } else {
                                    "Current track: no beat grid detected (plain crossfade fallback)".into()
                                };
                                ui.label(RichText::new(status).size(12.5).color(muted(ui)));
                            } else {
                                ui.label(
                                    RichText::new("Analyzing current track in background…")
                                        .size(12.5)
                                        .color(muted(ui)),
                                );
                            }
                        }
                    });
                }
            });
        }
if show_sec(6,"eq equalizer bands tone bass audio preset treble balance spectrum"){
            section(ui, l.equalizer);
            glass_card(ui, |ui| {
ui.horizontal(|ui|{ui.label(title("Graphic equalizer",15.));ui.with_layout(Layout::right_to_left(Align::Center),|ui|{change |= gloss_switch(ui,&mut self.db.equalizer_enabled).changed();});});
                        if self.db.bit_perfect_mode {
                            ui.label(
                                RichText::new("Bypassed while Bit-Perfect DSP bypass is active")
                                    .color(accent(ui))
                                    .size(12.),
                            );
                        } else if self.db.equalizer_enabled {
                            let curve_preview = audio::build_curve_from_library(&self.db);
                            ui.label(
                                RichText::new(format!(
                                    "Make-up preamp: {:+.1} dB  •  Soft limiter active",
                                    curve_preview.preamp_db
                                ))
                                .color(muted(ui))
                                .size(12.),
                            );
                        }
ui.add_space(6.);ui.horizontal_wrapped(|ui| {
for (m,label) in [(0u8,"10-Band"),(1,"Tone Grid"),(2,"5-Band Classic")] {
                            let active = self.db.equalizer_mode == m;
                            let r = ui.add(
                                Button::new(RichText::new(label).size(12.5).color(if active {
                                    C::WHITE
                                } else {
                                    fg(ui)
                                }))
                                .fill(if active { accent(ui) } else { tint(ui, 16) })
                                .corner_radius(14),
                            );
                            paint_gloss_overlay(ui, r.rect, 14., active || r.hovered());
                            if r.on_hover_cursor(CursorIcon::PointingHand).clicked() {
                                self.db.equalizer_mode = m;
                                change = true;
                            }
                        }
                    });

                ui.add_space(8.);
                match self.db.equalizer_mode {
                    1 => {
                        ui.horizontal(|ui| {
                            let (rect, resp) =
                                ui.allocate_exact_size(Vec2::splat(224.), Sense::click_and_drag());
                            if (resp.dragged() || resp.clicked())
                                && let Some(pos) = resp.interact_pointer_pos()
                            {
                                let nx = ((pos.x - rect.left()) / rect.width()).clamp(0., 1.);
                                let ny = (1. - ((pos.y - rect.top()) / rect.height())).clamp(0., 1.);
                                self.db.equalizer_tone_x = ((nx * 10.) - 5.).round();
                                self.db.equalizer_tone_y = ((ny * 10.) - 5.).round();
                                change = true;
                            }
                            let p = ui.painter();
                            let bg = if self.db.light {
                                C::from_rgba_unmultiplied(16, 16, 20, 20)
                            } else {
                                C::from_rgb(9, 9, 12)
                            };
                            p.rect_filled(rect, 16.0, bg);
                            paint_gloss_overlay(ui, rect, 16.0, resp.hovered());
                            p.rect_stroke(
                                rect,
                                16.0,
                                Stroke::new(1.0_f32, C::from_white_alpha(36)),
                                egui::StrokeKind::Inside,
                            );
                            let c = rect.center();
                            p.line_segment(
                                [
                                    Pos2::new(rect.left() + 8., c.y),
                                    Pos2::new(rect.right() - 8., c.y),
                                ],
                                Stroke::new(1.0_f32, tint(ui, 30)),
                            );
                            p.line_segment(
                                [
                                    Pos2::new(c.x, rect.top() + 8.),
                                    Pos2::new(c.x, rect.bottom() - 8.),
                                ],
                                Stroke::new(1.0_f32, tint(ui, 30)),
                            );
                            let px = rect.left() + ((self.db.equalizer_tone_x + 5.) / 10.) * rect.width();
                            let py =
                                rect.bottom() - ((self.db.equalizer_tone_y + 5.) / 10.) * rect.height();
                            let center_puck = Pos2::new(px, py);
                            let ac = accent(ui);
                            p.circle_filled(
                                center_puck,
                                20.,
                                C::from_rgba_unmultiplied(ac.r(), ac.g(), ac.b(), 42),
                            );
                            p.circle_filled(center_puck, 9., ac);
                            p.circle_filled(center_puck, 4., C::WHITE);
                            p.text(
                                Pos2::new(rect.left() + 10., c.y - 10.),
                                egui::Align2::LEFT_BOTTOM,
                                "Warm",
                                F::proportional(11.5),
                                muted(ui),
                            );
                            p.text(
                                Pos2::new(rect.right() - 10., c.y - 10.),
                                egui::Align2::RIGHT_BOTTOM,
                                "Bright",
                                F::proportional(11.5),
                                muted(ui),
                            );
                            p.text(
                                Pos2::new(c.x, rect.top() + 8.),
                                egui::Align2::CENTER_TOP,
                                "Forward",
                                F::proportional(11.5),
                                muted(ui),
                            );
                            p.text(
                                Pos2::new(c.x, rect.bottom() - 8.),
                                egui::Align2::CENTER_BOTTOM,
                                "Scoop",
                                F::proportional(11.5),
                                muted(ui),
                            );

                            ui.add_space(8.);
                            ui.vertical(|ui| {
                                ui.label(format!(
                                    "Tilt (250 Hz / 4 kHz): {:+.1} dB",
                                    self.db.equalizer_tone_x * 1.2
                                ));
                                ui.label(format!(
                                    "Contour (1 kHz): {:+.1} dB",
                                    self.db.equalizer_tone_y * 1.2
                                ));
                                ui.add_space(6.);
                                ui.horizontal(|ui| {
                                    ui.label("Bandwidth:");
                                    if ui
                                        .selectable_label(!self.db.equalizer_focused, "Broad")
                                        .clicked()
                                    {
                                        self.db.equalizer_focused = false;
                                        change = true;
                                    }
                                    if ui
                                        .selectable_label(self.db.equalizer_focused, "Focused")
                                        .clicked()
                                    {
                                        self.db.equalizer_focused = true;
                                        change = true;
                                    }
                                });
                                ui.add_space(6.);
                                if ui.button("Center (0, 0)").clicked() {
                                    self.db.equalizer_tone_x = 0.;
                                    self.db.equalizer_tone_y = 0.;
                                    change = true;
                                }
                            });
                        });
                    }
                    2 => {
                        ui.horizontal_wrapped(|ui| {
                            for (name, preset) in [
                                ("Flat", [0.; 5]),
                                ("Bass", [5., 3., 0., -1., 0.]),
                                ("Vocal", [-2., -1., 3., 2., 0.]),
                                ("Bright", [0., 0., 1., 3., 4.]),
                            ] {
                                let is_cur = self
                                    .db
                                    .eq
                                    .iter()
                                    .zip(preset.iter())
                                    .all(|(a, b)| (a - b).abs() < 0.05);
                                if gloss_chip(ui, is_cur, name) {
                                    self.db.eq = preset;
                                    change = true
                                }
                            }
                        });
                        ui.add_space(8.);
                        let eq_w = ui.available_width().max(320.);
                        let (eq_rect, eq_resp) =
                            ui.allocate_exact_size(vec2(eq_w, 188.), Sense::click_and_drag());
                        let p = ui.painter();
                        p.rect_filled(
                            eq_rect,
                            14.,
                            if self.db.light {
                                C::from_rgba_unmultiplied(16, 16, 20, 14)
                            } else {
                                C::from_rgb(8, 8, 10)
                            },
                        );
                        paint_gloss_overlay(ui, eq_rect, 14., false);
                        p.rect_stroke(
                            eq_rect,
                            14.,
                            Stroke::new(0.9_f32, C::from_white_alpha(28)),
                            StrokeKind::Inside,
                        );
                        let plot_top = eq_rect.top() + 18.;
                        let plot_bot = eq_rect.bottom() - 38.;
                        let plot_h = (plot_bot - plot_top).max(40.);
                        let left_pad = 44.;
                        let right_pad = 16.;
                        let plot_w = (eq_rect.width() - left_pad - right_pad).max(120.);
                        let y_for_db = |db: f32| -> f32 {
                            plot_top + ((12. - db.clamp(-12., 12.)) / 24.) * plot_h
                        };
                        for (db, txt) in [(12.0f32, "+12"), (0.0, "0dB"), (-12.0, "-12")] {
                            let y = y_for_db(db);
                            p.line_segment(
                                [
                                    pos2(eq_rect.left() + left_pad, y),
                                    pos2(eq_rect.right() - right_pad, y),
                                ],
                                Stroke::new(
                                    if db == 0.0 { 1.1_f32 } else { 0.7_f32 },
                                    C::from_white_alpha(if db == 0.0 { 44 } else { 16 }),
                                ),
                            );
                            p.text(
                                pos2(eq_rect.left() + left_pad - 6., y),
                                Align2::RIGHT_CENTER,
                                txt,
                                F::proportional(10.),
                                muted(ui),
                            );
                        }
                        let col_w = plot_w / 5.0;
                        if (eq_resp.dragged() || eq_resp.clicked())
                            && let Some(pos) = eq_resp.interact_pointer_pos()
                        {
                            let idx = (((pos.x - (eq_rect.left() + left_pad)) / col_w).floor()
                                as isize)
                                .clamp(0, 4) as usize;
                            let norm = (1. - ((pos.y - plot_top) / plot_h)).clamp(0., 1.);
                            self.db.eq[idx] = (((norm * 24.0) - 12.0) * 2.0).round() / 2.0;
                            change = true;
                        }
                        if eq_resp.double_clicked() {
                            self.db.eq = [0.; 5];
                            change = true;
                        }
                        let zero_y = y_for_db(0.);
                        let ac = accent(ui);
                        for (i, (&val, &hz)) in self.db.eq.iter().zip(audio::BANDS.iter()).enumerate() {
                            let cx = eq_rect.left() + left_pad + col_w * (i as f32 + 0.5);
                            let cy = y_for_db(val);
                            p.line_segment(
                                [pos2(cx, plot_top), pos2(cx, plot_bot)],
                                Stroke::new(1.5_f32, C::from_white_alpha(24)),
                            );
                            let bar_top = cy.min(zero_y);
                            let bar_bot = cy.max(zero_y);
                            if (bar_bot - bar_top) > 1.5 {
                                p.rect_filled(
                                    Rect::from_min_max(pos2(cx - 5., bar_top), pos2(cx + 5., bar_bot)),
                                    5.,
                                    ac,
                                );
                            }
                            p.circle_filled(
                                pos2(cx, cy),
                                7.,
                                C::WHITE,
                            );
                            p.circle_stroke(pos2(cx, cy), 7., Stroke::new(1.6_f32, ac));
                            let hz_lbl = if hz >= 1000. {
                                format!("{}k Hz", (hz / 1000.) as u32)
                            } else {
                                format!("{} Hz", hz as u32)
                            };
                            p.text(
                                pos2(cx, eq_rect.bottom() - 22.),
                                Align2::CENTER_CENTER,
                                hz_lbl,
                                bold(10.5),
                                muted(ui),
                            );
                            p.text(
                                pos2(cx, eq_rect.bottom() - 9.),
                                Align2::CENTER_CENTER,
                                format!("{:+.1} dB", val),
                                F::proportional(9.5),
                                if val.abs() > 0.1 { fg(ui) } else { muted(ui) },
                            );
                        }
                        eq_resp.on_hover_text("Click or drag any band · Double-click to reset Flat");
                    }
                    _ => {
                        ui.horizontal_wrapped(|ui| {
                            for preset in audio::EQ_PRESETS {
                                let active = self.db.equalizer_preset == preset.name;
                                let r = ui.add(
                                    Button::new(RichText::new(preset.name).size(12.5).color(if active {
                                        C::WHITE
                                    } else {
                                        fg(ui)
                                    }))
                                    .fill(if active { accent(ui) } else { tint(ui, 16) })
                                    .stroke(Stroke::new(
                                        0.8_f32,
                                        if active {
                                            C::from_white_alpha(90)
                                        } else {
                                            tint(ui, 28)
                                        },
                                    ))
                                    .corner_radius(14),
                                );
                                paint_gloss_overlay(ui, r.rect, 14., active || r.hovered());
                                if r.on_hover_cursor(CursorIcon::PointingHand).clicked() {
                                    self.db.eq10 = preset.bands10;
                                    self.db.equalizer_preset = preset.name.into();
                                    change = true;
                                }
                            }
                        });
                        ui.add_space(8.);
                        let eq_w = ui.available_width().max(320.);
                        let (eq_rect, eq_resp) = ui.allocate_exact_size(
                            vec2(eq_w, 196.),
                            Sense::click_and_drag(),
                        );
                        let p = ui.painter();
                        p.rect_filled(
                            eq_rect,
                            14.,
                            if self.db.light {
                                C::from_rgba_unmultiplied(16, 16, 20, 14)
                            } else {
                                C::from_rgb(8, 8, 10)
                            },
                        );
                        paint_gloss_overlay(ui, eq_rect, 14., false);
                        p.rect_stroke(
                            eq_rect,
                            14.,
                            Stroke::new(0.9_f32, C::from_white_alpha(28)),
                            StrokeKind::Inside,
                        );
                        let top_pad = 18.0;
                        let bot_pad = 40.0;
                        let left_pad = 44.0;
                        let right_pad = 16.0;
                        let plot_top = eq_rect.top() + top_pad;
                        let plot_bot = eq_rect.bottom() - bot_pad;
                        let plot_h = (plot_bot - plot_top).max(40.);
                        let plot_w = (eq_rect.width() - left_pad - right_pad).max(120.);
                        let y_for_db = |db: f32| -> f32 {
                            let t = ((12.0 - db.clamp(-12.0, 12.0)) / 24.0).clamp(0., 1.);
                            plot_top + t * plot_h
                        };
                        for (db, txt) in [
                            (12.0f32, "+12"),
                            (6.0, "+6"),
                            (0.0, "0dB"),
                            (-6.0, "-6"),
                            (-12.0, "-12"),
                        ] {
                            let y = y_for_db(db);
                            p.line_segment(
                                [
                                    pos2(eq_rect.left() + left_pad, y),
                                    pos2(eq_rect.right() - right_pad, y),
                                ],
                                Stroke::new(
                                    if db == 0.0 { 1.1_f32 } else { 0.7_f32 },
                                    if db == 0.0 {
                                        C::from_white_alpha(44)
                                    } else {
                                        C::from_white_alpha(16)
                                    },
                                ),
                            );
                            p.text(
                                pos2(eq_rect.left() + left_pad - 6., y),
                                Align2::RIGHT_CENTER,
                                txt,
                                F::proportional(10.),
                                muted(ui),
                            );
                        }
                        let col_w = plot_w / 10.0;
                        let mut pts = Vec::with_capacity(10);
                        let ac = accent(ui);
                        if (eq_resp.dragged() || eq_resp.clicked())
                            && let Some(pos) = eq_resp.interact_pointer_pos()
                        {
                            let idx = (((pos.x - (eq_rect.left() + left_pad)) / col_w).floor()
                                as isize)
                                .clamp(0, 9) as usize;
                            let norm = (1. - ((pos.y - plot_top) / plot_h)).clamp(0., 1.);
                            let db = (((norm * 24.0) - 12.0) * 2.0).round() / 2.0;
                            self.db.eq10[idx] = db.clamp(-12.0, 12.0);
                            self.db.equalizer_preset = "Custom".into();
                            change = true;
                        }
                        if eq_resp.double_clicked() {
                            self.db.eq10 = [0.; 10];
                            self.db.equalizer_preset = "Flat".into();
                            change = true;
                        }
                        let zero_y = y_for_db(0.0);
                        for (i, (&val, &hz)) in self.db.eq10.iter().zip(audio::BANDS10.iter()).enumerate() {
                            let cx = eq_rect.left() + left_pad + col_w * (i as f32 + 0.5);
                            let cy = y_for_db(val);
                            pts.push(pos2(cx, cy));
                            p.line_segment(
                                [pos2(cx, plot_top), pos2(cx, plot_bot)],
                                Stroke::new(1.0_f32, C::from_white_alpha(20)),
                            );
                            let bar_top = cy.min(zero_y);
                            let bar_bot = cy.max(zero_y);
                            if (bar_bot - bar_top) > 1.5 {
                                let bar_r = Rect::from_min_max(
                                    pos2(cx - 3.5, bar_top),
                                    pos2(cx + 3.5, bar_bot),
                                );
                                p.rect_filled(bar_r, 3.5, ac);
                            }
                            let hz_lbl = if hz >= 1000. {
                                format!("{}k", (hz / 1000.) as u32)
                            } else {
                                format!("{}", hz as u32)
                            };
                            p.text(
                                pos2(cx, eq_rect.bottom() - 22.),
                                Align2::CENTER_CENTER,
                                hz_lbl,
                                F::proportional(10.5),
                                muted(ui),
                            );
                            p.text(
                                pos2(cx, eq_rect.bottom() - 9.),
                                Align2::CENTER_CENTER,
                                format!("{:+.1}", val),
                                F::proportional(9.5),
                                if val.abs() > 0.1 { fg(ui) } else { muted(ui) },
                            );
                        }
                        let mut smooth = Vec::with_capacity(pts.len() * 6);
                        for i in 0..pts.len().saturating_sub(1) {
                            let p0 = if i > 0 { pts[i - 1] } else { pts[i] };
                            let p1 = pts[i];
                            let p2 = pts[i + 1];
                            let p3 = if i + 2 < pts.len() { pts[i + 2] } else { p2 };
                            for s in 0..6 {
                                let t = s as f32 / 6.0;
                                let t2 = t * t;
                                let t3 = t2 * t;
                                let y = 0.5
                                    * ((2.0 * p1.y)
                                        + (-p0.y + p2.y) * t
                                        + (2.0 * p0.y - 5.0 * p1.y + 4.0 * p2.y - p3.y) * t2
                                        + (-p0.y + 3.0 * p1.y - 3.0 * p2.y + p3.y) * t3);
                                let x = p1.x + (p2.x - p1.x) * t;
                                smooth.push(pos2(x, y.clamp(plot_top, plot_bot)));
                            }
                        }
                        if let Some(&last) = pts.last() {
                            smooth.push(last);
                        }
                        p.add(Shape::line(
                            smooth.clone(),
                            Stroke::new(5.0_f32, C::from_rgba_unmultiplied(ac.r(), ac.g(), ac.b(), 65)),
                        ));
                        p.add(Shape::line(smooth, Stroke::new(2.2_f32, ac)));
                        for &pt in &pts {
                            let near = eq_resp
                                .hover_pos()
                                .is_some_and(|hp| hp.distance(pt) < 16.);
                            let r_puck = if near { 6.5 } else { 5.0 };
                            p.circle_filled(
                                pt,
                                r_puck + 3.,
                                C::from_rgba_unmultiplied(ac.r(), ac.g(), ac.b(), 70),
                            );
                            p.circle_filled(pt, r_puck, C::WHITE);
                            p.circle_stroke(pt, r_puck, Stroke::new(1.5_f32, ac));
                        }
                        eq_resp.on_hover_text("Click or drag any band · Double-click to reset Flat");
                    }
                }
            });
        }
        if show_playback {
            section(ui, l.sleep_timer);
            glass_card(ui, |ui| {
                change |= setting_toggle(
                    ui,
                    &mut self.db.sleep_fade,
                    "Fade out over last 10 seconds",
                    "",
                );
                ui.add_space(4.);
                ui.horizontal_wrapped(|ui| {
                    for n in [15, 30, 45, 60] {
                        if ui.button(format!("{n} min")).clicked() {
                            self.end_track = false;
                            self.timer = Some(Instant::now() + Duration::from_secs(n * 60));
                        }
                    }
                    if ui
                        .selectable_label(self.end_track, "After this song")
                        .clicked()
                    {
                        self.timer = None;
                        self.end_track = !self.end_track;
                    }
                    if let Some(t) = self.timer
                        && ui
                            .button(format!(
                                "Cancel • {}",
                                clock(t.saturating_duration_since(Instant::now()).as_secs_f32())
                            ))
                            .clicked()
                    {
                        self.timer = None;
                    }
                });
            });
        }
        if show_sec(
            3,
            "content preference music only filter short non-music repeat recommendations recents picks listen together sidebar",
        ) {
            section(ui, l.content_pref);
            glass_card(ui, |ui| {
                change |= setting_toggle(
                    ui,
                    &mut self.db.prefer_music_only,
                    "Prefer music only",
                    "Prefer audio-only versions outside synced Watch Parties",
                );
                change |= setting_toggle(
                    ui,
                    &mut self.db.filter_non_music_audio,
                    "Filter non-music short clips (< 12 s)",
                    "Hide system alerts and short sound clips from library views",
                );
                change |= setting_toggle(
                    ui,
                    &mut self.db.dont_repeat_suggestions,
                    "Do not repeat recent suggestions",
                    "Exclude recently played songs from generated picks",
                );
                change |= setting_toggle(
                    ui,
                    &mut self.db.show_listen_together_button,
                    "Show Listen Together in sidebar",
                    "",
                );
            });
        }
        if show_sec(
            5,
            "language locale translation english spanish french german portuguese japanese korean chinese hindi russian",
        ) {
            section(ui, l.language);
            glass_card(ui, |ui| {
                let old_lang = self.db.language.clone();
                ui.horizontal(|ui| {
                    ui.label("Display language");
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        ComboBox::from_id_salt("language")
                            .width(220.)
                            .selected_text(crate::i18n::label(&self.db.language))
                            .show_ui(ui, |ui| {
                                for &(code, native_name) in crate::i18n::LANGUAGES {
                                    ui.selectable_value(&mut self.db.language, code.to_string(), native_name);
                                }
                            });
                    });
                });
                if old_lang != self.db.language {
                    change = true;
                }
            });
        }
        if show_sec(
            4,
"appearance gray grey graphite white glass liquid wallpaper light dark theme motion animated artwork canvas tray smtc desktop",
        ) {
self.appearance(ui);section(ui,"Window & motion");glass_card(ui, |ui| {
                change |= setting_toggle(ui, &mut self.db.reduce, "Reduce motion", "");
                change |= setting_toggle(
                    ui,
                    &mut self.db.motion,
                    "Animated artwork colors",
                    "Subtle black & crimson gradient wash on Now Playing",
                );
#[cfg(windows)]{
                change |= setting_toggle(
                    ui,
                    &mut self.db.animated_canvas,
                    "Animated Canvas motion covers",
                    "",
                );
                change |= setting_toggle(
                    ui,
                    &mut self.db.prioritize_spotify_canvas,
                    "Prioritize Spotify Canvas",
                    "Prefer Spotify Canvas loops over Apple Music / Tidal motion covers",
                );
                change |= setting_toggle(
                    ui,
                    &mut self.db.spotify_canvas_auto_hide,
                    "Static album artwork while paused",
                    "",
                );
}
                change |= setting_toggle(ui, &mut self.db.hide_recents, "Hide Recently Played on Home", "");
                change |= setting_toggle(ui, &mut self.db.hide_picks, "Hide Top Picks on Home", "");
                if self.tray_ready() {
                    change |= setting_toggle(
                        ui,
                        &mut self.db.close_to_tray,
                        "Keep playing in system tray",
                        "Minimize to the notification area on close",
                    );
                }
                ui.add_space(4.);
                let old_rpc = self.db.discord_rpc_enabled;
                if setting_toggle(
                    ui,
                    &mut self.db.discord_rpc_enabled,
                    "Discord Rich Presence (PC Desktop, No Login)",
                    "Automatically share your current track with Discord on this PC",
                ) {
                    change = true;
                    if self.db.discord_rpc_enabled && !old_rpc {
                        self.sharing.start_rpc(self.events.clone());
                    } else if !self.db.discord_rpc_enabled && old_rpc {
                        self.sharing.stop_rpc();
                    }
                }
                ui.horizontal_wrapped(|ui| {
                    ui.label(
                        RichText::new(format!(
                            "Media controls: {}   •   Tray: {}",
                            if self.media.is_some() { "Connected" } else { "Unavailable" },
                            if self.tray_ready() { "Connected" } else { "Unavailable" }
                        ))
                        .color(muted(ui))
                        .size(12.5),
                    );
                    if self.tray_ready() && ui.button("Hide to tray now").clicked() {
                        self.hide(ui.ctx());
                    }
                });
            });
} if show_sec(7,"storage cache downloads artwork files clear disk space"){
            section(ui, l.cache_storage);
            glass_card(ui, |ui| {
                let (art_files, art_bytes) = std::fs::read_dir(self.home.join("art"))
                    .map(|rd| {
                        rd.flatten().fold((0usize, 0u64), |(c, b), e| {
                            (c + 1, b + e.metadata().map_or(0, |m| m.len()))
                        })
                    })
                    .unwrap_or((0, 0));
                ui.horizontal_wrapped(|ui| {
                    ui.label(format!(
                        "Artwork cache: {} files ({:.1} MiB)  •  AutoMix tracks analyzed: {}",
                        art_files,
                        art_bytes as f64 / (1024. * 1024.),
                        self.analyzer.entries.len()
                    ));
                    if ui.button("Clear artwork cache").clicked() {
                        if let Ok(rd) = std::fs::read_dir(self.home.join("art")) {
                            for e in rd.flatten() {
                                let _ = std::fs::remove_file(e.path());
                            }
                        }
                        self.art.clear();
                        self.art_used.clear();
                        self.art_failed.clear();
                        self.notify("Artwork cache cleared.");
                    }
                    if !self.analyzer.entries.is_empty() && ui.button("Clear AutoMix cache").clicked() {
                        self.analyzer.entries.clear();
                        let _ = self.analyzer.save(&self.home);
                        self.notify("AutoMix analysis cache cleared.");
                    }
                });
            });
} if show_sec(10,"updates version github release check new version"){
            section(ui, "Version & Updates");
            glass_card(ui, |ui| {
                let current_ver = integrations::APP_VERSION;
                ui.horizontal_wrapped(|ui| {
                    ui.label(
                        RichText::new(format!("Sonus v{current_ver}  •  100% Pure Rust"))
                            .font(bold(14.))
                            .color(fg(ui)),
                    );
                    if self.update_checking {
                        ui.label(RichText::new("Checking GitHub releases…").color(muted(ui)));
                    } else if let Some(info) = &self.update_info {
                        if info.is_newer {
                            ui.label(
                                RichText::new(format!("New version available: {}", info.version))
                                    .font(bold(13.))
                                    .color(accent(ui)),
                            );
                        } else {
                            ui.label(
                                RichText::new(format!("Up to date (latest: {})", info.version))
                                    .color(muted(ui)),
                            );
                        }
                    } else if let Some(err) = &self.update_error {
                        ui.label(
                            RichText::new(format!("Update check unavailable: {err}"))
                                .size(12.5)
                                .color(muted(ui)),
                        );
                    }
                });
                ui.add_space(6.);
                ui.horizontal_wrapped(|ui| {
                    if ui
                        .add_enabled(!self.update_checking, Button::new("Check for updates"))
                        .clicked()
                    {
                        self.check_updates(true);
                    }
                    let target_url = self
                        .update_info
                        .as_ref()
                        .map_or(integrations::RELEASES_URL, |i| i.url.as_str())
                        .to_string();
                    let label = if self.update_info.as_ref().is_some_and(|i| i.is_newer) {
                        "Update on GitHub"
                    } else {
                        "Open Releases on GitHub"
                    };
                    if (self.update_info.as_ref().is_some_and(|i| i.is_newer) && pill(ui, label))
                        || (!self.update_info.as_ref().is_some_and(|i| i.is_newer)
                            && ui.button(label).clicked())
                    {
                        if let Err(e) = accounts::open(&target_url) {
                            self.notify(e.to_string());
                        }
                    }
                });
            });
} if show_sec(8,"keyboard shortcuts hotkeys controls keys"){
            section(ui, l.shortcuts);
            glass_card(ui, |ui| {
                for s in [
                    "Space     Play or pause        •        Ctrl + ← / →     Previous or next",
                    "← / →     Seek 5 seconds        •        ↑ / ↓     Volume",
                    "Ctrl + F     Search        •        Ctrl + O     Open files        •        Ctrl + N     New playlist",
                    "L     Lyrics        •        Q     Queue        •        Esc     Back",
                ] {
                    ui.label(RichText::new(s).size(13.).color(fg(ui)));
                }
            });
        }
if matches==0{ui.add_space(20.);ui.label("No matching settings. Try “audio”, “storage” or “appearance”.");}
        ui.add_space(15.);
        ui.hyperlink_to("Sonus on GitHub",integrations::PROJECT_URL);
ui.label(RichText::new(concat!("Sonus ",env!("CARGO_PKG_VERSION"),"   •   100% Rust   •   GPLv3   •   Inspired by BitChord (kushagrasinghx)")).color(muted(ui)));
            });
        });
        if change {
            self.dirty();
            self.engine.apply(&self.db)
        }
    }
    fn source(&mut self, ui: &mut Ui) {
        self.jobs_view(ui);
        let cols = if ui.available_width() >= 760. { 3 } else { 1 };
        ui.columns(cols, |c| {
            glass_card(&mut c[0], |ui| {
                ui.set_min_height(174.);
                ui.vertical_centered(|ui| {
                    let (ir, _) = ui.allocate_exact_size(Vec2::splat(46.), Sense::hover());
                    paint_vector_emblem(ui, ir, Emblem::FolderAdd, accent(ui));
                    ui.add_space(6.);
                    ui.label(title("Music Folders", 16.));
                    ui.label(
                        RichText::new("Scan folders & subfolders automatically")
                            .font(bold(12.5))
                            .color(muted(ui)),
                    );
                    ui.add_space(10.);
                    if pill(ui, "Add folder") {
                        self.pick(true)
                    }
                });
            });
            if cols == 3 {
                glass_card(&mut c[1], |ui| {
                    ui.set_min_height(174.);
                    ui.vertical_centered(|ui| {
                        let (ir, _) = ui.allocate_exact_size(Vec2::splat(46.), Sense::hover());
                        paint_vector_emblem(ui, ir, Emblem::Waveform, accent(ui));
                        ui.add_space(6.);
                        ui.label(title("Audio Files & M3U", 16.));
                        ui.label(
                            RichText::new("FLAC, MP3, M4A, WAV, OGG & playlists")
                                .font(bold(12.5))
                                .color(muted(ui)),
                        );
                        ui.add_space(10.);
                        ui.horizontal(|ui| {
                            if pill(ui, "Open files") {
                                self.pick(false)
                            }
                            if ui.button("Import M3U").clicked() {
                                self.import_m3u()
                            }
                        });
                    });
                });
                glass_card(&mut c[2], |ui| {
                    ui.set_min_height(174.);
                    ui.vertical_centered(|ui| {
                        let (ir, _) = ui.allocate_exact_size(Vec2::splat(46.), Sense::hover());
                        paint_vector_emblem(ui, ir, Emblem::WebServer, accent(ui));
                        ui.add_space(6.);
                        ui.label(title("WebDAV Server", 16.));
                        ui.label(
                            RichText::new("Connect to personal HTTPS music shares")
                                .font(bold(12.5))
                                .color(muted(ui)),
                        );
                        ui.add_space(10.);
                        if pill(ui, "Browse Server") {
                            self.go(Server)
                        }
                    });
                });
            }
        });
        if cols == 1 {
            ui.add_space(8.);
            glass_card(ui, |ui| {
                ui.horizontal_wrapped(|ui| {
                    if ui.button("Open files").clicked() {
                        self.pick(false)
                    }
                    if ui.button("Import M3U playlist").clicked() {
                        self.import_m3u()
                    }
                    if ui.button("Browse WebDAV server").clicked() {
                        self.go(Server)
                    }
                });
            });
        }
        ui.add_space(12.);
        let two = if ui.available_width() >= 760. { 2 } else { 1 };
        ui.columns(two, |c| {
            glass_card(&mut c[0], |ui| {
                ui.set_min_height(172.);
                ui.horizontal(|ui| {
                    let (ir, _) = ui.allocate_exact_size(Vec2::splat(30.), Sense::hover());
                    paint_vector_emblem(ui, ir, Emblem::CloudStream, accent(ui));
                    ui.label(title("Direct Audio Link", 17.));
                });
                ui.label(
                    RichText::new("Stream or save any direct HTTPS audio file directly inside Sonus.")
                        .font(bold(12.5))
                        .color(muted(ui)),
                );
                ui.add_space(8.);
                let iw = (ui.available_width() - 4.).max(200.);
                ui.add(
                    TextEdit::singleline(&mut self.url)
                        .hint_text("https://example.com/track.flac")
                        .desired_width(iw)
                        .margin(Margin::same(10)),
                );
                ui.add_space(8.);
                ui.add_enabled_ui(audio::direct_url(&self.url).is_ok(), |ui| {
                    ui.horizontal(|ui| {
                        if pill(ui, "Stream") {
                            self.transfer(false)
                        }
                        if ui.button("Save in App").clicked() {
                            self.transfer(true)
                        }
                        if self.remote.is_some() && ui.button("Stop stream").clicked() {
                            self.action(Action::Stop)
                        }
                    });
                });
            });
            if two == 2 {
                glass_card(&mut c[1], |ui| {
                    ui.set_min_height(172.);
                    ui.horizontal(|ui| {
                        ui.label(title("Linked Folders", 17.));
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if !self.db.folders.is_empty() && ui.button("Rescan").clicked() {
                                self.import(self.db.folders.clone(), false)
                            }
                        });
                    });
                    if self.db.folders.is_empty() {
                        ui.label(
                            RichText::new("No folders linked yet. Drag audio files anywhere onto the window or click Add folder above.")
                                .font(bold(12.5))
                                .color(muted(ui)),
                        );
                    } else {
                        for folder in &self.db.folders {
                            ui.label(
                                RichText::new(folder.display().to_string())
                                    .font(bold(12.5))
                                    .color(muted(ui)),
                            );
                        }
                    }
                });
            }
        });
    }
    fn account(&mut self, ui: &mut Ui) {
        section(ui, "Connected services");
        glass_card(ui, |ui| {
            self.sharing_controls(ui);
            self.yt_cookie_card(ui);
            if ui.button("Google Drive backup & sync").clicked() {
                self.go(DriveBackup)
            }
        });
        ui.add_space(10.);
        if self.net_busy {
            ui.horizontal(|ui| {
                ui.spinner();
                ui.label("Waiting for the service…");
            });
            return;
        }
        if let Some(session) = &self.session {
            let service = session.service;
            ui.horizontal(|ui| {
                ui.label(title(service.label(), 20.));
                if ui.button("Sign out").clicked() {
                    self.session = None;
                    self.results.clear();
                    self.net_title.clear();
                    self.online_query.clear();
                }
            });
            if self.session.is_none() {
                return;
            }
            ui.label("Read-only access. Songs open on the provider’s website.");
            ui.horizontal_wrapped(|ui| {
                if ui.button("Playlists").clicked() {
                    self.fetch(Query::Playlists, "Playlists".into())
                }
                if ui.button("Liked songs").clicked() {
                    self.fetch(Query::Liked, "Liked songs".into())
                }
                let response = ui
                    .add(TextEdit::singleline(&mut self.online_query).hint_text("Search catalog"));
                if (ui.button("Search").clicked()
                    || response.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)))
                    && !self.online_query.trim().is_empty()
                {
                    self.fetch(
                        Query::Search(self.online_query.clone()),
                        "Search results".into(),
                    )
                }
            });
            if !self.net_title.is_empty() {
                section(ui, &self.net_title);
                if self.results.is_empty() {
                    ui.label("No results.");
                }
            }
            let mut open = None;
            for entry in &self.results {
                if ui
                    .button(format!("{}   •   {}", entry.name, entry.subtitle))
                    .clicked()
                {
                    open = Some(entry.clone())
                }
            }
            if let Some(e) = open {
                if let Some(id) = e.playlist {
                    self.fetch(Query::Tracks(id), e.name)
                } else if let Err(error) = accounts::open(&e.url) {
                    self.notify(error.to_string())
                }
            }
        } else {
            ui.label("Browse playlists and liked songs, or search a catalog. Sign-in opens your browser. Sessions last until you quit or the access token expires.");
            section(ui, "YouTube");
            ui.label("Select a Google desktop OAuth client JSON with YouTube Data API access.");
            if ui.button("Choose client and sign in").clicked()
                && let Some(path) = rfd::FileDialog::new()
                    .add_filter("Desktop OAuth client", &["json"])
                    .pick_file()
            {
                self.login(Service::Google, path.to_string_lossy().into())
            }
            section(ui, "Spotify");
            ui.label("Register http://127.0.0.1:43829/ as the redirect URI for your Spotify app.");
            ui.add(
                TextEdit::singleline(&mut self.client_id)
                    .hint_text("Spotify client ID")
                    .desired_width(330.),
            );
            if ui
                .add_enabled(
                    !self.client_id.trim().is_empty(),
                    Button::new("Sign in to Spotify"),
                )
                .clicked()
            {
                self.login(Service::Spotify, self.client_id.clone())
            }
        }
    }
    fn page_header(&mut self, ui: &mut Ui) {
        let page = self.page.clone();
        let l = crate::i18n::tr(&self.db.language);
        let name: String = match &page {
            Server => "WebDAV".into(),
            Replay => l.replay.into(),
            Data => "Library & privacy".into(),
            Home => l.home.into(),
            Search => l.search.into(),
            New => l.new_releases.into(),
            Songs => l.songs.into(),
            Albums => l.albums.into(),
            Artists => l.artists.into(),
            Group(n, _) | List(n) => n.clone(),
            Mix => l.made_for_you.into(),
            History => l.history.into(),
            Favorites => l.favorites.into(),
            Downloads => l.downloads.into(),
            Settings => l.settings.into(),
            Source => l.add_music.into(),
            Account => l.accounts.into(),
            YtMusic => l.yt_music.into(),
            Spotify => l.spotify.into(),
            SpotifyPlaylist(_) => self
                .sp
                .active_playlist
                .as_ref()
                .map(|(p, _)| p.name.clone())
                .unwrap_or_else(|| "Spotify Playlist".into()),
            ListenTogether => l.listen_together.into(),
            DriveBackup => "Google Drive Backup".into(),
            DriveDevices => "Drive Devices".into(),
            Queue => l.queue.into(),
            Lyrics => l.lyrics.into(),
            Player => l.now_playing.into(),
        };
        ui.horizontal(|ui| {
            ui.set_min_height(34.);
            if !self.back.is_empty() && glyph_compact(ui, "\u{e76b}", "Back", false).clicked() {
                self.prev_page()
            }
            ui.add(Label::new(title(&name, 28.)).truncate());
        });
        ui.add_space(6.);
        ui.separator();
        ui.add_space(10.);
    }
    fn yt_track_rows(
        &mut self,
        ui: &mut Ui,
        tracks: &[innertube::YtTrack],
        playlist_remove: Option<&str>,
        empty_msg: &str,
    ) {
        if tracks.is_empty() {
            ui.add_space(10.);
            ui.label(RichText::new(empty_msg).color(muted(ui)));
            return;
        }
        let w = ui.available_width();
        let active_id = self
            .active_yt_track()
            .map(|t| t.video_id.clone())
            .unwrap_or_default();
        let pl_names = self.db.playlist_names();
        let mut play_idx: Option<usize> = None;
        let mut toggle_fav: Option<innertube::YtTrack> = None;
        let mut add_pl: Option<(String, innertube::YtTrack)> = None;
        let mut rem_pl: Option<String> = None;
        let mut save_idx: Option<usize> = None;

        for (j, t) in tracks.iter().enumerate() {
            ui.push_id(("yt_lib_row", &t.video_id, j), |ui| {
                let active = !active_id.is_empty() && active_id == t.video_id;
                let (row_r, bg_res) = ui.allocate_exact_size(vec2(w, 58.), Sense::hover());
                let h_row = ui
                    .ctx()
                    .animate_bool(bg_res.id, ui.rect_contains_pointer(row_r));
                if active || h_row > 0.01 {
                    ui.painter().rect_filled(
                        row_r,
                        10.,
                        tint(ui, if active { 24 } else { (14. * h_row) as u8 }),
                    );
                }
                if active {
                    ui.painter().rect_filled(
                        Rect::from_min_size(
                            pos2(row_r.left() + 2., row_r.top() + 10.),
                            vec2(3.0, (row_r.height() - 20.).max(8.)),
                        ),
                        1.5,
                        accent(ui),
                    );
                }
                ui.scope_builder(
                    UiBuilder::new()
                        .max_rect(row_r.shrink2(vec2(8., 5.)))
                        .layout(Layout::left_to_right(Align::Center)),
                    |ui| {
                        let thumb = Track {
                            title: t.title.clone(),
                            cover: (!t.thumbnail_url.is_empty()).then(|| t.thumbnail_url.clone()),
                            ..Default::default()
                        };
                        let (ar_box, row_res) =
                            ui.allocate_exact_size(vec2(48., 48.), Sense::click());
                        let az = zoom_rect(ar_box, h_row * 0.5, 0.);
                        self.art(ui, az, &thumb, 8);
                        paint_gloss_overlay(ui, az, 8., h_row > 0.25);
                        ui.add_space(10.);
                        let text_w = (ui.available_width() - 180.).max(110.);
                        let click_r = ui.allocate_response(vec2(text_w, 48.), Sense::click());
                        ui.scope_builder(UiBuilder::new().max_rect(click_r.rect), |ui| {
                            ui.add_space(5.);
                            ui.add(Label::new(title(&t.title, 14.5)).truncate());
                            let sub = if t.artist.is_empty() {
                                t.duration_text.clone()
                            } else if t.duration_text.is_empty() {
                                t.artist.clone()
                            } else {
                                format!("{} · {}", t.artist, t.duration_text)
                            };
                            ui.add(
                                Label::new(RichText::new(sub).size(12.5).color(muted(ui)))
                                    .truncate(),
                            );
                        });
                        if row_res.on_hover_cursor(CursorIcon::PointingHand).clicked()
                            || click_r.on_hover_cursor(CursorIcon::PointingHand).clicked()
                        {
                            play_idx = Some(j);
                        }
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if let Some(_) = playlist_remove
                                && glyph(ui, "\u{e74d}", "Remove from playlist", false).clicked()
                            {
                                rem_pl = Some(t.video_id.clone());
                            }
                            if glyph(ui, "\u{e896}", "Save inside Sonus Downloads", false)
                                .clicked()
                            {
                                save_idx = Some(j);
                            }
                            if !pl_names.is_empty() {
                                ui.menu_button("+", |ui| {
                                    for name in &pl_names {
                                        if ui.button(name).clicked() {
                                            add_pl = Some((name.clone(), t.clone()));
                                            ui.close();
                                        }
                                    }
                                });
                            }
                            let is_fav = self.is_yt_favorite(&t.video_id);
                            if glyph(
                                ui,
                                if is_fav { "\u{e735}" } else { "\u{e734}" },
                                if is_fav {
                                    "Remove from Favorites"
                                } else {
                                    "Add to Favorites"
                                },
                                is_fav,
                            )
                            .clicked()
                            {
                                toggle_fav = Some(t.clone());
                            }
                        });
                    },
                );
            });
        }
        if let Some(j) = play_idx {
            if self.page == Search {
                self.yt_play(vec![tracks[j].clone()], 0, false)
            } else {
                self.yt_play(tracks.to_vec(), j, false);
            }
        } else if let Some(t) = toggle_fav {
            self.toggle_yt_favorite(&t);
        } else if let Some((name, t)) = add_pl {
            self.add_yt_to_playlist(&name, &t);
        } else if let Some(vid) = rem_pl
            && let Some(pl) = playlist_remove
        {
            if let Some(list) = self.db.yt_playlists.get_mut(pl) {
                list.retain(|x| x.video_id != vid);
                self.dirty();
            }
        } else if let Some(j) = save_idx {
            self.yt_play(tracks.to_vec(), j, true);
        }
    }
    fn content(&mut self, ui: &mut Ui) {
        let page = self.page.clone();
        match page {
            Home => {
                self.home_page(ui);
            }
            Server => self.network(ui),
            Replay => self.replay(ui),
            Data => self.data_page(ui),
            Settings => self.settings(ui),
            Source => self.source(ui),
            Account => self.account(ui),
            YtMusic => self.yt_music(ui),
            Spotify => self.spotify_page(ui),
            SpotifyPlaylist(_) => self.spotify_playlist_page(ui),
            ListenTogether => self.listen_together_page(ui),
            DriveBackup => self.drive_backup_page(ui),
            DriveDevices => self.drive_devices_page(ui),
            Player => {}
            Lyrics => self.lyric_view(ui),
            Albums | Artists => {
                let album = page == Albums;
                let mut yt_groups: std::collections::BTreeMap<String, Vec<innertube::YtTrack>> =
                    Default::default();
                for t in self
                    .db
                    .yt_favorites
                    .iter()
                    .chain(self.db.yt_recent.iter())
                    .chain(self.db.yt_mix_cache.iter())
                {
                    let key = if album {
                        if t.album.trim().is_empty() {
                            t.title.trim().to_string()
                        } else {
                            t.album.trim().to_string()
                        }
                    } else {
                        t.artist
                            .split(['·', '•', ','])
                            .map(str::trim)
                            .find(|s| {
                                let l = s.to_ascii_lowercase();
                                !s.is_empty()
                                    && !matches!(
                                        l.as_str(),
                                        "song" | "video" | "single" | "ep" | "album" | "playlist"
                                    )
                                    && !l.contains("views")
                                    && !l.contains("plays")
                            })
                            .unwrap_or_default()
                            .to_string()
                    };
                    if !key.is_empty() {
                        let entry = yt_groups.entry(key).or_default();
                        if !entry.iter().any(|x| x.video_id == t.video_id) {
                            entry.push(t.into());
                        }
                    }
                }
                if !yt_groups.is_empty() {
                    section(
                        ui,
                        if album {
                            "YouTube Music Albums & Singles"
                        } else {
                            "YouTube Music Artists"
                        },
                    );
                    self.online_groups(ui, yt_groups, album);
                }
                let mut groups = std::collections::BTreeMap::new();
                for i in self.db.all() {
                    let t = &self.db.tracks[i];
                    let key = if album { &t.album } else { &t.artist };
                    groups.entry(key.clone()).or_insert_with(Vec::new).push(i);
                }
                if !groups.is_empty() {
                    section(
                        ui,
                        if album {
                            "Albums on this PC"
                        } else {
                            "Artists on this PC"
                        },
                    );
                    self.group_cards(ui, groups, album);
                } else if self.db.yt_recent.is_empty() && self.db.yt_favorites.is_empty() {
                    ui.add_space(10.);
                    ui.label(
                        RichText::new(
                            "Add a music folder or save songs to see artists and albums here.",
                        )
                        .color(muted(ui)),
                    );
                    if pill(ui, "Search YouTube Music") {
                        self.go(Search);
                        self.focus = true;
                    }
                }
            }
            _ => {
                if page == Downloads {
                    self.jobs_view(ui);
                    if ui.button("Add music").clicked() {
                        self.go(Source)
                    }
                }
                if let List(n) = &page {
                    self.list_actions(ui, n);
                    if self.playlist_search(ui,n){return}
                }
                if page == Search {
                    self.jobs_view(ui);
                    if self.search_controls(ui) {
                        if self.yt.search_busy {
                            ui.add_space(10.);
                            ui.horizontal(|ui| {
                                ui.spinner();
                                ui.label(title("Searching…", 14.5));
                            });
                        } else if !self.yt.search_error.is_empty() {
                            ui.add_space(6.);
                            ui.colored_label(accent(ui), &self.yt.search_error);
                        } else if let Some(yt_page) = self.yt.search_page.clone() {
                            self.yt_render_page(ui, &yt_page, false);
                        } else {
                            let sug_tracks = self.yt.search_suggest_tracks.clone();
                            if !sug_tracks.is_empty() && !self.query.trim().is_empty() {
                                section(ui, "Suggested Songs");
                                glass_card(ui, |ui| {
                                    self.yt_track_rows(
                                        ui,
                                        &sug_tracks,
                                        None,
                                        "No suggested songs yet.",
                                    );
                                });
                                ui.add_space(8.);
                            }
                            if self.query.trim().is_empty() {
                                section(ui, "Browse categories");
                                let cats = [
                                    (
                                        "Pop & Charts",
                                        "Top global hits",
                                        "top pop hits",
                                        C::from_rgb(165, 28, 52),
                                    ),
                                    (
                                        "Hip-Hop & Rap",
                                        "Heavy bass & flows",
                                        "hip hop rap hits",
                                        C::from_rgb(142, 24, 42),
                                    ),
                                    (
                                        "Electronic & DJ",
                                        "Club, house & synth",
                                        "electronic dance house",
                                        C::from_rgb(118, 24, 58),
                                    ),
                                    (
                                        "Lo-Fi & Focus",
                                        "Beats for coding & calm",
                                        "lofi hip hop study beats",
                                        C::from_rgb(92, 30, 44),
                                    ),
                                    (
                                        "Indie & Rock",
                                        "Guitars & alt anthems",
                                        "indie rock classics",
                                        C::from_rgb(138, 32, 34),
                                    ),
                                    (
                                        "Late Night Chill",
                                        "R&B, soul & midnight",
                                        "late night r&b chill",
                                        C::from_rgb(84, 22, 48),
                                    ),
                                    (
                                        "Acoustic Unplugged",
                                        "Warm voice & strings",
                                        "acoustic songs chill",
                                        C::from_rgb(108, 34, 34),
                                    ),
                                    (
                                        "Trending Music",
                                        "Rising tracks right now",
                                        "trending songs today",
                                        C::from_rgb(185, 24, 48),
                                    ),
                                ];
                                let specs: Vec<(&str, &str, bool)> =
                                    cats.iter().map(|(_, _, cq, _)| (*cq, *cq, false)).collect();
                                self.request_card_covers(&specs);
                                let avail = ui.available_width();
                                let cols = ((avail / 215.).floor() as usize).clamp(2, 4);
                                let cw = (avail - 14. * (cols - 1) as f32) / cols as f32;
                                let mut trig_cat: Option<String> = None;
                                egui::Grid::new("search_cat_grid")
                                    .spacing(vec2(14., 14.))
                                    .show(ui, |ui| {
                                        for (ci, (cname, csub, cq, seed_col)) in
                                            cats.into_iter().enumerate()
                                        {
                                            let (cr, cres) = ui
                                                .allocate_exact_size(vec2(cw, 96.), Sense::click());
                                            let ch = ui.ctx().animate_bool(cres.id, cres.hovered());
                                            let cz = zoom_rect(
                                                cr,
                                                ch * 0.45,
                                                if cres.is_pointer_button_down_on() {
                                                    0.6
                                                } else {
                                                    0.
                                                },
                                            );
                                            self.paint_blended_art_card(
                                                ui, cz, 14., ch, cname, csub, cq, ci, seed_col,
                                                false,
                                            );
                                            if cres
                                                .on_hover_cursor(CursorIcon::PointingHand)
                                                .clicked()
                                            {
                                                trig_cat = Some(cq.into());
                                            }
                                            if ci % cols == cols - 1 {
                                                ui.end_row();
                                            }
                                        }
                                    });
                                if let Some(q) = trig_cat {
                                    let f = self.yt.search_filter;
                                    self.unified_yt_search(q, f);
                                }
                            }
                        }
                        if self.search_scope == SearchScope::YouTubeMusic {
                            return;
                        }
                        section(ui, "Library matches");
                    }
                }
                if page == History {
                    let hist: Vec<innertube::YtTrack> =
                        self.db.yt_recent.iter().map(Into::into).collect();
                    if !hist.is_empty() {
                        ui.horizontal_wrapped(|ui| {
                            if pill(ui, "Play all") {
                                self.yt_play(hist.clone(), 0, false);
                            }
                            if ui.button("Clear YT history").clicked() {
                                self.db.yt_recent.clear();
                                self.yt.recent_tracks.clear();
                                self.dirty();
                            }
                        });
                        ui.add_space(6.);
                    }
                    if !hist.is_empty() {
                        section(ui, "YouTube Music");
                        self.online_tiles(ui, &hist, None);
                        if self.db.history.is_empty() {
                            return;
                        }
                        section(ui, "On this PC");
                    }
                } else if page == Favorites {
                    let favs: Vec<innertube::YtTrack> =
                        self.db.yt_favorites.iter().map(Into::into).collect();
                    if !favs.is_empty() {
                        let width = ui.available_width();
                        ui.horizontal_wrapped(|ui| {
                            ui.add_space(
                                (width * 0.5 - if favs.len() > 1 { 124. } else { 57. }).max(0.),
                            );
                            if pill(ui, "Play favorites") {
                                self.yt_play(favs.clone(), 0, false);
                            }
                            if favs.len() > 1 && ui.button("Shuffle favorites").clicked() {
                                use rand::seq::SliceRandom;
                                let mut s = favs.clone();
                                s.shuffle(&mut rand::thread_rng());
                                self.yt_play(s, 0, false);
                            }
                        });
                        ui.add_space(6.);
                    }
                    if !favs.is_empty() {
                        ui.vertical_centered(|ui| {
                            ui.label(title(
                                format!("YouTube Music  ·  {} saved", favs.len()),
                                16.,
                            ));
                        });
                        ui.add_space(12.);
                        self.online_tiles(ui, &favs, None);
                        if !self.db.all().iter().any(|&i| self.db.tracks[i].favorite) {
                            return;
                        }
                        section(ui, "On this PC");
                    }
                } else if page == Mix {
                    let mut mix_tracks: Vec<innertube::YtTrack> = Vec::new();
                    for t in self
                        .db
                        .yt_favorites
                        .iter()
                        .chain(self.db.yt_recent.iter())
                        .chain(self.db.yt_mix_cache.iter())
                    {
                        let next = innertube::YtTrack::from(t);
                        if !mix_tracks.iter().any(|x| behavior::same(x, &next)) {
                            mix_tracks.push(next);
                        }
                    }
                    if !mix_tracks.is_empty() {
                        ui.horizontal_wrapped(|ui| {
                            if pill(ui, "Play Personal Mix") {
                                self.yt_play(mix_tracks.clone(), 0, false);
                            }
                            if mix_tracks.len() > 1 && ui.button("Shuffle Mix").clicked() {
                                use rand::seq::SliceRandom;
                                let mut s = mix_tracks.clone();
                                s.shuffle(&mut rand::thread_rng());
                                self.yt_play(s, 0, false);
                            }
                        });
                        ui.add_space(6.);
                    }
                    if !mix_tracks.is_empty() {
                        self.online_tiles(ui, &mix_tracks, None);
                        if self.picks().is_empty() {
                            return;
                        }
                        section(ui, "On this PC");
                    }
                } else if page == Songs {
                    let mut saved_yt: Vec<innertube::YtTrack> = Vec::new();
                    for t in self
                        .db
                        .yt_favorites
                        .iter()
                        .chain(self.db.yt_recent.iter())
                        .chain(self.db.yt_mix_cache.iter())
                    {
                        if !saved_yt.iter().any(|x| x.video_id == t.video_id) {
                            saved_yt.push(t.into());
                        }
                    }
                    ui.horizontal_wrapped(|ui| {
                        if saved_yt.is_empty() {
                            ui.add_space((ui.available_width() * 0.5 - 140.).max(0.));
                        }
                        if !saved_yt.is_empty() && pill(ui, "Play all") {
                            self.yt_play(saved_yt.clone(), 0, false);
                        }
                        if ui.button("Search YouTube Music").clicked() {
                            self.search_scope = SearchScope::YouTubeMusic;
                            self.invalidate_search();
                            self.go(Search);
                            self.focus = true;
                        }
                        if ui.button("Add folder").clicked() {
                            self.go(Source);
                        }
                    });
                    ui.add_space(6.);
                    if !saved_yt.is_empty() {
                        section(ui, "YouTube Music");
                        self.online_tiles(ui, &saved_yt, None);
                        if self.db.all().is_empty() {
                            return;
                        }
                        section(ui, "On this PC");
                    }
                } else if page == Queue && self.remote.is_some() {
                    if !self.yt.queue.is_empty() {
                        let ytq = self
                            .yt
                            .queue
                            .iter()
                            .skip(self.yt.cursor)
                            .cloned()
                            .collect::<Vec<_>>();
                        section(ui, "Now playing & next");
                        glass_card(ui, |ui| {
                            self.yt_track_rows(ui, &ytq, None, "Queue is empty.");
                        });
                    }
                    if !self.yt.up_next.is_empty() {
                        let upn = self.yt.up_next.clone();
                        section(ui, "Up Next Radio");
                        glass_card(ui, |ui| {
                            self.yt_track_rows(ui, &upn, None, "No radio suggestions.");
                        });
                    }
                    return;
                } else if let List(n) = &page {
                    let yt_list: Vec<innertube::YtTrack> = self
                        .db
                        .yt_playlists
                        .get(n)
                        .map(|v| v.iter().map(Into::into).collect())
                        .unwrap_or_default();
                    if yt_list.is_empty() && self.db.lists.get(n).is_none_or(|v|v.is_empty()) {
                        ui.label("This playlist is empty. Choose Add songs to get started.");
                        ui.add_space(12.);
                        if ui.button("Delete playlist.").clicked(){self.delete_list=Some(n.clone());}
                        return;
                    }
                    if !yt_list.is_empty() {
                            ui.horizontal_wrapped(|ui| {
                                if pill(ui, "Play Playlist") {
                                    self.yt_play(yt_list.clone(), 0, false);
                                }
                                if yt_list.len() > 1 && ui.button("Shuffle Playlist").clicked() {
                                    use rand::seq::SliceRandom;
                                    let mut s = yt_list.clone();
                                    s.shuffle(&mut rand::thread_rng());
                                    self.yt_play(s, 0, false);
                                }
                            });
                            ui.add_space(6.);
                        section(ui, "YouTube Music");
                        self.online_tiles(ui, &yt_list, Some(n));
                        if self.db.lists.get(n).is_none_or(|v| v.is_empty()) {
                            ui.add_space(14.);
                            if ui.button("Delete playlist…").clicked() {
                                self.delete_list = Some(n.clone());
                            }
                            return;
                        }
                    }
                }
                let mut ids = match &page {
                    Search => self.db.search(&self.query),
                    New => self.db.all().into_iter().rev().collect(),
                    Queue => self.db.queue.clone(),
                    Downloads => self
                        .db
                        .all()
                        .into_iter()
                        .filter(|&i| self.db.tracks[i].download)
                        .collect(),
                    Mix => (*self.picks()).clone(),
                    Favorites => self
                        .db
                        .all()
                        .into_iter()
                        .filter(|&i| self.db.tracks[i].favorite)
                        .collect(),
                    History => self.db.history.clone(),
                    List(s) => self.db.lists.get(s).cloned().unwrap_or_default(),
                    Group(s, album) => self
                        .db
                        .all()
                        .into_iter()
                        .filter(|&i| {
                            let t = &self.db.tracks[i];
                            (if *album { &t.album } else { &t.artist }) == s
                        })
                        .collect(),
                    _ => self.db.all(),
                };
                if page == New {
                    ui.horizontal_wrapped(|ui| {
                        ui.label(RichText::new("Recently added to your library").color(muted(ui)));
                        if pill(ui, "Explore New Releases on YouTube Music →") {
                            self.go(YtMusic);
                            self.yt_browse("FEmusic_new_releases".into(), None, false);
                        }
                        if ui.button("Full Explore Feed").clicked() {
                            self.go(YtMusic);
                            self.yt_browse("FEmusic_explore".into(), None, false);
                        }
                    });
                    ui.add_space(6.);
                }
                if page == Mix {
                    ui.label("Ranked by your plays, favorite artists and genres.");
                }
                if let Group(group_name, is_album) = &page
                    && !ids.is_empty()
                {
                    let total_secs: f32 = ids.iter().map(|&i| self.db.tracks[i].seconds).sum();
                    let rep_id = ids
                        .iter()
                        .copied()
                        .find(|&i| self.db.tracks[i].cover.is_some())
                        .unwrap_or(ids[0]);
                    let rep = self.db.tracks[rep_id].clone();
                    let hero_color = rep
                        .cover
                        .as_ref()
                        .and_then(|k| self.art.get(k).map(|(_, p)| p[0]));
                    let mut artist_names: Vec<String> = ids
                        .iter()
                        .filter_map(|&i| {
                            let a = self.db.tracks[i].artist.trim();
                            (!a.is_empty()).then(|| a.to_string())
                        })
                        .collect();
                    artist_names.sort();
                    artist_names.dedup();
                    let subtitle_artist = artist_names.first().cloned().unwrap_or_default();
                    let quality = if rep.rate > 0 && rep.bits > 0 {
                        format!(
                            "{} · {}-bit · {:.1} kHz",
                            rep.format,
                            rep.bits,
                            rep.rate as f32 / 1000.0
                        )
                    } else {
                        rep.format.clone()
                    };
                    glass_card_tinted(ui, hero_color, 16., 16, |ui| {
                        ui.horizontal(|ui| {
                            let (r, art_res) =
                                ui.allocate_exact_size(Vec2::splat(136.), Sense::hover());
                            let art_h = ui.ctx().animate_bool(art_res.id, art_res.hovered());
                            let ar = zoom_rect(r, art_h, 0.);
                            let radius = if *is_album { 12 } else { 68 };
                            self.art(ui, ar, &rep, radius);
                            paint_gloss_overlay(ui, ar, radius as f32, art_h > 0.25);
                            ui.painter().rect_stroke(
                                ar,
                                radius,
                                Stroke::new(
                                    1.0_f32,
                                    C::from_white_alpha((32. + 48. * art_h) as u8),
                                ),
                                StrokeKind::Inside,
                            );
                            ui.add_space(14.);
                            ui.vertical(|ui| {
                                ui.label(
                                    RichText::new(if *is_album {
                                        "LOCAL ALBUM"
                                    } else {
                                        "LOCAL ARTIST"
                                    })
                                    .size(11.5)
                                    .color(accent(ui))
                                    .strong(),
                                );
                                ui.label(title(group_name, 24.));
                                if *is_album && !subtitle_artist.is_empty() {
                                    if ui
                                        .add(
                                            Button::new(
                                                RichText::new(&subtitle_artist)
                                                    .color(accent(ui))
                                                    .font(bold(14.5)),
                                            )
                                            .frame(false),
                                        )
                                        .on_hover_cursor(CursorIcon::PointingHand)
                                        .clicked()
                                    {
                                        self.go(Group(subtitle_artist.clone(), false));
                                    }
                                }
                                ui.label(
                                    RichText::new(format!(
                                        "{} {}  •  {}  •  {}",
                                        ids.len(),
                                        if ids.len() == 1 { "track" } else { "tracks" },
                                        clock(total_secs),
                                        quality
                                    ))
                                    .color(muted(ui))
                                    .size(13.),
                                );
                                ui.add_space(8.);
                                ui.horizontal_wrapped(|ui| {
                                    if pill(ui, "Play") {
                                        self.play(ids.clone(), 0);
                                    }
                                    if ids.len() > 1 && ui.button("Shuffle").clicked() {
                                        use rand::seq::SliceRandom;
                                        let mut shuffled = ids.clone();
                                        shuffled.shuffle(&mut rand::thread_rng());
                                        self.play(shuffled, 0);
                                    }
                                    if ui.button("Search online →").clicked() {
                                        let filter = if *is_album {
                                            innertube::SearchFilter::Albums
                                        } else {
                                            innertube::SearchFilter::Artists
                                        };
                                        let q = if *is_album && !subtitle_artist.is_empty() {
                                            format!("{group_name} {subtitle_artist}")
                                        } else {
                                            group_name.clone()
                                        };
                                        self.go(Search);
                                        self.search_scope = SearchScope::YouTubeMusic;
                                        self.unified_yt_search(q, filter);
                                    }
                                });
                            });
                        });
                    });
                    ui.add_space(10.);
                }
                if !ids.is_empty() {
                    ui.horizontal_wrapped(|ui| {
                        if matches!(page, Songs | Search | Favorites | Downloads | Group(_, _)) {
                            ui.add_space((ui.available_width() * 0.5 - 148.).max(0.));
                        }
                        if page != Queue && pill(ui, "Play all") {
                            self.play(ids.clone(), 0)
                        }
                        ui.label(
                            RichText::new(if ids.len() == 1 {
                                "1 track".to_owned()
                            } else {
                                format!("{} tracks", ids.len())
                            })
                            .color(muted(ui)),
                        );
                        if matches!(page, Songs | Search | Favorites | Downloads | Group(_, _)) {
                            ComboBox::from_id_salt("sort")
                                .selected_text(
                                    ["Added", "Title", "Artist", "Duration"][self.sort as usize],
                                )
                                .show_ui(ui, |ui| {
                                    for (k, s) in
                                        ["Added", "Title", "Artist", "Duration"].iter().enumerate()
                                    {
                                        ui.selectable_value(&mut self.sort, k as u8, *s);
                                    }
                                });
                            if self.sort != self.db.sort {
                                self.db.sort = self.sort;
                                self.dirty();
                            }
                            match self.sort {
                                1 => ids.sort_by_cached_key(|i| {
                                    self.db.tracks[*i].title.to_lowercase()
                                }),
                                2 => ids.sort_by_cached_key(|i| {
                                    self.db.tracks[*i].artist.to_lowercase()
                                }),
                                3 => ids.sort_by(|a, b| {
                                    self.db.tracks[*a]
                                        .seconds
                                        .total_cmp(&self.db.tracks[*b].seconds)
                                }),
                                _ => {}
                            }
                        }
                        if page == Queue && ui.button("Save as playlist").clicked() {
                            self.save_queue = true;
                            self.new_list = Some(Default::default());
                        }
                        if page == Queue && ui.button("Clear upcoming").clicked() {
                            self.db.queue.truncate(self.db.cursor + 1);
                            self.db.original.clear();
                            ids = self.db.queue.clone();
                            self.dirty();
                        }
                    });
                    ui.add_space(10.);
                }
                if ordered_page(&page) && !ids.is_empty() {
                    self.multi(ui, &mut ids);
                }
                if page == Queue || matches!(page, List(_)) && self.selection.is_some() {
                    self.rows(ui, &ids);
                } else {
                    self.local_tiles(ui, &ids);
                }
                if page == Queue && self.remote.is_none() {
                    let suggested = self.local_suggestions();
                    if !suggested.is_empty() {
                        section(ui, "Suggested next");
                        self.local_tiles(ui, &suggested)
                    }
                }
                if let Group(group_name, is_album) = &page
                    && !ids.is_empty()
                {
                    if *is_album {
                        let artist = self.db.tracks[ids[0]].artist.clone();
                        if !artist.trim().is_empty() {
                            let more_albums = self.db.albums_by(&artist, group_name);
                            if !more_albums.is_empty() {
                                ui.add_space(14.);
                                section(ui, &format!("More by {artist}"));
                                self.group_cards(ui, more_albums, true);
                            }
                        }
                    } else {
                        let artist_albums = self.db.albums_by(group_name, "");
                        if !artist_albums.is_empty() {
                            ui.add_space(14.);
                            section(ui, "Albums");
                            self.group_cards(ui, artist_albums, true);
                        }
                    }
                }
                if let List(n) = page {
                    ui.add_space(20.);
                    if ui.button("Delete playlist…").clicked() {
                        self.delete_list = Some(n)
                    }
                }
            }
        }
    }
}
impl App {
    fn dialogs(&mut self, ctx: &Context) {
        self.data_dialog(ctx);
        if let Some((mut s, id)) = self.new_list.take() {
            let mut done = false;
            let modal = Modal::new("new-list".into()).show(ctx, |ui| {
                ui.set_width(330.);
                ui.label(title(
                    if self.renaming.is_some() {
                        "Rename playlist"
                    } else if self.save_queue {
                        "Save queue"
                    } else {
                        "New playlist"
                    },
                    22.,
                ));
                let f = ui.add(
                    TextEdit::singleline(&mut s)
                        .hint_text("Playlist name")
                        .char_limit(80),
                );
                f.request_focus();
                let name = s.trim().to_owned();
                let ok = !name.is_empty() && !self.db.lists.contains_key(&name);
                if !ok && !name.is_empty() {
                    ui.label("That name is already in use.");
                }
                ui.horizontal(|ui| {
                    if ui
                        .add_enabled(
                            ok,
                            Button::new(if self.renaming.is_some() {
                                "Rename"
                            } else {
                                "Create"
                            }),
                        )
                        .clicked()
                        || ok && ui.input(|i| i.key_pressed(Key::Enter))
                    {
                        if let Some(old) = self.renaming.take() {
                            if self.db.rename_list(&old, &name) {
                                for p in &mut self.back {
                                    if *p == List(old.clone()) {
                                        *p = List(name.clone())
                                    }
                                }
                                self.page = List(name);
                            }
                        } else {
                            let tracks = if self.save_queue {
                                self.db.queue.clone()
                            } else {
                                id.into_iter().collect()
                            };
                            self.db.lists.insert(name.clone(), tracks);
                            self.go(List(name));
                        }
                        self.dirty();
                        done = true
                    }
                    if ui.button("Cancel").clicked() {
                        done = true
                    }
                });
            });
            if !done && !modal.should_close() {
                self.new_list = Some((s, id))
            } else {
                self.renaming = None;
                self.save_queue = false;
            }
        }
        if let Some(s) = self.delete_list.clone() {
            let m = Modal::new("delete-list".into()).show(ctx, |ui| {
                ui.set_width(315.);
                ui.label(title(format!("Delete {s}?"), 18.));
                ui.label("Your audio files will stay on disk.");
                ui.horizontal(|ui| {
                    if ui.button("Delete").clicked() {
                        self.db.lists.remove(&s);
                        self.db.yt_playlists.remove(&s);
                        self.db.pins.retain(|p| p != &s);
                        self.dirty();
                        self.delete_list = None;
                        self.back.retain(|p| *p != List(s.clone()));
                        self.prev_page();
                    }
                    if ui.button("Cancel").clicked() {
                        self.delete_list = None
                    }
                });
            });
            if m.should_close() {
                self.delete_list = None
            }
        }
        if self.pipeline_open {
            let snap = self.engine.pipeline_snapshot(&self.db);
            let mut open = true;
            Window::new("Audio Pipeline")
                .open(&mut open)
                .anchor(Align2::CENTER_CENTER, vec2(0., 0.))
                .collapsible(false)
                .resizable(false)
                .default_width(540.)
                .max_width(560.)
                .show(ctx, |ui| {
                    ui.label(
                        RichText::new("SIGNAL CHAIN")
                            .font(bold(11.))
                            .color(accent(ui)),
                    );
                    ui.label(title("Playback Audio Pipeline", 20.));
                    ui.label(RichText::new(&snap.subtitle).color(muted(ui)).size(12.5));
                    ui.add_space(10.);

                    let src_rate = if snap.source_rate_hz > 0 {
                        format!("{:.1} kHz", snap.source_rate_hz as f32 / 1000.0)
                    } else {
                        "—".into()
                    };
                    let src_bits = if snap.source_bits > 0 {
                        format!("{}-bit", snap.source_bits)
                    } else {
                        "Float / Lossy".into()
                    };
                    let bitrate = if snap.source_kbps > 0 {
                        format!("{} kbps", snap.source_kbps)
                    } else {
                        "—".into()
                    };

                    let stage_card =
                        |ui: &mut Ui, badge: &str, name: &str, rows: &[(&str, String)]| {
                            glass_card_tinted(ui, None, 12., 10, |ui| {
                                ui.horizontal(|ui| {
                                    ui.label(
                                        RichText::new(badge).font(bold(11.)).color(accent(ui)),
                                    );
                                    ui.label(title(name, 14.));
                                });
                                ui.add_space(4.);
                                for (k, v) in rows {
                                    ui.horizontal(|ui| {
                                        ui.add_sized(
                                            [130., 18.],
                                            Label::new(
                                                RichText::new(*k).size(12.).color(muted(ui)),
                                            ),
                                        );
                                        ui.add(
                                            Label::new(RichText::new(v).font(bold(12.))).truncate(),
                                        );
                                    });
                                }
                            });
                        };

                    stage_card(
                        ui,
                        "01",
                        "Source Track",
                        &[
                            ("Codec", snap.source_codec.clone()),
                            ("Sample rate", src_rate),
                            ("Resolution", src_bits),
                            ("Bitrate", bitrate),
                        ],
                    );
                    ui.add_space(6.);
                    stage_card(
                        ui,
                        "02",
                        "Decoder & Resampler",
                        &[
                            ("Decoder output", snap.decoder_output.clone()),
                            ("Resampler", snap.resampler_status.clone()),
                        ],
                    );
                    ui.add_space(6.);
                    stage_card(
                        ui,
                        "03",
                        "DSP Processing",
                        &[
                            ("Equalizer", snap.dsp_eq.clone()),
                            ("Normalization", snap.dsp_loudness.clone()),
                            ("AutoMix / Fade", snap.dsp_automix.clone()),
                            ("Volume", snap.dsp_volume.clone()),
                        ],
                    );
                    ui.add_space(6.);
                    stage_card(
                        ui,
                        "04",
                        "Output Device",
                        &[
                            ("Route", snap.output_backend.clone()),
                            ("Device", snap.output_device.clone()),
                            ("Wire format", snap.output_format.clone()),
                        ],
                    );
                    if let Some(note) = &snap.fallback_note {
                        ui.add_space(4.);
                        ui.label(RichText::new(note).color(accent(ui)).size(12.5));
                    }
                    ui.add_space(8.);
                    glass_card(ui, |ui| {
                        let exact = snap.bit_exact_verdict.starts_with("Yes");
                        ui.horizontal(|ui| {
                            ui.label(RichText::new("Bit-exact").font(bold(13.)));
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                ui.label(
                                    RichText::new(&snap.bit_exact_verdict)
                                        .font(bold(12.5))
                                        .color(if exact { accent(ui) } else { fg(ui) }),
                                );
                            });
                        });
                        ui.add_space(6.);
                        ui.horizontal_wrapped(|ui| {
                            let mut changed = false;
                            if gloss_chip(ui, self.db.equalizer_enabled, "Equalizer") {
                                self.db.equalizer_enabled = !self.db.equalizer_enabled;
                                changed = true;
                            }
                            if gloss_chip(ui, self.db.loudness_normalization, "Normalization") {
                                self.db.loudness_normalization = !self.db.loudness_normalization;
                                changed = true;
                            }
                            let prev_bp = self.db.bit_perfect_mode;
                            if gloss_chip(ui, self.db.bit_perfect_mode, "Bit-Perfect") {
                                self.db.bit_perfect_mode = !self.db.bit_perfect_mode;
                                changed = true;
                            }
                            if changed {
                                self.dirty();
                                self.engine.apply(&self.db);
                                if prev_bp != self.db.bit_perfect_mode
                                    && self.engine.sink.is_some()
                                    && self.remote.is_none()
                                    && self.engine.playing()
                                {
                                    let t = self.engine.time();
                                    self.request(self.db.cursor, 0.);
                                    self.resume_pending = Some(t);
                                }
                            }
                            if pill(ui, "Open Equalizer") {
                                self.pipeline_open = false;
                                self.go(Settings);
                            }
                        });
                    });
                });
            if !open {
                self.pipeline_open = false;
            }
        }
        if let Some(i) = self.info {
            let t = &self.db.tracks[i];
            let mut open = true;
            Window::new("Song info")
                .open(&mut open)
                .default_width(380.)
                .show(ctx, |ui| {
                    ui.label(title(&t.title, 21.));
                    ui.label(format!("{}    {}", t.artist, t.album));
                    ui.separator();
                    ui.label(format!(
                        "{}   •   {}   •   {} plays",
                        t.format,
                        clock(t.seconds),
                        t.plays
                    ));
                    if t.rate > 0 {
                        ui.label(format!("Sample rate   {} Hz", t.rate));
                    }
                    if t.bits > 0 {
                        ui.label(format!("Bit depth   {} bit", t.bits));
                    }
                    if t.kbps > 0 {
                        ui.label(format!("Bitrate   {} kbps", t.kbps));
                    }
                    ui.label(t.path.display().to_string());
                });
            if !open {
                self.info = None
            }
        }
        if self
            .toast
            .as_ref()
            .is_some_and(|(_, t)| t.elapsed().as_secs() >= 5)
        {
            self.toast = None
        }
        if self.scans > 0 || self.toast.is_some() {
            let msg = if self.scans > 0 {
                "Adding music…"
            } else {
                &self.toast.as_ref().unwrap().0
            };
            Area::new("toast".into())
                .anchor(Align2::CENTER_BOTTOM, [0., -100.])
                .order(Order::Foreground)
                .show(ctx, |ui| {
                    Pad::popup(ui.style())
                        .inner_margin(13)
                        .corner_radius(15)
                        .show(ui, |ui| {
                            ui.set_max_width(480.);
                            ui.label(msg);
                        });
                });
            ctx.request_repaint_after(Duration::from_secs(1));
        }
    }
    pub fn render(&mut self, ctx: &Context) {
        if ctx.style().visuals.dark_mode == self.db.light || (!self.db.gray && ctx.style().visuals.panel_fill==GRAPHITE) {
            theme(ctx, self.db.light);
        }
        ctx.style_mut(|s| {
            if self.db.gray {
                s.visuals.panel_fill=GRAPHITE;
                s.visuals.window_fill=C::from_gray(55);
                s.visuals.extreme_bg_color=C::from_gray(32);
                s.visuals.widgets.inactive.bg_fill=C::from_gray(72);
                s.visuals.widgets.hovered.bg_fill=C::from_gray(87);
            }
            s.animation_time = if self.db.reduce { 0. } else { 0.21 };
            s.scroll_animation = egui::style::ScrollAnimation::new(
                1250.,
                if self.db.reduce {
                    egui::Rangef::new(0., 0.)
                } else {
                    egui::Rangef::new(0.18, 0.36)
                },
            );
        });
        self.smooth_wheel(ctx);
        if self
            .ui_state
            .closing
            .is_some_and(|t| self.db.reduce || t.elapsed().as_millis() >= 260)
        {
            self.finish_back();
        }
        self.backdrop(ctx);
        self.dock(ctx);
        if self.page != Player {
            self.ui_state.in_sidebar=true;self.sidebar(ctx);self.ui_state.in_sidebar=false;
        }
        let gap = if ctx.content_rect().width() < 1000. {
            20
        } else {
            32
        };
        let background = if self.db.glass {
            C::TRANSPARENT
        } else {
            ctx.style().visuals.panel_fill
        };
        CentralPanel::default()
            .frame(Pad::new().fill(background).inner_margin(Margin {
                left: gap,
                right: gap,
                top: 26,
                bottom: 0,
            }))
            .show(ctx, |ui| {
                let close = self.ui_state.closing;
                let phase=motion::phase(self.since,close,self.db.reduce);
                self.slide=motion::ease(phase);
                let anchor=self.ui_state.origins.last().map(|o|o.position(ctx)).unwrap_or(ui.max_rect().center());
                let area = ui.max_rect();
                // Only move the painted layer while animating. A detached layer has no area for wheel hit testing.
                let layer = if self.slide < 1. {
                    LayerId::new(Order::Middle, Id::new("page-motion"))
                } else {
                    ui.layer_id()
                };
                ui.scope_builder(UiBuilder::new().layer_id(layer).max_rect(area), |ui| {
                    ui.set_clip_rect(area.expand2(vec2(gap as f32, 16.)));
                    if self.slide < 1. {
                        
                        ctx.request_repaint();
                        ui.disable();
                        ui.set_opacity((self.slide*8.).min(1.));
                    }
                    if self.page == Player {
                        self.player(ui);
                        return;
                    }
                    let max_width = match self.page {
                        Settings => 890.,
                        Search => 970.,
                        _ => 1270.,
                    };
                    let w = (ui.available_width() - 6.).min(max_width);
                    let content = Rect::from_center_size(area.center(), vec2(w, area.height()));
                    ui.scope_builder(
                        UiBuilder::new()
                            .max_rect(content)
                            .layout(Layout::top_down(Align::Min)),
                        |ui| {
                            ui.set_width(w);
                            self.page_header(ui);
                            let key = (
                                self.page.clone(),
                                self.page == Settings && self.settings_query.is_empty(),
                                if self.page == Settings {
                                    self.settings_tab
                                } else {
                                    0
                                },
                            );
                            if self.page == Queue {
                                self.autoplay_row(ui);
                            }
                            let _content_out = ScrollArea::vertical()
                                .id_salt(key)
                                .auto_shrink([false, false])
                                .show(ui, |ui| {
                                    ui.set_width(ui.available_width());
                                    self.content(ui);
                                    ui.add_space(20.);
                                });
                            #[cfg(feature = "qa")]
                            if self.qa_active {
                                ui.ctx().data_mut(|d| {
                                    d.insert_temp(
                                        Id::new(("offset", "content")),
                                        _content_out.state.offset.y,
                                    )
                                });
                            }
                        },
                    );
                });
                if self.slide < 1. {
                    let transform=motion::map(area,anchor,self.slide);
                    ctx.transform_layer_shapes(layer,transform);
                }
            });
#[cfg(windows)]
        self.window_chrome(ctx);
        self.dialogs(ctx);
        self.blocked_dialog(ctx);
    }
    fn window_chrome(&mut self, ctx: &Context) {
        let win = ctx.content_rect();
        let is_max = ctx.input(|i| i.viewport().maximized.unwrap_or(false));
        if !is_max && let Some(pos) = ctx.input(|i| i.pointer.hover_pos()) {
            let m = 6.;
            let l = pos.x <= win.left() + m;
            let r = pos.x >= win.right() - m;
            let t = pos.y <= win.top() + m;
            let b = pos.y >= win.bottom() - m;
            let dir = match (l, r, t, b) {
                (true, _, true, _) => Some(egui::ResizeDirection::NorthWest),
                (_, true, true, _) => Some(egui::ResizeDirection::NorthEast),
                (true, _, _, true) => Some(egui::ResizeDirection::SouthWest),
                (_, true, _, true) => Some(egui::ResizeDirection::SouthEast),
                (true, _, _, _) => Some(egui::ResizeDirection::West),
                (_, true, _, _) => Some(egui::ResizeDirection::East),
                (_, _, true, _) => Some(egui::ResizeDirection::North),
                (_, _, _, true) => Some(egui::ResizeDirection::South),
                _ => None,
            };
            if let Some(d) = dir {
                let icon = match d {
                    egui::ResizeDirection::North | egui::ResizeDirection::South => {
                        CursorIcon::ResizeVertical
                    }
                    egui::ResizeDirection::East | egui::ResizeDirection::West => {
                        CursorIcon::ResizeHorizontal
                    }
                    egui::ResizeDirection::NorthWest | egui::ResizeDirection::SouthEast => {
                        CursorIcon::ResizeNwSe
                    }
                    egui::ResizeDirection::NorthEast | egui::ResizeDirection::SouthWest => {
                        CursorIcon::ResizeNeSw
                    }
                };
                ctx.set_cursor_icon(icon);
                if ctx.input(|i| i.pointer.primary_pressed()) {
                    ctx.send_viewport_cmd(Cmd::BeginResize(d));
                    return;
                }
            }
        }
        let drag_w = (win.width() - 128.).max(120.);
        Area::new(Id::new("window-drag-strip"))
            .fixed_pos(pos2(win.left() + 8., win.top()))
            .order(Order::Middle)
            .show(ctx, |ui| {
                let (_, res) = ui.allocate_exact_size(vec2(drag_w, 22.), Sense::click_and_drag());
                if res.double_clicked() {
                    ctx.send_viewport_cmd(Cmd::Maximized(!is_max));
                } else if res.drag_started() {
                    ctx.send_viewport_cmd(Cmd::StartDrag);
                }
            });
        Area::new(Id::new("window-controls"))
            .anchor(Align2::RIGHT_TOP, [-12., 7.])
            .order(Order::Foreground)
            .show(ctx, |ui| {
                let dark = ui.visuals().dark_mode;
                Pad::new()
                    .fill(if dark {
                        C::from_rgba_unmultiplied(14, 14, 18, 128)
                    } else {
                        C::from_rgba_unmultiplied(248, 248, 250, 165)
                    })
                    .stroke(Stroke::new(
                        0.9_f32,
                        if dark {
                            C::from_white_alpha(44)
                        } else {
                            C::from_black_alpha(30)
                        },
                    ))
                    .corner_radius(14)
                    .inner_margin(Margin::symmetric(5, 3))
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 4.;
                            for (idx, (sym, tip)) in [
                                ("\u{e921}", "Minimize"),
                                (
                                    if is_max { "\u{e923}" } else { "\u{e922}" },
                                    if is_max { "Restore" } else { "Maximize" },
                                ),
                                ("\u{e8bb}", "Close"),
                            ]
                            .into_iter()
                            .enumerate()
                            {
                                let (r, res) =
                                    ui.allocate_exact_size(vec2(28., 22.), Sense::click());
                                let h = ui.ctx().animate_bool_with_time(
                                    res.id,
                                    res.hovered(),
                                    ui.style().animation_time,
                                );
                                if h > 0.02 {
                                    paint_liquid_drop(ui, r, 11., h, idx == 2);
                                }
                                let col = if idx == 2 && res.hovered() {
                                    C::WHITE
                                } else if res.hovered() {
                                    fg(ui)
                                } else if dark {
                                    C::from_white_alpha(212)
                                } else {
                                    C::from_black_alpha(185)
                                };
                                ui.painter().text(
                                    r.center(),
                                    Align2::CENTER_CENTER,
                                    sym,
                                    ico(10.5),
                                    col,
                                );
                                if res
                                    .on_hover_cursor(CursorIcon::PointingHand)
                                    .on_hover_text(tip)
                                    .clicked()
                                {
                                    match idx {
                                        0 => ctx.send_viewport_cmd(Cmd::Minimized(true)),
                                        1 => ctx.send_viewport_cmd(Cmd::Maximized(!is_max)),
                                        _ => ctx.send_viewport_cmd(Cmd::Close),
                                    }
                                }
                            }
                        });
                    });
            });
    }
}
fn ordered_page(page: &Page) -> bool {
    matches!(page, Queue | List(_))
}
impl App {
    fn multi(&mut self, ui: &mut Ui, ids: &mut Vec<usize>) {
        let Some(set) = self.selection.as_mut() else {
            if ui.button("Select tracks").clicked() {
                self.selection = Some(Default::default());
            }
            return;
        };
        set.retain(|i| *i < ids.len());
        let mut done = false;
        let mut remove = false;
        let mut chosen = None;
        ui.horizontal_wrapped(|ui| {
            ui.label(format!("{} selected", set.len()));
            if ui.button("Select all").clicked() {
                set.extend(0..ids.len())
            }
            if !set.is_empty() {
                if ui.button("Remove selected").clicked() {
                    remove = true
                }
                if !self.db.lists.is_empty() {
                    ui.menu_button("Copy to playlist", |ui| {
                        for name in self.db.playlist_names() {
                            if ui.button(&name).clicked() {
                                chosen = Some(name);
                                ui.close();
                            }
                        }
                    });
                }
            }
            if ui.button("Done").clicked() {
                done = true
            }
        });
        if let Some(name) = chosen {
            let tracks = set.iter().map(|&j| ids[j]).collect::<Vec<_>>();
            if let Some(dest) = self.db.lists.get_mut(&name) {
                dest.extend(tracks);
            }
            if self.page == List(name.clone()) {
                *ids = self.db.lists[&name].clone()
            }
            self.selection = None;
            self.dirty();
            self.notify("Selection copied");
            return;
        }
        if remove {
            let removed = set.clone();
            let old_len = ids.len();
            *ids = ids
                .iter()
                .enumerate()
                .filter_map(|(j, id)| (!removed.contains(&j)).then_some(*id))
                .collect();
            if let List(name) = &self.page {
                self.db.lists.insert(name.clone(), ids.clone());
            } else {
                let cursor = self.db.cursor;
                let position = cursor - removed.range(..cursor).count();
                if removed.contains(&cursor) && self.remote.is_none() {
                    self.action(Action::Stop)
                }
                self.db.cursor = position.min(ids.len().saturating_sub(1));
                self.db.queue = ids.clone();
                self.db.original.clear();
            }
            self.notify(format!("Removed {} from the list", old_len - ids.len()));
            self.dirty();
            done = true
        }
        if done {
            self.selection = None
        }
    }
}

fn crop_square_cover(img: image::DynamicImage) -> image::DynamicImage {
    use image::GenericImageView;
    let (w, h) = img.dimensions();
    if w < 16 || h < 16 {
        return img;
    }
    let is_bar_pixel = |x: u32, y: u32| -> bool {
        let p = img.get_pixel(x, y).0;
        p[0] <= 18 && p[1] <= 18 && p[2] <= 18
    };
    let row_is_bar = |y: u32| -> bool {
        (0..7).all(|k| {
            let x = (w / 8) + k * (w * 3 / 4) / 6;
            is_bar_pixel(x.min(w - 1), y)
        })
    };
    let col_is_bar = |x: u32| -> bool {
        (0..7).all(|k| {
            let y = (h / 8) + k * (h * 3 / 4) / 6;
            is_bar_pixel(x, y.min(h - 1))
        })
    };

    let mut top = 0u32;
    let max_trim_y = h / 4;
    while top < max_trim_y && row_is_bar(top) {
        top += 1;
    }
    let mut bot = h;
    while bot > h - max_trim_y && row_is_bar(bot - 1) {
        bot -= 1;
    }
    let mut left = 0u32;
    let max_trim_x = w / 4;
    while left < max_trim_x && col_is_bar(left) {
        left += 1;
    }
    let mut right = w;
    while right > w - max_trim_x && col_is_bar(right - 1) {
        right -= 1;
    }

    let cw = right.saturating_sub(left).max(1);
    let ch = bot.saturating_sub(top).max(1);
    let side = cw.min(ch);
    let cx = left + (cw - side) / 2;
    let cy = top + (ch - side) / 2;
    if w==side&&h==side{img}else{img.crop_imm(cx, cy, side, side)}
}

#[cfg(test)]
mod cover_crop_tests {
    use super::crop_square_cover;
    #[test]
    fn graphite_round_trip(){
        let db=super::Library{gray:true,glass:false,..Default::default()};
        let copy:super::Library=serde_json::from_slice(&serde_json::to_vec(&db).unwrap()).unwrap();
        assert!(copy.gray&&!copy.light&&!copy.glass);
    }
    #[test]
    fn fonts_follow_visible_scripts(){
        assert_eq!(super::scripts("Sonus - Album 1"),0);
        assert_eq!(super::scripts("\u{915}\u{ac00}\u{3042}\u{540d}"),15);
    }
    #[test]
    fn strips_letterbox_bars_and_squares_cover() {
        let img = image::DynamicImage::ImageRgba8(image::RgbaImage::from_fn(160, 120, |_, y| {
            if !(20..100).contains(&y) {
                image::Rgba([0, 0, 0, 255])
            } else {
                image::Rgba([220, 40, 60, 255])
            }
        }));
        let out = crop_square_cover(img);
        assert_eq!(out.width(), out.height());
        assert_eq!(out.width(), 80);
        assert_eq!(out.to_rgba8().get_pixel(40, 0).0[0], 220);
    }
}
