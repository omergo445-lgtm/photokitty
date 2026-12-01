//! `#31a1f3` canvas handle overlays, hover animations, and floating readout pills for
//! the 30 interactive PhotoKitty gizmo tools.

use egui::{Align2, Color32, CornerRadius, FontId, Id, Pos2, Rect, Shape, Stroke, StrokeKind, pos2, vec2};

use super::{GizmoKind, command_id_for, gizmo_kind, preview_geometry, uses_span_handle};
use crate::PhotocraftApp;
use crate::canvas::ViewXform;
use crate::photokitty_hud::ACCENT_BLUE;
use crate::resize_tool::ResizeHandle;
use crate::state::Tool;

const HANDLE_HIT_RADIUS_PT: f32 = 11.0;
const HANDLE_SIZE_PT: f32 = 11.0;

fn paint_handle_btn(painter: &egui::Painter, sp: Pos2, hover_pos: Option<Pos2>, active: bool, key: (&str, usize)) {
    let hovered = hover_pos.is_some_and(|hp| hp.distance(sp) <= HANDLE_HIT_RADIUS_PT);
    let anim_id = Id::unique(("pk-gizmo-handle", key.0, key.1));
    let boost = painter.ctx().animate_bool_with_time(anim_id, hovered || active, 0.12);
    let side = HANDLE_SIZE_PT + boost * 3.0;
    let btn_rect = Rect::from_center_size(sp, vec2(side, side));

    painter.rect_filled(btn_rect.translate(vec2(0.0, 1.2)), CornerRadius::same(3), Color32::from_black_alpha(120));
    let fill = if active { Color32::WHITE } else { ACCENT_BLUE };
    let border = if active { ACCENT_BLUE } else { Color32::WHITE };
    painter.rect_filled(btn_rect, CornerRadius::same(3), fill);
    painter.rect_stroke(btn_rect, CornerRadius::same(3), Stroke::new(1.5, border), StrokeKind::Inside);
}

fn paint_pill(painter: &egui::Painter, anchor: Pos2, label: &str) {
    let font = FontId::monospace(11.0);
    let galley = painter.layout_no_wrap(label.to_string(), font.clone(), Color32::WHITE);
    let pill_size = galley.size() + vec2(14.0, 7.0);
    let pill_rect = Rect::from_center_size(pos2(anchor.x, anchor.y + 22.0), pill_size);
    painter.rect_filled(pill_rect, CornerRadius::same(8), Color32::from_rgba_unmultiplied(16, 20, 26, 225));
    painter.rect_stroke(pill_rect, CornerRadius::same(8), Stroke::new(1.0, ACCENT_BLUE), StrokeKind::Inside);
    painter.text(pill_rect.center(), Align2::CENTER_CENTER, label, font, Color32::WHITE);
}

fn draw_box_overlay(app: &PhotocraftApp, painter: &egui::Painter, xf: &ViewXform, hover_pos: Option<Pos2>, r: [f64; 4], tool: Tool) {
    let quad = vec![
        xf.to_screen(r[0] as f32, r[1] as f32),
        xf.to_screen(r[2] as f32, r[1] as f32),
        xf.to_screen(r[2] as f32, r[3] as f32),
        xf.to_screen(r[0] as f32, r[3] as f32),
    ];
    painter.add(Shape::closed_line(quad.clone(), Stroke::new(3.0, Color32::from_black_alpha(110))));
    painter.add(Shape::closed_line(quad, Stroke::new(1.6, ACCENT_BLUE)));

    if matches!(tool, Tool::RadialBokeh | Tool::ExposureZone) {
        let mut ellipse = Vec::with_capacity(48);
        let (cx, cy) = (0.5 * (r[0] + r[2]), 0.5 * (r[1] + r[3]));
        let (rx, ry) = (0.5 * (r[2] - r[0]), 0.5 * (r[3] - r[1]));
        for i in 0..48 {
            let a = (i as f32 / 48.0) * std::f32::consts::TAU;
            ellipse.push(xf.to_screen(cx as f32 + rx as f32 * a.cos(), cy as f32 + ry as f32 * a.sin()));
        }
        painter.add(Shape::closed_line(ellipse, Stroke::new(1.2, ACCENT_BLUE.gamma_multiply(0.85))));
    }

    let dragging = app.ui.pk_tools.drag.as_ref().map(|d| d.handle);
    for (idx, h) in ResizeHandle::ALL_EIGHT.iter().enumerate() {
        let dp = h.doc_pos(r);
        let sp = xf.to_screen(dp[0] as f32, dp[1] as f32);
        let active = dragging == Some(super::GizmoHandle::Box(*h));
        paint_handle_btn(painter, sp, hover_pos, active, ("box", idx));
    }

    let w_px = (r[2] - r[0]).round().max(1.0) as i32;
    let h_px = (r[3] - r[1]).round().max(1.0) as i32;
    let short_name = tool.label().trim_end_matches(" Tool");
    paint_pill(
        painter,
        xf.to_screen((0.5 * (r[0] + r[2])) as f32, r[3] as f32),
        &format!("{short_name}: {w_px} × {h_px} px"),
    );
}

fn draw_quad_overlay(app: &PhotocraftApp, painter: &egui::Painter, xf: &ViewXform, hover_pos: Option<Pos2>, q: [[f64; 2]; 4]) {
    let pts: Vec<Pos2> = q.iter().map(|p| xf.to_screen(p[0] as f32, p[1] as f32)).collect();
    painter.add(Shape::closed_line(pts.clone(), Stroke::new(3.0, Color32::from_black_alpha(110))));
    painter.add(Shape::closed_line(pts.clone(), Stroke::new(1.6, ACCENT_BLUE)));
    let dragging = app.ui.pk_tools.drag.as_ref().map(|d| d.handle);
    for (idx, sp) in pts.iter().enumerate() {
        paint_handle_btn(painter, *sp, hover_pos, dragging == Some(super::GizmoHandle::QuadCorner(idx)), ("quad", idx));
    }
    paint_pill(painter, pos2(0.5 * (pts[2].x + pts[3].x), pts[2].y.max(pts[3].y)), "Corner Pin: 4-Point Perspective");
}

fn draw_line_overlay(app: &PhotocraftApp, painter: &egui::Painter, xf: &ViewXform, hover_pos: Option<Pos2>, l: [[f64; 2]; 3], tool: Tool) {
    let p0 = xf.to_screen(l[0][0] as f32, l[0][1] as f32);
    let p1 = xf.to_screen(l[1][0] as f32, l[1][1] as f32);
    let ps = xf.to_screen(l[2][0] as f32, l[2][1] as f32);

    painter.line_segment([p0, p1], Stroke::new(3.0, Color32::from_black_alpha(110)));
    painter.line_segment([p0, p1], Stroke::new(1.8, ACCENT_BLUE));

    if matches!(tool, Tool::TiltShiftBand | Tool::SkyGradFilter) {
        let half = super::perp_dist(l[0], l[1], l[2]);
        let dx = l[1][0] - l[0][0];
        let dy = l[1][1] - l[0][1];
        let len = dx.hypot(dy).max(1.0);
        let (nx, ny) = (-dy / len * half, dx / len * half);
        for sign in [-1.0, 1.0] {
            let a = xf.to_screen((l[0][0] + nx * sign) as f32, (l[0][1] + ny * sign) as f32);
            let b = xf.to_screen((l[1][0] + nx * sign) as f32, (l[1][1] + ny * sign) as f32);
            painter.line_segment([a, b], Stroke::new(1.1, ACCENT_BLUE.gamma_multiply(0.75)));
        }
    } else if matches!(tool, Tool::MagnifierCallout | Tool::SpotZapper) {
        let rad = if tool == Tool::SpotZapper {
            (l[2][0] - l[0][0]).hypot(l[2][1] - l[0][1]) as f32 * xf.zoom
        } else {
            (l[2][0] - l[1][0]).hypot(l[2][1] - l[1][1]) as f32 * xf.zoom
        };
        let center = if tool == Tool::SpotZapper { p0 } else { p1 };
        painter.circle_stroke(center, rad.max(4.0), Stroke::new(1.5, ACCENT_BLUE));
    }

    let dragging = app.ui.pk_tools.drag.as_ref().map(|d| d.handle);
    paint_handle_btn(painter, p0, hover_pos, dragging == Some(super::GizmoHandle::LineStart), ("line", 0));
    paint_handle_btn(painter, p1, hover_pos, dragging == Some(super::GizmoHandle::LineEnd), ("line", 1));
    if uses_span_handle(tool) {
        paint_handle_btn(painter, ps, hover_pos, dragging == Some(super::GizmoHandle::LineSpan), ("line", 2));
    }

    let mid = pos2(0.5 * (p0.x + p1.x), p0.y.max(p1.y));
    let dx = (l[1][0] - l[0][0]).round() as i32;
    let dy = (l[1][1] - l[0][1]).round() as i32;
    let ang = (l[1][1] - l[0][1]).atan2(l[1][0] - l[0][0]).to_degrees();
    let short_name = tool.label().trim_end_matches(" Tool");
    let label = if tool == Tool::StepRepeat {
        format!("{short_name}: dx={dx}, dy={dy} ({}×)", app.ui.pk_tools.count)
    } else {
        format!("{short_name}: {ang:.1}° ({} px)", (f64::from(dx)).hypot(f64::from(dy)).round() as i32)
    };
    paint_pill(painter, mid, &label);
}

fn draw_pin_overlay(app: &PhotocraftApp, painter: &egui::Painter, xf: &ViewXform, hover_pos: Option<Pos2>, pin: ([f64; 2], [f64; 2]), tool: Tool) {
    let sc = xf.to_screen(pin.0[0] as f32, pin.0[1] as f32);
    let so = xf.to_screen(pin.1[0] as f32, pin.1[1] as f32);
    let rad_px = (pin.1[0] - pin.0[0]).hypot(pin.1[1] - pin.0[1]);
    let rad_scr = (rad_px as f32 * xf.zoom).max(6.0);

    if matches!(tool, Tool::DropShadowPin | Tool::SeamlessOffset) {
        painter.line_segment([sc, so], Stroke::new(1.8, ACCENT_BLUE));
    } else {
        painter.circle_stroke(sc, rad_scr, Stroke::new(2.6, Color32::from_black_alpha(105)));
        painter.circle_stroke(sc, rad_scr, Stroke::new(1.6, ACCENT_BLUE));
        painter.line_segment([sc, so], Stroke::new(1.2, ACCENT_BLUE.gamma_multiply(0.85)));
    }

    let dragging = app.ui.pk_tools.drag.as_ref().map(|d| d.handle);
    paint_handle_btn(painter, sc, hover_pos, dragging == Some(super::GizmoHandle::PinCenter), ("pin", 0));
    paint_handle_btn(painter, so, hover_pos, dragging == Some(super::GizmoHandle::PinOuter), ("pin", 1));

    let short_name = tool.label().trim_end_matches(" Tool");
    let ang = (pin.1[1] - pin.0[1]).atan2(pin.1[0] - pin.0[0]).to_degrees();
    let label = match tool {
        Tool::RotateRing => format!("{short_name}: {ang:.1}°"),
        Tool::StepBadge => format!("{short_name}: #{} (R={:.0} px)", app.ui.pk_tools.step_number, rad_px),
        Tool::DropShadowPin | Tool::SeamlessOffset => {
            format!("{short_name}: ({:.0}, {:.0})", pin.1[0] - pin.0[0], pin.1[1] - pin.0[1])
        }
        _ => format!("{short_name}: R={:.0} px", rad_px),
    };
    paint_pill(painter, pos2(sc.x, sc.y + rad_scr), &label);
}

pub fn draw_overlay(app: &PhotocraftApp, painter: &egui::Painter, xf: &ViewXform, hover_pos: Option<Pos2>) {
    let tool = app.ui.tool;
    if command_id_for(tool).is_none() {
        return;
    }
    let Some(kind) = gizmo_kind(tool) else { return };
    let Some((b, q, l, p)) = preview_geometry(app, tool) else { return };
    match kind {
        GizmoKind::EightHandleBox => draw_box_overlay(app, painter, xf, hover_pos, b, tool),
        GizmoKind::FourCornerQuad => draw_quad_overlay(app, painter, xf, hover_pos, q),
        GizmoKind::TwoPointLine => draw_line_overlay(app, painter, xf, hover_pos, l, tool),
        GizmoKind::CenterRadiusPin => draw_pin_overlay(app, painter, xf, hover_pos, p, tool),
    }
}
