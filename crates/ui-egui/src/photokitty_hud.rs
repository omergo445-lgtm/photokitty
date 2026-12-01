//! PhotoKitty Photographer Canvas Overlays, Floating Quick-Retouch Pill Bar,
//! Before/After Split-Screen Wipe, Focus Peaking, Clipping Warning, Composition Guides,
//! 200% Magnifier Loupe HUD, Gallery Passepartout Matte Frame, and Status-Bar Badges.

use egui::{Align2, Color32, CornerRadius, FontId, Id, Mesh, Order, Pos2, Rect, Sense, Stroke, StrokeKind, TextureOptions, pos2, vec2};
use photocraft_doc::{DocId, Document, LayerContent};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::PhotocraftApp;
use crate::canvas::ViewXform;

/// Signature PhotoKitty electric blue (`#31a1f3`).
pub const ACCENT_BLUE: Color32 = Color32::from_rgb(0x31, 0xA1, 0xF3);

/// Composition guide modes cycled by `view.photokitty.compositionGuide`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum CompositionGuide {
    #[default]
    Off,
    RuleOfThirds,
    GoldenRatio,
    GoldenSpiral,
    DiagonalTriangles,
}

impl CompositionGuide {
    pub fn cycle(self) -> Self {
        match self {
            Self::Off => Self::RuleOfThirds,
            Self::RuleOfThirds => Self::GoldenRatio,
            Self::GoldenRatio => Self::GoldenSpiral,
            Self::GoldenSpiral => Self::DiagonalTriangles,
            Self::DiagonalTriangles => Self::Off,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Off => "Off",
            Self::RuleOfThirds => "Thirds",
            Self::GoldenRatio => "Phi Grid",
            Self::GoldenSpiral => "Spiral",
            Self::DiagonalTriangles => "Triangles",
        }
    }

    pub fn from_name(name: &str) -> Option<Self> {
        match name {
            "off" => Some(Self::Off),
            "thirds" | "ruleOfThirds" => Some(Self::RuleOfThirds),
            "phi" | "goldenRatio" => Some(Self::GoldenRatio),
            "spiral" | "goldenSpiral" => Some(Self::GoldenSpiral),
            "triangles" | "diagonalTriangles" => Some(Self::DiagonalTriangles),
            _ => None,
        }
    }
}

/// Passepartout gallery matte frame modes cycled by `view.photokitty.galleryMatte`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum GalleryMatte {
    #[default]
    Off,
    MuseumWhite,
    WarmCream,
    DarkCharcoal,
}

impl GalleryMatte {
    pub fn cycle(self) -> Self {
        match self {
            Self::Off => Self::MuseumWhite,
            Self::MuseumWhite => Self::WarmCream,
            Self::WarmCream => Self::DarkCharcoal,
            Self::DarkCharcoal => Self::Off,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Off => "Off",
            Self::MuseumWhite => "Museum White",
            Self::WarmCream => "Warm Cream",
            Self::DarkCharcoal => "Dark Charcoal",
        }
    }

    pub fn color(self) -> Option<Color32> {
        match self {
            Self::Off => None,
            Self::MuseumWhite => Some(Color32::from_rgb(0xF5, 0xF4, 0xEF)),
            Self::WarmCream => Some(Color32::from_rgb(0xEA, 0xE3, 0xD2)),
            Self::DarkCharcoal => Some(Color32::from_rgb(0x12, 0x14, 0x17)),
        }
    }

    pub fn from_name(name: &str) -> Option<Self> {
        match name {
            "off" => Some(Self::Off),
            "museumWhite" | "white" => Some(Self::MuseumWhite),
            "warmCream" | "cream" => Some(Self::WarmCream),
            "darkCharcoal" | "charcoal" => Some(Self::DarkCharcoal),
            _ => None,
        }
    }
}

fn default_true() -> bool {
    true
}

fn default_split_pos() -> f32 {
    0.5
}

/// Serializable state for PhotoKitty's photographer canvas HUDs and overlays.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct PhotoKittyHudState {
    #[serde(default = "default_true")]
    pub quick_retouch_bar: bool,
    pub before_after_split: bool,
    #[serde(default = "default_split_pos")]
    pub split_pos: f32,
    pub focus_peaking: bool,
    pub clipping_warning: bool,
    pub composition_guide: CompositionGuide,
    pub magnifier_loupe: bool,
    pub gallery_matte: GalleryMatte,
}

impl Default for PhotoKittyHudState {
    fn default() -> Self {
        Self {
            quick_retouch_bar: true,
            before_after_split: false,
            split_pos: 0.5,
            focus_peaking: false,
            clipping_warning: false,
            composition_guide: CompositionGuide::Off,
            magnifier_loupe: false,
            gallery_matte: GalleryMatte::Off,
        }
    }
}

/// Whether `id` is a `view.photokitty.*` shell command.
pub fn handles(id: &str) -> bool {
    matches!(
        id,
        "view.photokitty.quickRetouchBar"
            | "view.photokitty.beforeAfterSplit"
            | "view.photokitty.focusPeaking"
            | "view.photokitty.clippingWarning"
            | "view.photokitty.compositionGuide"
            | "view.photokitty.magnifierLoupe"
            | "view.photokitty.galleryMatte"
    )
}

pub fn is_enabled(app: &PhotocraftApp, id: &str) -> Option<bool> {
    if !handles(id) {
        return None;
    }
    if id == "view.photokitty.quickRetouchBar" {
        return Some(true);
    }
    Some(app.session.active().is_some())
}

pub fn checked(app: &PhotocraftApp, id: &str) -> Option<bool> {
    let h = &app.ui.photokitty_hud;
    match id {
        "view.photokitty.quickRetouchBar" => Some(h.quick_retouch_bar),
        "view.photokitty.beforeAfterSplit" => Some(h.before_after_split),
        "view.photokitty.focusPeaking" => Some(h.focus_peaking),
        "view.photokitty.clippingWarning" => Some(h.clipping_warning),
        "view.photokitty.compositionGuide" => Some(h.composition_guide != CompositionGuide::Off),
        "view.photokitty.magnifierLoupe" => Some(h.magnifier_loupe),
        "view.photokitty.galleryMatte" => Some(h.gallery_matte != GalleryMatte::Off),
        _ => None,
    }
}

pub fn invoke(app: &mut PhotocraftApp, ctx: &egui::Context, id: &str, params: &Value) -> Option<Result<Value, String>> {
    if !handles(id) {
        return None;
    }
    let h = &mut app.ui.photokitty_hud;
    let explicit_on = params.get("on").and_then(Value::as_bool);
    let res = match id {
        "view.photokitty.quickRetouchBar" => {
            h.quick_retouch_bar = explicit_on.unwrap_or(!h.quick_retouch_bar);
            json!({ "quickRetouchBar": h.quick_retouch_bar })
        }
        "view.photokitty.beforeAfterSplit" => {
            if let Some(pos) = params.get("splitPos").and_then(Value::as_f64)
                && pos.is_finite()
            {
                h.split_pos = (pos as f32).clamp(0.05, 0.95);
            }
            h.before_after_split = explicit_on.unwrap_or(!h.before_after_split);
            json!({ "beforeAfterSplit": h.before_after_split, "splitPos": h.split_pos })
        }
        "view.photokitty.focusPeaking" => {
            h.focus_peaking = explicit_on.unwrap_or(!h.focus_peaking);
            json!({ "focusPeaking": h.focus_peaking })
        }
        "view.photokitty.clippingWarning" => {
            h.clipping_warning = explicit_on.unwrap_or(!h.clipping_warning);
            json!({ "clippingWarning": h.clipping_warning })
        }
        "view.photokitty.compositionGuide" => {
            if let Some(mode_str) = params.get("mode").and_then(Value::as_str) {
                let Some(mode) = CompositionGuide::from_name(mode_str) else {
                    return Some(Err(format!("unknown composition guide mode: {mode_str}")));
                };
                h.composition_guide = mode;
            } else if let Some(on) = explicit_on {
                h.composition_guide = if on { CompositionGuide::RuleOfThirds } else { CompositionGuide::Off };
            } else {
                h.composition_guide = h.composition_guide.cycle();
            }
            json!({ "compositionGuide": h.composition_guide.label() })
        }
        "view.photokitty.magnifierLoupe" => {
            h.magnifier_loupe = explicit_on.unwrap_or(!h.magnifier_loupe);
            json!({ "magnifierLoupe": h.magnifier_loupe })
        }
        "view.photokitty.galleryMatte" => {
            if let Some(mode_str) = params.get("mode").and_then(Value::as_str) {
                let Some(mode) = GalleryMatte::from_name(mode_str) else {
                    return Some(Err(format!("unknown gallery matte mode: {mode_str}")));
                };
                h.gallery_matte = mode;
            } else if let Some(on) = explicit_on {
                h.gallery_matte = if on { GalleryMatte::MuseumWhite } else { GalleryMatte::Off };
            } else {
                h.gallery_matte = h.gallery_matte.cycle();
            }
            json!({ "galleryMatte": h.gallery_matte.label() })
        }
        _ => return None,
    };
    ctx.request_repaint();
    Some(Ok(res))
}

/// Cached analysis & before-split textures stored in egui temp memory per document revision.
#[derive(Clone)]
struct CachedOverlayTextures {
    key: (DocId, u64, bool, bool, bool),
    analysis_tex: Option<egui::TextureHandle>,
    before_tex: Option<egui::TextureHandle>,
}

fn first_raster_surface(doc: &Document) -> Option<&photocraft_raster::Surface> {
    for layer in &doc.layers {
        if let LayerContent::Raster(s) = &layer.content {
            return Some(s);
        }
    }
    None
}

fn active_or_first_raster_surface(doc: &Document, active: Option<photocraft_doc::LayerId>) -> Option<&photocraft_raster::Surface> {
    if let Some(id) = active
        && let Some(l) = doc.layer(id)
        && let LayerContent::Raster(s) = &l.content
    {
        return Some(s);
    }
    for layer in doc.layers.iter().rev() {
        if layer.visible
            && let LayerContent::Raster(s) = &layer.content
        {
            return Some(s);
        }
    }
    first_raster_surface(doc)
}

fn ensure_overlay_cache(
    ctx: &egui::Context,
    doc: &Document,
    revision: u64,
    active_layer: Option<photocraft_doc::LayerId>,
    want_peaking: bool,
    want_clipping: bool,
    want_split: bool,
) -> Option<CachedOverlayTextures> {
    let cache_id = Id::unique(("pk-overlay-cache", doc.id.0));
    let key = (doc.id, revision, want_peaking, want_clipping, want_split);
    if let Some(existing) = ctx.data(|d| d.get_temp::<CachedOverlayTextures>(cache_id))
        && existing.key == key
    {
        return Some(existing);
    }

    let w = doc.size.width.max(1);
    let h = doc.size.height.max(1);
    let max_dim = 280usize;
    let step = ((w.max(h) as usize).div_ceil(max_dim)).max(1);
    let gw = (w as usize).div_ceil(step).max(1);
    let gh = (h as usize).div_ceil(step).max(1);

    let curr_surf = active_or_first_raster_surface(doc, active_layer)?;
    let mut sample_grid = vec![[0.0f32; 4]; gw * gh];
    for gy in 0..gh {
        let py = ((gy * step) as i32).min(h as i32 - 1);
        for gx in 0..gw {
            let px = ((gx * step) as i32).min(w as i32 - 1);
            let r = curr_surf.sample_channel(px, py, 0).clamp(0.0, 1.0);
            let g = curr_surf.sample_channel(px, py, 1).clamp(0.0, 1.0);
            let b = curr_surf.sample_channel(px, py, 2).clamp(0.0, 1.0);
            let a = curr_surf.sample_channel(px, py, 3).clamp(0.0, 1.0);
            sample_grid[gy * gw + gx] = [r, g, b, a];
        }
    }

    let analysis_tex = if want_peaking || want_clipping {
        let mut pixels = vec![Color32::TRANSPARENT; gw * gh];
        for gy in 0..gh {
            for gx in 0..gw {
                let idx = gy * gw + gx;
                let [r, g, b, a] = sample_grid[idx];
                if a <= 0.05 {
                    continue;
                }
                if want_clipping {
                    let max_c = r.max(g).max(b);
                    let min_c = r.min(g).min(b);
                    if max_c >= 0.985 {
                        pixels[idx] = Color32::from_rgba_unmultiplied(255, 68, 58, 215);
                        continue;
                    } else if min_c <= 0.015 {
                        pixels[idx] = Color32::from_rgba_unmultiplied(49, 161, 243, 215);
                        continue;
                    }
                }
                if want_peaking && gx > 0 && gx + 1 < gw && gy > 0 && gy + 1 < gh {
                    let luma = |p: [f32; 4]| 0.2126 * p[0] + 0.7152 * p[1] + 0.0722 * p[2];
                    let c = luma(sample_grid[idx]);
                    let l = luma(sample_grid[idx - 1]);
                    let r_n = luma(sample_grid[idx + 1]);
                    let u = luma(sample_grid[idx - gw]);
                    let d = luma(sample_grid[idx + gw]);
                    let edge = ((r_n - l).abs() + (d - u).abs() + (4.0 * c - l - r_n - u - d).abs() * 0.5).clamp(0.0, 1.0);
                    if edge >= 0.11 {
                        let strength = ((edge - 0.11) / 0.35).clamp(0.25, 1.0);
                        let alpha = (strength * 235.0).round() as u8;
                        pixels[idx] = Color32::from_rgba_unmultiplied(0x31, 0xA1, 0xF3, alpha);
                    }
                }
            }
        }
        let img = egui::ColorImage::new([gw, gh], pixels);
        Some(ctx.load_texture("pk-analysis-overlay", img, TextureOptions::LINEAR))
    } else {
        None
    };

    let before_tex = if want_split {
        if let Some(base_surf) = first_raster_surface(doc) {
            let mut pixels = Vec::with_capacity(gw * gh);
            for gy in 0..gh {
                let py = ((gy * step) as i32).min(h as i32 - 1);
                for gx in 0..gw {
                    let px = ((gx * step) as i32).min(w as i32 - 1);
                    let r = (base_surf.sample_channel(px, py, 0).clamp(0.0, 1.0) * 255.0).round() as u8;
                    let g = (base_surf.sample_channel(px, py, 1).clamp(0.0, 1.0) * 255.0).round() as u8;
                    let b = (base_surf.sample_channel(px, py, 2).clamp(0.0, 1.0) * 255.0).round() as u8;
                    let a = (base_surf.sample_channel(px, py, 3).clamp(0.0, 1.0) * 255.0).round() as u8;
                    pixels.push(Color32::from_rgba_unmultiplied(r, g, b, a));
                }
            }
            let img = egui::ColorImage::new([gw, gh], pixels);
            Some(ctx.load_texture("pk-before-split", img, TextureOptions::LINEAR))
        } else {
            None
        }
    } else {
        None
    };

    let cached = CachedOverlayTextures { key, analysis_tex, before_tex };
    ctx.data_mut(|d| d.insert_temp(cache_id, cached.clone()));
    Some(cached)
}

/// Paints PhotoKitty's photographer canvas overlays and floating HUDs on the primary canvas view.
#[allow(clippy::too_many_arguments)]
pub fn paint_canvas_overlays(
    app: &mut PhotocraftApp,
    ui: &mut egui::Ui,
    ctx: &egui::Context,
    painter: &egui::Painter,
    xf: &ViewXform,
    idx: usize,
    canvas_rect: Rect,
    img_rect: Rect,
) {
    if app.session.active_index() != Some(idx) {
        return;
    }
    let Some((doc, revision, active_layer)) = app.session.documents().get(idx).map(|st| (st.doc.clone(), st.revision, st.active_layer)) else {
        return;
    };

    // 1. Gallery Passepartout Matte Frame Preview (#14)
    let matte_mode = app.ui.photokitty_hud.gallery_matte;
    let matte_t = ctx.animate_bool_with_time(Id::unique("pk-gallery-matte-fade"), matte_mode != GalleryMatte::Off, 0.16);
    if matte_t > 0.01
        && let Some(base_col) = matte_mode.color()
    {
        let col = Color32::from_rgba_unmultiplied(base_col.r(), base_col.g(), base_col.b(), (matte_t * 255.0).round() as u8);
        let top_band = Rect::from_min_max(canvas_rect.min, pos2(canvas_rect.max.x, img_rect.min.y.clamp(canvas_rect.min.y, canvas_rect.max.y)));
        let bot_band = Rect::from_min_max(pos2(canvas_rect.min.x, img_rect.max.y.clamp(canvas_rect.min.y, canvas_rect.max.y)), canvas_rect.max);
        let mid_y0 = img_rect.min.y.clamp(canvas_rect.min.y, canvas_rect.max.y);
        let mid_y1 = img_rect.max.y.clamp(canvas_rect.min.y, canvas_rect.max.y);
        let left_band = Rect::from_min_max(pos2(canvas_rect.min.x, mid_y0), pos2(img_rect.min.x.clamp(canvas_rect.min.x, canvas_rect.max.x), mid_y1));
        let right_band = Rect::from_min_max(pos2(img_rect.max.x.clamp(canvas_rect.min.x, canvas_rect.max.x), mid_y0), pos2(canvas_rect.max.x, mid_y1));
        for band in [top_band, bot_band, left_band, right_band] {
            if band.width() > 0.0 && band.height() > 0.0 {
                painter.rect_filled(band, 0.0, col);
            }
        }
        // Subtle gallery passepartout inner bevel border around the image
        painter.rect_stroke(img_rect.expand(1.5), 0.0, Stroke::new(1.5, Color32::from_black_alpha((90.0 * matte_t) as u8)), StrokeKind::Outside);
        painter.rect_stroke(img_rect.expand(3.0), 0.0, Stroke::new(1.0, Color32::from_white_alpha((120.0 * matte_t) as u8)), StrokeKind::Outside);
    }

    let want_peaking = app.ui.photokitty_hud.focus_peaking;
    let want_clipping = app.ui.photokitty_hud.clipping_warning;
    let want_split = app.ui.photokitty_hud.before_after_split;
    let want_loupe = app.ui.photokitty_hud.magnifier_loupe;

    let cached = if want_peaking || want_clipping || want_split {
        ensure_overlay_cache(ctx, &doc, revision, active_layer, want_peaking, want_clipping, want_split)
    } else {
        None
    };

    // 2. Focus Peaking (#10) & Highlight/Shadow Clipping Warning (#11)
    let analysis_t = ctx.animate_bool_with_time(Id::unique("pk-analysis-fade"), want_peaking || want_clipping, 0.14);
    if analysis_t > 0.01
        && let Some(tex) = cached.as_ref().and_then(|c| c.analysis_tex.as_ref())
    {
        let tint = Color32::from_white_alpha((analysis_t * 240.0).round() as u8);
        let b = doc.bounds();
        let (x0, y0, x1, y1) = (b.x0 as f32, b.y0 as f32, b.x1 as f32, b.y1 as f32);
        let mut mesh = Mesh::with_texture(tex.id());
        for (p, uv) in [((x0, y0), (0.0, 0.0)), ((x1, y0), (1.0, 0.0)), ((x1, y1), (1.0, 1.0)), ((x0, y1), (0.0, 1.0))] {
            mesh.vertices.push(egui::epaint::Vertex { pos: xf.to_screen(p.0, p.1), uv: pos2(uv.0, uv.1), color: tint });
        }
        mesh.add_triangle(0, 1, 2);
        mesh.add_triangle(0, 2, 3);
        painter.add(egui::Shape::mesh(mesh));
    }

    // 3. Interactive Before / After Split-Screen Wipe (#9)
    let split_fade = ctx.animate_bool_with_time(Id::unique("pk-split-fade"), want_split, 0.15);
    if split_fade > 0.01 && img_rect.width() > 24.0 && img_rect.height() > 24.0 {
        let target_split = app.ui.photokitty_hud.split_pos.clamp(0.05, 0.95);
        let anim_split = ctx.animate_value_with_time(Id::unique("pk-split-pos"), target_split, 0.12);
        let split_x = img_rect.left() + img_rect.width() * anim_split;

        if let Some(before_tex) = cached.as_ref().and_then(|c| c.before_tex.as_ref()) {
            let left_rect = Rect::from_min_max(img_rect.min, pos2(split_x, img_rect.max.y));
            let uv_rect = Rect::from_min_max(pos2(0.0, 0.0), pos2(anim_split, 1.0));
            painter.image(before_tex.id(), left_rect, uv_rect, Color32::from_white_alpha((split_fade * 255.0) as u8));
        }

        // Divider line & interactive handle
        let line_top = pos2(split_x, img_rect.top());
        let line_bot = pos2(split_x, img_rect.bottom());
        painter.line_segment([line_top, line_bot], Stroke::new(3.0, Color32::from_black_alpha((160.0 * split_fade) as u8)));
        painter.line_segment([line_top, line_bot], Stroke::new(1.5, ACCENT_BLUE));

        let handle_center = pos2(split_x, img_rect.center().y.clamp(canvas_rect.top() + 30.0, canvas_rect.bottom() - 60.0));
        let handle_rect = Rect::from_center_size(handle_center, vec2(28.0, 28.0));
        let resp = ui.interact(handle_rect.expand(6.0), Id::unique(("pk-split-handle", idx)), Sense::click_and_drag());
        if resp.hovered() || resp.dragged() {
            ctx.set_cursor_icon(egui::CursorIcon::ResizeHorizontal);
        }
        if resp.double_clicked() {
            app.ui.photokitty_hud.split_pos = 0.5;
            ctx.request_repaint();
        } else if resp.dragged()
            && let Some(p) = ctx.pointer_interact_pos()
        {
            app.ui.photokitty_hud.split_pos = ((p.x - img_rect.left()) / img_rect.width().max(1.0)).clamp(0.05, 0.95);
            ctx.request_repaint();
        }

        let handle_hover = ctx.animate_bool_with_time(Id::unique("pk-split-handle-hover"), resp.hovered() || resp.dragged(), 0.12);
        let radius = 13.0 + handle_hover * 1.5;
        painter.circle_filled(handle_center, radius + 1.5, Color32::from_black_alpha(150));
        painter.circle_filled(handle_center, radius, ACCENT_BLUE);
        painter.circle_stroke(handle_center, radius, Stroke::new(1.2, Color32::WHITE));
        painter.text(handle_center, Align2::CENTER_CENTER, "◀ ▶", FontId::proportional(9.5), Color32::WHITE);

        // BEFORE / AFTER pills at top of image
        let badge_y = (img_rect.top() + 18.0).max(canvas_rect.top() + 18.0);
        if split_x - img_rect.left() > 64.0 {
            draw_frosted_pill(painter, pos2(img_rect.left() + 36.0, badge_y), "BEFORE", false);
        }
        if img_rect.right() - split_x > 64.0 {
            draw_frosted_pill(painter, pos2(img_rect.right() - 36.0, badge_y), "AFTER", true);
        }
    }

    // 4. Photographer Composition Guide Overlay (#12)
    let guide_mode = app.ui.photokitty_hud.composition_guide;
    let guide_t = ctx.animate_bool_with_time(Id::unique("pk-comp-guide-fade"), guide_mode != CompositionGuide::Off, 0.14);
    if guide_t > 0.01 && img_rect.width() > 16.0 && img_rect.height() > 16.0 {
        paint_composition_guide(painter, img_rect, guide_mode, guide_t);
    }

    // 5. Floating 200% Magnifier Loupe HUD (#13)
    let loupe_t = ctx.animate_bool_with_time(Id::unique("pk-loupe-fade"), want_loupe, 0.14);
    if loupe_t > 0.01
        && let Some(cursor_pos) = ctx.pointer_hover_pos().filter(|p| canvas_rect.contains(*p))
    {
        paint_magnifier_loupe(painter, xf, &doc, active_layer, canvas_rect, cursor_pos, loupe_t);
    }

    // 6. Floating Quick-Retouch Pill Bar (#8)
    let bar_t = ctx.animate_bool_with_time(Id::unique("pk-quick-retouch-bar-fade"), app.ui.photokitty_hud.quick_retouch_bar, 0.15);
    if bar_t > 0.01 && canvas_rect.width() > 340.0 && canvas_rect.height() > 120.0 {
        show_quick_retouch_bar(app, ctx, canvas_rect, bar_t);
    }
}

fn draw_frosted_pill(painter: &egui::Painter, center: Pos2, text: &str, accent: bool) {
    let rect = Rect::from_center_size(center, vec2(56.0, 20.0));
    let bg = if accent {
        Color32::from_rgba_unmultiplied(0x31, 0xA1, 0xF3, 215)
    } else {
        Color32::from_rgba_unmultiplied(18, 20, 24, 210)
    };
    painter.rect_filled(rect, CornerRadius::same(10), bg);
    painter.rect_stroke(
        rect,
        CornerRadius::same(10),
        Stroke::new(1.0, if accent { Color32::WHITE } else { ACCENT_BLUE }),
        StrokeKind::Inside,
    );
    painter.text(center, Align2::CENTER_CENTER, text, FontId::proportional(10.0), Color32::WHITE);
}

fn paint_composition_guide(painter: &egui::Painter, r: Rect, mode: CompositionGuide, alpha_t: f32) {
    let shadow = Stroke::new(2.0, Color32::from_black_alpha((135.0 * alpha_t) as u8));
    let line = Stroke::new(1.15, Color32::from_rgba_unmultiplied(0x31, 0xA1, 0xF3, (225.0 * alpha_t) as u8));
    let draw_seg = |a: Pos2, b: Pos2| {
        painter.line_segment([a, b], shadow);
        painter.line_segment([a, b], line);
    };

    match mode {
        CompositionGuide::Off => {}
        CompositionGuide::RuleOfThirds => {
            for i in 1..=2 {
                let f = i as f32 / 3.0;
                let x = r.left() + r.width() * f;
                let y = r.top() + r.height() * f;
                draw_seg(pos2(x, r.top()), pos2(x, r.bottom()));
                draw_seg(pos2(r.left(), y), pos2(r.right(), y));
            }
            for ix in 1..=2 {
                for iy in 1..=2 {
                    let p = pos2(r.left() + r.width() * (ix as f32 / 3.0), r.top() + r.height() * (iy as f32 / 3.0));
                    painter.circle_stroke(p, 4.0, line);
                }
            }
        }
        CompositionGuide::GoldenRatio => {
            for f in [0.381966f32, 0.618034f32] {
                let x = r.left() + r.width() * f;
                let y = r.top() + r.height() * f;
                draw_seg(pos2(x, r.top()), pos2(x, r.bottom()));
                draw_seg(pos2(r.left(), y), pos2(r.right(), y));
            }
        }
        CompositionGuide::GoldenSpiral => {
            let mut box_r = r;
            let phi = 0.618034f32;
            for step in 0..6 {
                let (arc_center, rx, ry, a0, a1) = match step % 4 {
                    0 => {
                        let split_x = box_r.left() + box_r.width() * phi;
                        draw_seg(pos2(split_x, box_r.top()), pos2(split_x, box_r.bottom()));
                        let c = pos2(split_x, box_r.bottom());
                        let rad_x = split_x - box_r.left();
                        let rad_y = box_r.height();
                        box_r.min.x = split_x;
                        (c, rad_x, rad_y, std::f32::consts::PI, std::f32::consts::FRAC_PI_2 * 3.0)
                    }
                    1 => {
                        let split_y = box_r.top() + box_r.height() * phi;
                        draw_seg(pos2(box_r.left(), split_y), pos2(box_r.right(), split_y));
                        let c = pos2(box_r.left(), split_y);
                        let rad_x = box_r.width();
                        let rad_y = split_y - box_r.top();
                        box_r.min.y = split_y;
                        (c, rad_x, rad_y, std::f32::consts::FRAC_PI_2 * 3.0, std::f32::consts::TAU)
                    }
                    2 => {
                        let split_x = box_r.right() - box_r.width() * phi;
                        draw_seg(pos2(split_x, box_r.top()), pos2(split_x, box_r.bottom()));
                        let c = pos2(split_x, box_r.top());
                        let rad_x = box_r.right() - split_x;
                        let rad_y = box_r.height();
                        box_r.max.x = split_x;
                        (c, rad_x, rad_y, 0.0, std::f32::consts::FRAC_PI_2)
                    }
                    _ => {
                        let split_y = box_r.bottom() - box_r.height() * phi;
                        draw_seg(pos2(box_r.left(), split_y), pos2(box_r.right(), split_y));
                        let c = pos2(box_r.right(), split_y);
                        let rad_x = box_r.width();
                        let rad_y = box_r.bottom() - split_y;
                        box_r.max.y = split_y;
                        (c, rad_x, rad_y, std::f32::consts::FRAC_PI_2, std::f32::consts::PI)
                    }
                };
                let pts: Vec<Pos2> = (0..=16)
                    .map(|k| {
                        let a = a0 + (a1 - a0) * (k as f32 / 16.0);
                        pos2(arc_center.x + a.cos() * rx, arc_center.y + a.sin() * ry)
                    })
                    .collect();
                for pair in pts.windows(2) {
                    draw_seg(pair[0], pair[1]);
                }
            }
        }
        CompositionGuide::DiagonalTriangles => {
            draw_seg(r.left_top(), r.right_bottom());
            let d = r.right_bottom() - r.left_top();
            let len_sq = d.length_sq().max(1.0);
            for corner in [r.right_top(), r.left_bottom()] {
                let v = corner - r.left_top();
                let t = (v.dot(d) / len_sq).clamp(0.0, 1.0);
                let proj = r.left_top() + d * t;
                draw_seg(corner, proj);
            }
        }
    }
}

fn paint_magnifier_loupe(
    painter: &egui::Painter,
    xf: &ViewXform,
    doc: &Document,
    active_layer: Option<photocraft_doc::LayerId>,
    canvas_rect: Rect,
    cursor_pos: Pos2,
    alpha_t: f32,
) {
    let [dx, dy] = xf.to_doc(cursor_pos);
    let w = doc.size.width as i32;
    let h = doc.size.height as i32;
    let loupe_size = vec2(168.0, 186.0);
    let mut top_left = cursor_pos + vec2(22.0, -loupe_size.y - 14.0);
    if top_left.x + loupe_size.x > canvas_rect.right() - 8.0 {
        top_left.x = cursor_pos.x - loupe_size.x - 22.0;
    }
    if top_left.y < canvas_rect.top() + 8.0 {
        top_left.y = cursor_pos.y + 22.0;
    }
    let card_rect = Rect::from_min_size(top_left, loupe_size);
    let grid_rect = Rect::from_min_size(card_rect.min + vec2(8.0, 8.0), vec2(152.0, 152.0));

    painter.rect_filled(card_rect.expand(2.0), CornerRadius::same(12), Color32::from_black_alpha((140.0 * alpha_t) as u8));
    painter.rect_filled(card_rect, CornerRadius::same(10), Color32::from_rgba_unmultiplied(18, 20, 24, (242.0 * alpha_t) as u8));
    painter.rect_stroke(card_rect, CornerRadius::same(10), Stroke::new(1.4, ACCENT_BLUE), StrokeKind::Inside);

    let cells = 11i32;
    let half = cells / 2;
    let cell_w = grid_rect.width() / cells as f32;
    let surf = active_or_first_raster_surface(doc, active_layer);

    let sample_at = |px: i32, py: i32| -> [f32; 4] {
        if px < 0 || py < 0 || px >= w || py >= h {
            return [0.12, 0.13, 0.15, 1.0];
        }
        if let Some(s) = surf {
            [
                s.sample_channel(px, py, 0).clamp(0.0, 1.0),
                s.sample_channel(px, py, 1).clamp(0.0, 1.0),
                s.sample_channel(px, py, 2).clamp(0.0, 1.0),
                s.sample_channel(px, py, 3).clamp(0.0, 1.0),
            ]
        } else {
            [0.12, 0.13, 0.15, 1.0]
        }
    };

    let base_x = dx.floor() as i32;
    let base_y = dy.floor() as i32;
    for cy in -half..=half {
        for cx in -half..=half {
            let rgba = sample_at(base_x.saturating_add(cx), base_y.saturating_add(cy));
            let c = Color32::from_rgba_unmultiplied(
                (rgba[0] * 255.0).round() as u8,
                (rgba[1] * 255.0).round() as u8,
                (rgba[2] * 255.0).round() as u8,
                (alpha_t * 255.0).round() as u8,
            );
            let cell_rect = Rect::from_min_size(
                pos2(grid_rect.left() + (cx + half) as f32 * cell_w, grid_rect.top() + (cy + half) as f32 * cell_w),
                vec2(cell_w + 0.5, cell_w + 0.5),
            );
            painter.rect_filled(cell_rect, 0.0, c);
        }
    }

    // Center crosshair pixel reticle
    let center_cell = Rect::from_min_size(
        pos2(grid_rect.left() + half as f32 * cell_w, grid_rect.top() + half as f32 * cell_w),
        vec2(cell_w, cell_w),
    );
    painter.rect_stroke(center_cell.expand(1.0), 0.0, Stroke::new(1.5, ACCENT_BLUE), StrokeKind::Outside);
    painter.rect_stroke(grid_rect, CornerRadius::same(6), Stroke::new(1.0, Color32::from_white_alpha(45)), StrokeKind::Inside);

    let center_rgba = sample_at(base_x, base_y);
    let r8 = (center_rgba[0] * 255.0).round() as u8;
    let g8 = (center_rgba[1] * 255.0).round() as u8;
    let b8 = (center_rgba[2] * 255.0).round() as u8;
    let luma = ((0.2126 * center_rgba[0] + 0.7152 * center_rgba[1] + 0.0722 * center_rgba[2]) * 100.0).round() as i32;
    let readout = format!("#{r8:02X}{g8:02X}{b8:02X} · L:{luma}% · ({base_x}, {base_y})");
    painter.text(
        pos2(card_rect.center().x, card_rect.bottom() - 11.0),
        Align2::CENTER_CENTER,
        readout,
        FontId::monospace(9.5),
        Color32::from_gray(230),
    );
}

fn show_quick_retouch_bar(app: &mut PhotocraftApp, ctx: &egui::Context, canvas_rect: Rect, alpha_t: f32) {
    let bar_pos = pos2(canvas_rect.center().x, canvas_rect.bottom() - 14.0 + (1.0 - alpha_t) * 14.0);
    let mut dispatch_cmd: Option<(&'static str, Value)> = None;

    egui::Area::new(Id::unique("pk-floating-quick-retouch-bar"))
        .order(Order::Middle)
        .pivot(Align2::CENTER_BOTTOM)
        .fixed_pos(bar_pos)
        .constrain_to(canvas_rect)
        .show(ctx, |ui| {
            let t = crate::theme::Tokens::get(ctx);
            let frame = egui::Frame::NONE
                .fill(t.dock.gamma_multiply(0.95))
                .stroke(Stroke::new(1.0, ACCENT_BLUE.gamma_multiply(0.65)))
                .corner_radius(CornerRadius::same(16))
                .inner_margin(egui::Margin::symmetric(10, 5));

            frame.show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 4.0;
                    // Brand spark dot
                    let (dot_r, _) = ui.allocate_exact_size(vec2(10.0, 18.0), Sense::hover());
                    ui.painter().circle_filled(dot_r.center(), 3.5, ACCENT_BLUE);

                    if pill_button(ui, "Resize", app.ui.tool == crate::state::Tool::Resize, "Interactive 8-Handle Resize Tool") {
                        dispatch_cmd = Some(("tools.select.resize", json!({})));
                    }

                    let filter_pills: &[(&str, &str, &str)] = &[
                        ("Auto WB", "image.photokitty.autoWhiteBalance", "Auto White Balance & Tint…"),
                        ("Vignette", "filter.photokitty.vignette", "Vignette & Lens Falloff…"),
                        ("Split Tone", "filter.photokitty.splitToning", "Split Toning & Color Grade…"),
                        ("Clarity", "filter.photokitty.clarity", "Clarity & Micro-Contrast…"),
                        ("Dehaze", "filter.photokitty.dehaze", "Dehaze & Atmospheric Depth…"),
                        ("Orton", "filter.photokitty.orton", "Orton Dreamy Glow…"),
                        ("Film", "filter.photokitty.filmEmulation", "Film Stock Emulation…"),
                        ("Cutout", "layer.photokitty.quickCutout", "Quick Subject Cutout Mask…"),
                        ("Frame", "layer.photokitty.photoFrame", "Photo Border & Frame…"),
                        ("Round", "layer.photokitty.roundedShapeMask", "Rounded Corners & Shape Mask…"),
                    ];
                    for &(label, cmd_id, tip) in filter_pills {
                        if pill_button(ui, label, false, tip) {
                            dispatch_cmd = Some((cmd_id, json!({})));
                        }
                    }

                    ui.separator();

                    let hud = &app.ui.photokitty_hud;
                    let overlay_pills: &[(&str, &str, bool, &str)] = &[
                        ("Split", "view.photokitty.beforeAfterSplit", hud.before_after_split, "Toggle Before / After Split Wipe"),
                        ("Peak", "view.photokitty.focusPeaking", hud.focus_peaking, "Toggle Focus Peaking Overlay"),
                        ("Clip", "view.photokitty.clippingWarning", hud.clipping_warning, "Toggle Highlight & Shadow Clipping Warning"),
                        (
                            "Guide",
                            "view.photokitty.compositionGuide",
                            hud.composition_guide != CompositionGuide::Off,
                            "Cycle Composition Guide (Thirds / Phi / Spiral / Triangles)",
                        ),
                        ("Loupe", "view.photokitty.magnifierLoupe", hud.magnifier_loupe, "Toggle 200% Magnifier Loupe HUD"),
                        (
                            "Matte",
                            "view.photokitty.galleryMatte",
                            hud.gallery_matte != GalleryMatte::Off,
                            "Cycle Passepartout Gallery Matte Frame",
                        ),
                    ];
                    for &(label, cmd_id, active, tip) in overlay_pills {
                        if pill_button(ui, label, active, tip) {
                            dispatch_cmd = Some((cmd_id, json!({})));
                        }
                    }

                    if pill_button(ui, "×", false, "Hide Quick-Retouch Bar (re-enable in View › PhotoKitty Overlays)") {
                        dispatch_cmd = Some(("view.photokitty.quickRetouchBar", json!({ "on": false })));
                    }
                });
            });
        });

    if let Some((cmd_id, params)) = dispatch_cmd
        && let Err(e) = crate::menus::invoke(app, ctx, cmd_id, params)
    {
        app.ui.status = e;
        app.ui.status_error = true;
    }
}

fn pill_button(ui: &mut egui::Ui, label: &str, active: bool, tooltip: &str) -> bool {
    let font = FontId::proportional(11.0);
    let galley = ui.painter().layout_no_wrap(label.to_string(), font.clone(), Color32::WHITE);
    let size = vec2(galley.size().x + 14.0, 21.0);
    let (rect, resp) = ui.allocate_exact_size(size, Sense::click());
    let hover_t = ui.ctx().animate_bool_with_time(resp.id.with("hover"), resp.hovered(), 0.12);
    let active_t = ui.ctx().animate_bool_with_time(resp.id.with("active"), active, 0.14);

    let bg = if active_t > 0.01 {
        Color32::from_rgba_unmultiplied(0x31, 0xA1, 0xF3, (45.0 + active_t * 175.0).round() as u8)
    } else if hover_t > 0.01 {
        Color32::from_rgba_unmultiplied(0x31, 0xA1, 0xF3, (hover_t * 55.0).round() as u8)
    } else {
        Color32::TRANSPARENT
    };
    ui.painter().rect_filled(rect, CornerRadius::same(10), bg);
    if active_t > 0.01 || hover_t > 0.01 {
        let stroke_a = ((active_t * 220.0) + (hover_t * 110.0)).clamp(0.0, 255.0) as u8;
        ui.painter().rect_stroke(
            rect,
            CornerRadius::same(10),
            Stroke::new(1.0, Color32::from_rgba_unmultiplied(0x31, 0xA1, 0xF3, stroke_a)),
            StrokeKind::Inside,
        );
    }
    let text_col = if active {
        Color32::WHITE
    } else {
        crate::theme::Tokens::get(ui.ctx()).text
    };
    ui.painter().text(rect.center(), Align2::CENTER_CENTER, label, font, text_col);
    let clicked = resp.clicked();
    resp.on_hover_text(tooltip);
    clicked
}

/// Renders PhotoKitty's active-overlay toggle badges and live cursor Luma/EV readout in the status bar (#15).
/// Returns the command ID clicked, if any, so the caller can dispatch it via `crate::menus::invoke`.
pub fn status_bar_badges(app: &PhotocraftApp, ui: &mut egui::Ui) -> Option<&'static str> {
    app.session.active()?;
    let mut clicked_cmd: Option<&'static str> = None;
    let hud = &app.ui.photokitty_hud;
    let badges: &[(&str, &str, bool, &str)] = &[
        ("HUD", "view.photokitty.quickRetouchBar", hud.quick_retouch_bar, "Toggle Quick-Retouch Floating Bar"),
        ("SPLIT", "view.photokitty.beforeAfterSplit", hud.before_after_split, "Toggle Before / After Split Wipe"),
        ("PEAK", "view.photokitty.focusPeaking", hud.focus_peaking, "Toggle Focus Peaking Overlay"),
        ("CLIP", "view.photokitty.clippingWarning", hud.clipping_warning, "Toggle Highlight & Shadow Clipping Warning"),
        (
            "GRID",
            "view.photokitty.compositionGuide",
            hud.composition_guide != CompositionGuide::Off,
            "Cycle Composition Guide Overlay",
        ),
        ("LOUPE", "view.photokitty.magnifierLoupe", hud.magnifier_loupe, "Toggle 200% Magnifier Loupe HUD"),
        (
            "MATTE",
            "view.photokitty.galleryMatte",
            hud.gallery_matte != GalleryMatte::Off,
            "Cycle Passepartout Gallery Matte Frame",
        ),
    ];

    ui.separator();
    for &(label, cmd_id, active, tip) in badges {
        let font = FontId::proportional(9.5);
        let galley = ui.painter().layout_no_wrap(label.to_string(), font.clone(), Color32::WHITE);
        let (rect, resp) = ui.allocate_exact_size(vec2(galley.size().x + 10.0, 15.0), Sense::click());
        let hover_t = ui.ctx().animate_bool_with_time(resp.id.with("sb-hover"), resp.hovered(), 0.12);
        let active_t = ui.ctx().animate_bool_with_time(resp.id.with("sb-active"), active, 0.14);
        if active_t > 0.01 || hover_t > 0.01 {
            let fill_a = (active_t * 190.0 + hover_t * 45.0).clamp(0.0, 230.0) as u8;
            ui.painter().rect_filled(rect, CornerRadius::same(7), Color32::from_rgba_unmultiplied(0x31, 0xA1, 0xF3, fill_a));
        }
        let text_col = if active {
            Color32::WHITE
        } else {
            crate::theme::Tokens::get(ui.ctx()).text_dim
        };
        ui.painter().text(rect.center(), Align2::CENTER_CENTER, label, font, text_col);
        if resp.clicked() {
            clicked_cmd = Some(cmd_id);
        }
        resp.on_hover_text(tip);
    }

    // Live cursor Luma & EV readout when hovering the active document
    if let (Some([dx, dy]), Some(st)) = (app.hover_doc, app.session.active())
        && dx >= 0.0
        && dy >= 0.0
        && dx < f64::from(st.doc.size.width)
        && dy < f64::from(st.doc.size.height)
        && let Some(surf) = active_or_first_raster_surface(&st.doc, st.active_layer)
    {
        let (px, py) = (dx.floor() as i32, dy.floor() as i32);
        let r = surf.sample_channel(px, py, 0).clamp(0.0, 1.0);
        let g = surf.sample_channel(px, py, 1).clamp(0.0, 1.0);
        let b = surf.sample_channel(px, py, 2).clamp(0.0, 1.0);
        let luma = (0.2126 * r + 0.7152 * g + 0.0722 * b).clamp(0.0, 1.0);
        let ev = (luma.max(0.001) / 0.18).log2();
        ui.separator();
        ui.label(
            egui::RichText::new(format!("L:{:3.0}%  EV:{:+.1}", luma * 100.0, ev))
                .size(10.5)
                .color(ACCENT_BLUE),
        );
    }

    clicked_cmd
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hud_shell_commands_toggle_cycle_and_validate() {
        let mut app = PhotocraftApp::new(photocraft_engine::Session::new(), crate::Services::default());
        let ctx = egui::Context::default();
        app.run("file.new", json!({"width": 32, "height": 32})).unwrap();

        assert!(app.ui.photokitty_hud.quick_retouch_bar);
        assert_eq!(checked(&app, "view.photokitty.quickRetouchBar"), Some(true));
        invoke(&mut app, &ctx, "view.photokitty.quickRetouchBar", &json!({})).unwrap().unwrap();
        assert!(!app.ui.photokitty_hud.quick_retouch_bar);

        invoke(&mut app, &ctx, "view.photokitty.beforeAfterSplit", &json!({"on": true, "splitPos": 0.25})).unwrap().unwrap();
        assert!(app.ui.photokitty_hud.before_after_split);
        assert!((app.ui.photokitty_hud.split_pos - 0.25).abs() < 1e-4);

        invoke(&mut app, &ctx, "view.photokitty.focusPeaking", &json!({})).unwrap().unwrap();
        assert!(app.ui.photokitty_hud.focus_peaking);

        invoke(&mut app, &ctx, "view.photokitty.clippingWarning", &json!({})).unwrap().unwrap();
        assert!(app.ui.photokitty_hud.clipping_warning);

        invoke(&mut app, &ctx, "view.photokitty.compositionGuide", &json!({})).unwrap().unwrap();
        assert_eq!(app.ui.photokitty_hud.composition_guide, CompositionGuide::RuleOfThirds);
        invoke(&mut app, &ctx, "view.photokitty.compositionGuide", &json!({})).unwrap().unwrap();
        assert_eq!(app.ui.photokitty_hud.composition_guide, CompositionGuide::GoldenRatio);
        assert!(invoke(&mut app, &ctx, "view.photokitty.compositionGuide", &json!({"mode": "invalid"})).unwrap().is_err());

        invoke(&mut app, &ctx, "view.photokitty.magnifierLoupe", &json!({})).unwrap().unwrap();
        assert!(app.ui.photokitty_hud.magnifier_loupe);

        invoke(&mut app, &ctx, "view.photokitty.galleryMatte", &json!({})).unwrap().unwrap();
        assert_eq!(app.ui.photokitty_hud.gallery_matte, GalleryMatte::MuseumWhite);
        assert!(invoke(&mut app, &ctx, "view.photokitty.galleryMatte", &json!({"mode": "invalid"})).unwrap().is_err());
    }
}

