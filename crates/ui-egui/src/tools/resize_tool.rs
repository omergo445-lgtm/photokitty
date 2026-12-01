//! PhotoKitty Interactive 8-Handle Resize Tool (`Tool::Resize`, placed right under Move Tool).
//!
//! Selecting this tool immediately surrounds the active layer (or whole document image) with a
//! crisp `#31a1f3` bounding box and **8 interactive draggable handle buttons** at the 4 corners
//! and 4 edge midpoints (`TL, TM, TR, L, R, BL, BM, BR`). Dragging any handle updates a live
//! preview rectangle with a floating `W × H px` badge; releasing commits cleanly through the
//! engine (`layer.photokitty.resizeRect` in Active Layer mode, auto-unlocking Background layers,
//! or `image.imageSize` in Whole Image mode) so every resize is one undo step.

use egui::{Align2, Color32, CornerRadius, CursorIcon, FontId, Id, Pos2, Rect, Sense, Stroke, StrokeKind, pos2, vec2};
use serde::{Deserialize, Serialize};
use serde_json::json;

use crate::PhotocraftApp;
use crate::canvas::{ToolEvent, ViewXform};
use crate::photokitty_hud::ACCENT_BLUE;
use crate::state::Tool;
use crate::theme::Tokens;

/// Radius in screen points within which a pointer click grabs one of the 8 handle buttons.
const HANDLE_HIT_RADIUS_PT: f32 = 10.5;
/// Visual side length of each interactive handle button (idle, screen points).
const HANDLE_SIZE_PT: f32 = 11.0;
/// Minimum allowed target dimension in document pixels.
const MIN_SIDE_PX: f64 = 4.0;

/// What the Resize Tool resizes when a handle drag commits.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ResizeTarget {
    #[default]
    ActiveLayer,
    WholeImage,
}

/// Resampling quality used when committing a resize drag.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ResizeResample {
    #[default]
    Bicubic,
    Bilinear,
    Nearest,
}

impl ResizeResample {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Bicubic => "bicubic",
            Self::Bilinear => "bilinear",
            Self::Nearest => "nearest",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Bicubic => "Bicubic",
            Self::Bilinear => "Bilinear",
            Self::Nearest => "Nearest",
        }
    }
}

/// The 8 interactive resize handles (4 corners + 4 edge midpoints) plus inside-box move.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ResizeHandle {
    TopLeft,
    TopMiddle,
    TopRight,
    Left,
    Right,
    BottomLeft,
    BottomMiddle,
    BottomRight,
    Move,
}

impl ResizeHandle {
    /// All 8 draggable handle buttons in canonical order.
    pub const ALL_EIGHT: [Self; 8] = [
        Self::TopLeft,
        Self::TopMiddle,
        Self::TopRight,
        Self::Left,
        Self::Right,
        Self::BottomLeft,
        Self::BottomMiddle,
        Self::BottomRight,
    ];

    /// Normalized `(u, v)` position in `[0.0, 1.0]²` on the bounding box.
    pub fn uv(self) -> (f64, f64) {
        match self {
            Self::TopLeft => (0.0, 0.0),
            Self::TopMiddle => (0.5, 0.0),
            Self::TopRight => (1.0, 0.0),
            Self::Left => (0.0, 0.5),
            Self::Right => (1.0, 0.5),
            Self::BottomLeft => (0.0, 1.0),
            Self::BottomMiddle => (0.5, 1.0),
            Self::BottomRight => (1.0, 1.0),
            Self::Move => (0.5, 0.5),
        }
    }

    /// Document-space center of this handle for `[x0, y0, x1, y1]`.
    pub fn doc_pos(self, r: [f64; 4]) -> [f64; 2] {
        let (u, v) = self.uv();
        [r[0] + (r[2] - r[0]) * u, r[1] + (r[3] - r[1]) * v]
    }

    /// Directional resize cursor icon for this handle.
    pub fn cursor(self) -> CursorIcon {
        match self {
            Self::TopLeft | Self::BottomRight => CursorIcon::ResizeNwSe,
            Self::TopRight | Self::BottomLeft => CursorIcon::ResizeNeSw,
            Self::TopMiddle | Self::BottomMiddle => CursorIcon::ResizeVertical,
            Self::Left | Self::Right => CursorIcon::ResizeHorizontal,
            Self::Move => CursorIcon::Move,
        }
    }

    /// Short id salt for per-handle hover animation.
    pub fn key(self) -> &'static str {
        match self {
            Self::TopLeft => "tl",
            Self::TopMiddle => "tm",
            Self::TopRight => "tr",
            Self::Left => "l",
            Self::Right => "r",
            Self::BottomLeft => "bl",
            Self::BottomMiddle => "bm",
            Self::BottomRight => "br",
            Self::Move => "move",
        }
    }
}

/// Active pointer drag state for the Resize Tool (transient, skipped during serialization).
#[derive(Clone, Debug, PartialEq)]
pub struct ResizeDrag {
    pub handle: ResizeHandle,
    pub start_rect: [f64; 4],
    pub current_rect: [f64; 4],
    pub start_doc: [f64; 2],
    pub target: ResizeTarget,
}

/// Serializable state & options for PhotoKitty's interactive 8-handle Resize Tool.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ResizeToolUi {
    pub target: ResizeTarget,
    pub lock_aspect: bool,
    pub resample: ResizeResample,
    #[serde(skip)]
    pub drag: Option<ResizeDrag>,
}

/// Compute the active resize target's bounds `[x0, y0, x1, y1]` in document pixels.
///
/// In `WholeImage` mode, or when the active layer is empty / Background / non-raster, falls back
/// cleanly to the document canvas bounds so the 8 handles are always visible and draggable.
pub fn target_bounds(app: &PhotocraftApp) -> Option<[f64; 4]> {
    let st = app.session.active()?;
    let doc_w = f64::from(st.doc.size.width);
    let doc_h = f64::from(st.doc.size.height);
    if doc_w < 1.0 || doc_h < 1.0 {
        return None;
    }
    if app.ui.resize_tool.target == ResizeTarget::WholeImage {
        return Some([0.0, 0.0, doc_w, doc_h]);
    }
    if let Some(id) = st.active_layer
        && let Some(layer) = st.doc.layer(id)
        && let photocraft_doc::LayerContent::Raster(surf) = &layer.content
    {
        let cb = photocraft_compose::bounds::content_bounds(surf);
        if !cb.is_empty() {
            return Some([f64::from(cb.x0), f64::from(cb.y0), f64::from(cb.x1), f64::from(cb.y1)]);
        }
    }
    Some([0.0, 0.0, doc_w, doc_h])
}

/// Compute the updated `[x0, y0, x1, y1]` rectangle when dragging `handle` from `start_doc` to `cur_doc`.
///
/// - `keep_aspect`: preserves the original width/height ratio (from `Shift` or Options Bar lock).
/// - `from_center`: scales symmetrically around the original box center (from `Alt`).
pub fn compute_resized_rect(
    start: [f64; 4],
    handle: ResizeHandle,
    start_doc: [f64; 2],
    cur_doc: [f64; 2],
    keep_aspect: bool,
    from_center: bool,
) -> [f64; 4] {
    let dx = cur_doc[0] - start_doc[0];
    let dy = cur_doc[1] - start_doc[1];
    if handle == ResizeHandle::Move {
        return [start[0] + dx, start[1] + dy, start[2] + dx, start[3] + dy];
    }

    let orig_w = (start[2] - start[0]).max(MIN_SIDE_PX);
    let orig_h = (start[3] - start[1]).max(MIN_SIDE_PX);
    let aspect = orig_w / orig_h;
    let cx = 0.5 * (start[0] + start[2]);
    let cy = 0.5 * (start[1] + start[3]);

    let [mut x0, mut y0, mut x1, mut y1] = start;
    let moves_left = matches!(handle, ResizeHandle::TopLeft | ResizeHandle::Left | ResizeHandle::BottomLeft);
    let moves_right = matches!(handle, ResizeHandle::TopRight | ResizeHandle::Right | ResizeHandle::BottomRight);
    let moves_top = matches!(handle, ResizeHandle::TopLeft | ResizeHandle::TopMiddle | ResizeHandle::TopRight);
    let moves_bottom = matches!(handle, ResizeHandle::BottomLeft | ResizeHandle::BottomMiddle | ResizeHandle::BottomRight);

    if moves_left {
        x0 += dx;
        if from_center {
            x1 -= dx;
        }
    } else if moves_right {
        x1 += dx;
        if from_center {
            x0 -= dx;
        }
    }

    if moves_top {
        y0 += dy;
        if from_center {
            y1 -= dy;
        }
    } else if moves_bottom {
        y1 += dy;
        if from_center {
            y0 -= dy;
        }
    }

    // Clamp to minimum size without flipping edges across each other
    if x1 - x0 < MIN_SIDE_PX {
        if moves_left && !from_center {
            x0 = x1 - MIN_SIDE_PX;
        } else if moves_right && !from_center {
            x1 = x0 + MIN_SIDE_PX;
        } else {
            x0 = cx - MIN_SIDE_PX * 0.5;
            x1 = cx + MIN_SIDE_PX * 0.5;
        }
    }
    if y1 - y0 < MIN_SIDE_PX {
        if moves_top && !from_center {
            y0 = y1 - MIN_SIDE_PX;
        } else if moves_bottom && !from_center {
            y1 = y0 + MIN_SIDE_PX;
        } else {
            y0 = cy - MIN_SIDE_PX * 0.5;
            y1 = cy + MIN_SIDE_PX * 0.5;
        }
    }

    if keep_aspect {
        let mut w = (x1 - x0).max(MIN_SIDE_PX);
        let mut h = (y1 - y0).max(MIN_SIDE_PX);
        let horizontal_only = matches!(handle, ResizeHandle::Left | ResizeHandle::Right);
        let vertical_only = matches!(handle, ResizeHandle::TopMiddle | ResizeHandle::BottomMiddle);

        if horizontal_only {
            h = (w / aspect).max(MIN_SIDE_PX);
            y0 = cy - h * 0.5;
            y1 = cy + h * 0.5;
        } else if vertical_only {
            w = (h * aspect).max(MIN_SIDE_PX);
            x0 = cx - w * 0.5;
            x1 = cx + w * 0.5;
        } else {
            // Corner handle: match the dominant scale axis
            let sx = w / orig_w;
            let sy = h / orig_h;
            if (sx - 1.0).abs() >= (sy - 1.0).abs() {
                h = (w / aspect).max(MIN_SIDE_PX);
            } else {
                w = (h * aspect).max(MIN_SIDE_PX);
            }
            if from_center {
                x0 = cx - w * 0.5;
                x1 = cx + w * 0.5;
                y0 = cy - h * 0.5;
                y1 = cy + h * 0.5;
            } else {
                if moves_left {
                    x0 = x1 - w;
                } else {
                    x1 = x0 + w;
                }
                if moves_top {
                    y0 = y1 - h;
                } else {
                    y1 = y0 + h;
                }
            }
        }
    }

    [x0, y0, x1, y1]
}

/// Hit-test the 8 resize handle buttons (and interior move zone) in document coordinates.
fn hit_test_doc(r: [f64; 4], doc_pt: [f64; 2], zoom: f32, allow_move: bool) -> Option<ResizeHandle> {
    let hit_doc = f64::from(HANDLE_HIT_RADIUS_PT / zoom.max(0.05));
    let hit_sq = hit_doc * hit_doc;
    let mut best: Option<(ResizeHandle, f64)> = None;
    for h in ResizeHandle::ALL_EIGHT {
        let p = h.doc_pos(r);
        let d2 = (doc_pt[0] - p[0]).powi(2) + (doc_pt[1] - p[1]).powi(2);
        if d2 <= hit_sq && best.is_none_or(|(_, b)| d2 < b) {
            best = Some((h, d2));
        }
    }
    if let Some((h, _)) = best {
        return Some(h);
    }
    if allow_move && doc_pt[0] >= r[0] && doc_pt[0] <= r[2] && doc_pt[1] >= r[1] && doc_pt[1] <= r[3] {
        return Some(ResizeHandle::Move);
    }
    None
}

/// Current zoom of the active document view (defaults to 1.0).
fn active_zoom(app: &PhotocraftApp) -> f32 {
    app.session
        .active_index()
        .and_then(|i| app.ui.views.get(i))
        .map_or(1.0, |v| v.zoom.max(0.05))
}

/// Cursor icon when hovering the 8 handle buttons or bounding box in `Tool::Resize`.
pub fn cursor(app: &PhotocraftApp, xf: &ViewXform, doc_pt: [f64; 2]) -> Option<CursorIcon> {
    if app.ui.tool != Tool::Resize {
        return None;
    }
    if let Some(drag) = &app.ui.resize_tool.drag {
        return Some(drag.handle.cursor());
    }
    let rect = target_bounds(app)?;
    let allow_move = app.ui.resize_tool.target == ResizeTarget::ActiveLayer;
    hit_test_doc(rect, doc_pt, xf.zoom, allow_move).map(ResizeHandle::cursor)
}

/// Handle canvas pointer events when `Tool::Resize` is active.
/// Returns `true` when the Resize Tool consumed the event.
pub fn pointer(app: &mut PhotocraftApp, ev: ToolEvent, mods: egui::Modifiers) -> bool {
    if app.ui.tool != Tool::Resize {
        app.ui.resize_tool.drag = None;
        return false;
    }
    match ev {
        ToolEvent::Down { x, y, .. } => {
            let Some(rect) = target_bounds(app) else { return false };
            let zoom = active_zoom(app);
            let allow_move = app.ui.resize_tool.target == ResizeTarget::ActiveLayer;
            let Some(handle) = hit_test_doc(rect, [x, y], zoom, allow_move) else {
                return false;
            };
            app.ui.resize_tool.drag = Some(ResizeDrag {
                handle,
                start_rect: rect,
                current_rect: rect,
                start_doc: [x, y],
                target: app.ui.resize_tool.target,
            });
            true
        }
        ToolEvent::Move { x, y, .. } => {
            let keep_aspect = app.ui.resize_tool.lock_aspect ^ mods.shift;
            let from_center = mods.alt;
            let Some(drag) = &mut app.ui.resize_tool.drag else {
                return false;
            };
            drag.current_rect = compute_resized_rect(drag.start_rect, drag.handle, drag.start_doc, [x, y], keep_aspect, from_center);
            true
        }
        ToolEvent::Up { x, y, .. } => {
            let keep_aspect = app.ui.resize_tool.lock_aspect ^ mods.shift;
            let from_center = mods.alt;
            let Some(mut drag) = app.ui.resize_tool.drag.take() else {
                return false;
            };
            drag.current_rect = compute_resized_rect(drag.start_rect, drag.handle, drag.start_doc, [x, y], keep_aspect, from_center);
            commit_drag(app, &drag);
            true
        }
    }
}

/// Cancel an in-progress resize drag (e.g. on Escape or tool switch).
pub fn cancel(app: &mut PhotocraftApp) {
    app.ui.resize_tool.drag = None;
}

fn commit_drag(app: &mut PhotocraftApp, drag: &ResizeDrag) {
    let r = drag.current_rect;
    let s = drag.start_rect;
    // Ignore tiny clicks with zero movement
    if (r[0] - s[0]).abs() < 0.5 && (r[1] - s[1]).abs() < 0.5 && (r[2] - s[2]).abs() < 0.5 && (r[3] - s[3]).abs() < 0.5 {
        return;
    }
    let x0 = r[0].round() as i32;
    let y0 = r[1].round() as i32;
    let x1 = (r[2].round() as i32).max(x0 + 4);
    let y1 = (r[3].round() as i32).max(y0 + 4);
    let resample = app.ui.resize_tool.resample.as_str();

    let result = match drag.target {
        ResizeTarget::ActiveLayer => app.run(
            photocraft_engine::photokitty_helpers_cmds::RESIZE_RECT,
            json!({
                "x0": x0,
                "y0": y0,
                "x1": x1,
                "y1": y1,
                "resample": resample,
                "unlockBackground": true,
            }),
        ),
        ResizeTarget::WholeImage => {
            let w = (x1 - x0).max(4) as u32;
            let h = (y1 - y0).max(4) as u32;
            app.run("image.imageSize", json!({ "width": w, "height": h, "resample": resample }))
        }
    };
    if let Err(e) = result {
        app.ui.status = e;
        app.ui.status_error = true;
    }
}

/// Paint the interactive `#31a1f3` bounding box, **8 draggable handle buttons**, and live `W × H`
/// readout pill over the canvas whenever `Tool::Resize` is selected.
pub fn draw_overlay(app: &PhotocraftApp, painter: &egui::Painter, xf: &ViewXform, hover_pos: Option<Pos2>) {
    if app.ui.tool != Tool::Resize {
        return;
    }
    let rect = match &app.ui.resize_tool.drag {
        Some(d) => d.current_rect,
        None => match target_bounds(app) {
            Some(r) => r,
            None => return,
        },
    };

    let tl = xf.to_screen(rect[0] as f32, rect[1] as f32);
    let tr = xf.to_screen(rect[2] as f32, rect[1] as f32);
    let br = xf.to_screen(rect[2] as f32, rect[3] as f32);
    let bl = xf.to_screen(rect[0] as f32, rect[3] as f32);
    let quad = vec![tl, tr, br, bl];

    // Subtle dimmed outer contrast halo + crisp PhotoKitty electric blue frame
    painter.add(egui::Shape::closed_line(quad.clone(), Stroke::new(3.0, Color32::from_black_alpha(110))));
    painter.add(egui::Shape::closed_line(quad, Stroke::new(1.6, ACCENT_BLUE)));

    // Subtle interior thirds grid while actively dragging
    if app.ui.resize_tool.drag.is_some() {
        let grid_col = Color32::from_rgba_unmultiplied(0x31, 0xA1, 0xF3, 95);
        for k in [1.0 / 3.0, 2.0 / 3.0] {
            let lx = rect[0] + (rect[2] - rect[0]) * k;
            let ly = rect[1] + (rect[3] - rect[1]) * k;
            painter.line_segment(
                [xf.to_screen(lx as f32, rect[1] as f32), xf.to_screen(lx as f32, rect[3] as f32)],
                Stroke::new(1.0, grid_col),
            );
            painter.line_segment(
                [xf.to_screen(rect[0] as f32, ly as f32), xf.to_screen(rect[2] as f32, ly as f32)],
                Stroke::new(1.0, grid_col),
            );
        }
    }

    // Draw all 8 interactive handle buttons with smooth hover/active scaling
    let ctx = painter.ctx();
    let active_handle = app.ui.resize_tool.drag.as_ref().map(|d| d.handle);
    for handle in ResizeHandle::ALL_EIGHT {
        let dp = handle.doc_pos(rect);
        let sp = xf.to_screen(dp[0] as f32, dp[1] as f32);
        let hovered = hover_pos.is_some_and(|hp| hp.distance(sp) <= HANDLE_HIT_RADIUS_PT);
        let active = active_handle == Some(handle);
        let anim_id = Id::unique(("pk-resize-handle", handle.key()));
        let boost = ctx.animate_bool_with_time(anim_id, hovered || active, 0.12);
        let side = HANDLE_SIZE_PT + boost * 3.0;
        let btn_rect = Rect::from_center_size(sp, vec2(side, side));

        // Soft drop shadow
        painter.rect_filled(btn_rect.translate(vec2(0.0, 1.2)), CornerRadius::same(3), Color32::from_black_alpha(120));
        // Solid PhotoKitty blue button fill (brighter white fill when actively dragged)
        let fill = if active { Color32::WHITE } else { ACCENT_BLUE };
        let border = if active { ACCENT_BLUE } else { Color32::WHITE };
        painter.rect_filled(btn_rect, CornerRadius::same(3), fill);
        painter.rect_stroke(btn_rect, CornerRadius::same(3), Stroke::new(1.5, border), StrokeKind::Inside);
    }

    // Floating live dimensions badge (`W × H px`) below the bottom-middle handle
    let w_px = (rect[2] - rect[0]).round().max(1.0) as i32;
    let h_px = (rect[3] - rect[1]).round().max(1.0) as i32;
    let mode_tag = match app.ui.resize_tool.target {
        ResizeTarget::ActiveLayer => "Layer",
        ResizeTarget::WholeImage => "Image",
    };
    let label = format!("{mode_tag}: {w_px} × {h_px} px");
    let font = FontId::monospace(11.0);
    let galley = painter.layout_no_wrap(label.clone(), font.clone(), Color32::WHITE);
    let bm = xf.to_screen(((rect[0] + rect[2]) * 0.5) as f32, rect[3] as f32);
    let pill_size = galley.size() + vec2(14.0, 7.0);
    let pill_center = pos2(bm.x, bm.y + 22.0);
    let pill_rect = Rect::from_center_size(pill_center, pill_size);

    painter.rect_filled(pill_rect, CornerRadius::same(8), Color32::from_rgba_unmultiplied(16, 20, 26, 225));
    painter.rect_stroke(pill_rect, CornerRadius::same(8), Stroke::new(1.0, ACCENT_BLUE), StrokeKind::Inside);
    painter.text(pill_rect.center(), Align2::CENTER_CENTER, label, font, Color32::WHITE);
}

/// Options Bar controls for the Resize Tool (`Target`, `Lock Aspect`, `Resample`, `W × H`, `Fit Canvas`).
pub fn options_bar(app: &mut PhotocraftApp, ui: &mut egui::Ui, tool: Tool) -> bool {
    if tool != Tool::Resize {
        return false;
    }
    let t = Tokens::get(ui.ctx());
    ui.spacing_mut().item_spacing.x = 6.0;

    ui.label(egui::RichText::new("Target:").size(11.5).color(t.text_faint));
    let layer_sel = app.ui.resize_tool.target == ResizeTarget::ActiveLayer;
    if ui.selectable_label(layer_sel, "Active Layer").clicked() {
        app.ui.resize_tool.target = ResizeTarget::ActiveLayer;
        app.ui.resize_tool.drag = None;
    }
    let img_sel = app.ui.resize_tool.target == ResizeTarget::WholeImage;
    if ui.selectable_label(img_sel, "Whole Image").clicked() {
        app.ui.resize_tool.target = ResizeTarget::WholeImage;
        app.ui.resize_tool.drag = None;
    }

    crate::widgets::vline(ui, 18.0);

    ui.checkbox(&mut app.ui.resize_tool.lock_aspect, "Lock Aspect")
        .on_hover_text("Keep width/height proportions while dragging any of the 8 handles (Shift toggles temporarily)");

    crate::widgets::vline(ui, 18.0);

    ui.label(egui::RichText::new("Resample:").size(11.5).color(t.text_faint));
    craft_ui::ComboBox::from_id_salt("pk-resize-resample")
        .selected_text(app.ui.resize_tool.resample.label())
        .width(78.0)
        .show_ui(ui, |ui| {
            for mode in [ResizeResample::Bicubic, ResizeResample::Bilinear, ResizeResample::Nearest] {
                ui.selectable_value(&mut app.ui.resize_tool.resample, mode, mode.label());
            }
        });

    crate::widgets::vline(ui, 18.0);

    let live_rect = app.ui.resize_tool.drag.as_ref().map(|d| d.current_rect).or_else(|| target_bounds(app));
    if let Some(r) = live_rect {
        let w = (r[2] - r[0]).round().max(1.0) as i32;
        let h = (r[3] - r[1]).round().max(1.0) as i32;
        ui.label(egui::RichText::new(format!("{w} × {h} px")).monospace().size(11.5).color(ACCENT_BLUE));
    }

    let fit_clicked = ui.button("Fit Canvas").on_hover_text("Resize active layer to fill the canvas bounds").clicked();
    if fit_clicked
        && let Some(st) = app.session.active()
    {
        let w = st.doc.size.width as i32;
        let h = st.doc.size.height as i32;
        let resample = app.ui.resize_tool.resample.as_str();
        if let Err(e) = app.run(
            photocraft_engine::photokitty_helpers_cmds::RESIZE_RECT,
            json!({ "x0": 0, "y0": 0, "x1": w, "y1": h, "resample": resample, "unlockBackground": true }),
        ) {
            app.ui.status = e;
            app.ui.status_error = true;
        }
    }

    let _ = ui.allocate_exact_size(vec2(0.0, 0.0), Sense::hover());
    ui.label(egui::RichText::new("Drag any of the 8 blue handles · Shift: Aspect · Alt: From Center").size(11.0).color(t.text_faint));
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn eight_handles_sit_at_corners_and_edge_midpoints() {
        let r = [10.0, 20.0, 110.0, 70.0];
        assert_eq!(ResizeHandle::ALL_EIGHT.len(), 8);
        assert_eq!(ResizeHandle::TopLeft.doc_pos(r), [10.0, 20.0]);
        assert_eq!(ResizeHandle::TopMiddle.doc_pos(r), [60.0, 20.0]);
        assert_eq!(ResizeHandle::TopRight.doc_pos(r), [110.0, 20.0]);
        assert_eq!(ResizeHandle::Left.doc_pos(r), [10.0, 45.0]);
        assert_eq!(ResizeHandle::Right.doc_pos(r), [110.0, 45.0]);
        assert_eq!(ResizeHandle::BottomLeft.doc_pos(r), [10.0, 70.0]);
        assert_eq!(ResizeHandle::BottomMiddle.doc_pos(r), [60.0, 70.0]);
        assert_eq!(ResizeHandle::BottomRight.doc_pos(r), [110.0, 70.0]);
    }

    #[test]
    fn dragging_each_handle_updates_bounds_and_clamps_minimum_size() {
        let start = [0.0, 0.0, 100.0, 50.0];
        let br = compute_resized_rect(start, ResizeHandle::BottomRight, [100.0, 50.0], [140.0, 80.0], false, false);
        assert_eq!(br, [0.0, 0.0, 140.0, 80.0]);

        let tm = compute_resized_rect(start, ResizeHandle::TopMiddle, [50.0, 0.0], [50.0, 15.0], false, false);
        assert_eq!(tm, [0.0, 15.0, 100.0, 50.0]);

        let collapsed = compute_resized_rect(start, ResizeHandle::Left, [0.0, 25.0], [500.0, 25.0], false, false);
        assert!((collapsed[2] - collapsed[0]) >= MIN_SIDE_PX);

        let moved = compute_resized_rect(start, ResizeHandle::Move, [50.0, 25.0], [70.0, 35.0], false, false);
        assert_eq!(moved, [20.0, 10.0, 120.0, 60.0]);
    }

    #[test]
    fn aspect_lock_preserves_ratio_and_alt_scales_from_center() {
        let start = [0.0, 0.0, 100.0, 50.0]; // 2:1 aspect
        let locked = compute_resized_rect(start, ResizeHandle::BottomRight, [100.0, 50.0], [200.0, 60.0], true, false);
        let w = locked[2] - locked[0];
        let h = locked[3] - locked[1];
        assert!(((w / h) - 2.0).abs() < 1e-4, "expected 2:1 ratio, got {w}x{h}");

        let centered = compute_resized_rect(start, ResizeHandle::Right, [100.0, 25.0], [120.0, 25.0], false, true);
        assert_eq!(centered, [-20.0, 0.0, 120.0, 50.0]);
    }
}
