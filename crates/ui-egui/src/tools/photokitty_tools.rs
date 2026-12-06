//! PhotoKitty 30 Interactive Canvas Handle Tools (Tools 71–100).
//!
//! Each tool renders live `#31a1f3` handle buttons on the canvas using 4 clean gizmo archetypes
//! (`EightHandleBox`, `FourCornerQuad`, `TwoPointLine`, `CenterRadiusPin`) and commits immediately
//! on handle release through `photocraft_engine::photokitty_gizmo_cmds`.

mod options;
mod render;

use egui::{CursorIcon, Pos2};
use photocraft_engine::photokitty_gizmo_cmds as cmds;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::PhotocraftApp;
use crate::canvas::{ToolEvent, ViewXform};
use crate::resize_tool::{ResizeHandle, compute_resized_rect};
use crate::state::Tool;

const HANDLE_HIT_RADIUS_PT: f32 = 11.0;
const MIN_BOX_SIDE_PX: f64 = 4.0;

/// Visual & interaction archetype for the 30 interactive PhotoKitty handle tools.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GizmoKind {
    EightHandleBox,
    FourCornerQuad,
    TwoPointLine,
    CenterRadiusPin,
}

/// Specific handle button being dragged on a PhotoKitty tool gizmo.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GizmoHandle {
    Box(ResizeHandle),
    QuadCorner(usize),
    QuadMove,
    LineStart,
    LineEnd,
    LineSpan,
    LineMid,
    PinCenter,
    PinOuter,
}

impl GizmoHandle {
    pub fn cursor(self) -> CursorIcon {
        match self {
            Self::Box(h) => h.cursor(),
            Self::QuadCorner(_) | Self::PinOuter | Self::LineSpan => CursorIcon::Crosshair,
            Self::LineStart | Self::LineEnd => CursorIcon::Grab,
            Self::QuadMove | Self::LineMid | Self::PinCenter => CursorIcon::Move,
        }
    }
}

/// Transient pointer drag session (skipped in serde).
#[derive(Clone, Debug, PartialEq)]
pub struct GizmoDrag {
    pub handle: GizmoHandle,
    pub start_doc: [f64; 2],
    pub moved: bool,
    pub start_box: [f64; 4],
    pub start_quad: [[f64; 2]; 4],
    pub start_line: [[f64; 2]; 3],
    pub start_pin: ([f64; 2], [f64; 2]),
}

/// Serializable state & Options Bar settings for the 30 PhotoKitty handle tools.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct PhotoKittyToolsUi {
    pub box_rect: Option<[f64; 4]>,
    pub quad: Option<[[f64; 2]; 4]>,
    pub line: Option<[[f64; 2]; 3]>,
    pub pin: Option<([f64; 2], [f64; 2])>,
    pub strength: f32,
    pub radius_or_blur: f32,
    pub count: i32,
    pub step_number: i32,
    pub auto_increment: bool,
    pub invert: bool,
    pub alt_mode: u8,
    pub caption_text: String,
    pub accent_hex: String,
    #[serde(skip)]
    pub drag: Option<GizmoDrag>,
    #[serde(skip)]
    pub last_tool: Option<Tool>,
    #[serde(skip)]
    pub last_doc: Option<u64>,
}

impl Default for PhotoKittyToolsUi {
    fn default() -> Self {
        Self {
            box_rect: None,
            quad: None,
            line: None,
            pin: None,
            strength: 65.0,
            radius_or_blur: 12.0,
            count: 3,
            step_number: 1,
            auto_increment: true,
            invert: false,
            alt_mode: 0,
            caption_text: "PhotoKitty Studio".to_string(),
            accent_hex: "#31A1F3".to_string(),
            drag: None,
            last_tool: None,
            last_doc: None,
        }
    }
}

impl PhotoKittyToolsUi {
    /// Reset geometry and options for `tool` (or everything if called from Reset Tool).
    pub fn reset_for(&mut self, tool: Tool) {
        self.drag = None;
        self.box_rect = None;
        self.quad = None;
        self.line = None;
        self.pin = None;
        self.last_tool = None;
        self.alt_mode = 0;
        self.invert = false;
        self.strength = default_strength(tool);
        self.radius_or_blur = default_radius(tool);
        self.count = 3;
        if tool == Tool::StepBadge {
            self.step_number = 1;
        }
    }
}

pub fn default_strength(tool: Tool) -> f32 {
    match tool {
        Tool::SkyGradFilter => -45.0,
        Tool::ExposureZone => 35.0,
        Tool::SkewShear => 15.0,
        Tool::MagnifierCallout => 2.5,
        Tool::CalloutArrow => 0.0,
        _ => 65.0,
    }
}

pub fn default_radius(tool: Tool) -> f32 {
    match tool {
        Tool::CornerRounder => 24.0,
        Tool::PolaroidMargin => 1.5,
        Tool::CalloutArrow => 4.0,
        Tool::NeonTubeFrame => 3.5,
        Tool::HalftoneBox => 8.0,
        Tool::SplitCompareStamp => 2.5,
        Tool::RadialBokeh | Tool::TiltShiftBand | Tool::DropShadowPin | Tool::SeamlessOffset => 10.0,
        Tool::FloorReflection => 3.0,
        _ => 14.0,
    }
}

/// Which gizmo archetype drives `tool`.
pub fn gizmo_kind(tool: Tool) -> Option<GizmoKind> {
    match tool {
        Tool::SkewShear
        | Tool::RadialBokeh
        | Tool::PixelateBox
        | Tool::BlurRedactBox
        | Tool::CornerRounder
        | Tool::PolaroidMargin
        | Tool::SocialAspectFrame
        | Tool::ExposureZone
        | Tool::HalftoneBox
        | Tool::NeonTubeFrame
        | Tool::CaptionBanner => Some(GizmoKind::EightHandleBox),
        Tool::CornerPin => Some(GizmoKind::FourCornerQuad),
        Tool::MirrorAxis
        | Tool::StepRepeat
        | Tool::SpotlightCone
        | Tool::TiltShiftBand
        | Tool::SkyGradFilter
        | Tool::MagnifierCallout
        | Tool::CalloutArrow
        | Tool::SplitCompareStamp
        | Tool::SpotZapper
        | Tool::HorizonLeveler
        | Tool::FloorReflection => Some(GizmoKind::TwoPointLine),
        Tool::RotateRing
        | Tool::SunburstGlow
        | Tool::StepBadge
        | Tool::DropShadowPin
        | Tool::GreyCardBalance
        | Tool::ColorSplashPin
        | Tool::SeamlessOffset => Some(GizmoKind::CenterRadiusPin),
        _ => None,
    }
}

/// Corresponding engine command ID for a gizmo tool.
pub fn command_id_for(tool: Tool) -> Option<&'static str> {
    Some(match tool {
        Tool::RotateRing => cmds::ROTATE_RING,
        Tool::SkewShear => cmds::SKEW_SHEAR,
        Tool::CornerPin => cmds::CORNER_PIN,
        Tool::MirrorAxis => cmds::MIRROR_AXIS,
        Tool::StepRepeat => cmds::STEP_REPEAT,
        Tool::SpotlightCone => cmds::SPOTLIGHT_CONE,
        Tool::SunburstGlow => cmds::SUNBURST_GLOW,
        Tool::TiltShiftBand => cmds::TILT_SHIFT_BAND,
        Tool::RadialBokeh => cmds::RADIAL_BOKEH,
        Tool::SkyGradFilter => cmds::SKY_GRAD_FILTER,
        Tool::PixelateBox => cmds::PIXELATE_BOX,
        Tool::BlurRedactBox => cmds::BLUR_REDACT_BOX,
        Tool::MagnifierCallout => cmds::MAGNIFIER_CALLOUT,
        Tool::CalloutArrow => cmds::CALLOUT_ARROW,
        Tool::StepBadge => cmds::STEP_BADGE,
        Tool::CornerRounder => cmds::CORNER_ROUNDER,
        Tool::DropShadowPin => cmds::DROP_SHADOW_PIN,
        Tool::PolaroidMargin => cmds::POLAROID_MARGIN,
        Tool::SplitCompareStamp => cmds::SPLIT_COMPARE_STAMP,
        Tool::SocialAspectFrame => cmds::SOCIAL_ASPECT_FRAME,
        Tool::GreyCardBalance => cmds::GREY_CARD_BALANCE,
        Tool::ColorSplashPin => cmds::COLOR_SPLASH_PIN,
        Tool::ExposureZone => cmds::EXPOSURE_ZONE,
        Tool::SpotZapper => cmds::SPOT_ZAPPER,
        Tool::HorizonLeveler => cmds::HORIZON_LEVELER,
        Tool::HalftoneBox => cmds::HALFTONE_BOX,
        Tool::NeonTubeFrame => cmds::NEON_TUBE_FRAME,
        Tool::FloorReflection => cmds::FLOOR_REFLECTION,
        Tool::CaptionBanner => cmds::CAPTION_BANNER,
        Tool::SeamlessOffset => cmds::SEAMLESS_OFFSET,
        _ => return None,
    })
}

fn doc_dims(app: &PhotocraftApp) -> Option<(u64, f64, f64)> {
    let st = app.session.active()?;
    let w = f64::from(st.doc.size.width);
    let h = f64::from(st.doc.size.height);
    if w < 1.0 || h < 1.0 {
        return None;
    }
    Some((st.doc.id.0, w, h))
}

fn default_box_for(tool: Tool, w: f64, h: f64) -> [f64; 4] {
    match tool {
        Tool::PolaroidMargin => [w * 0.08, h * 0.08, w * 0.92, h * 0.78],
        Tool::CaptionBanner => [w * 0.06, h * 0.76, w * 0.94, h * 0.92],
        Tool::SkewShear | Tool::CornerRounder | Tool::SocialAspectFrame => [w * 0.08, h * 0.08, w * 0.92, h * 0.92],
        _ => [w * 0.22, h * 0.22, w * 0.78, h * 0.78],
    }
}

fn default_quad_for(w: f64, h: f64) -> [[f64; 2]; 4] {
    [[w * 0.08, h * 0.08], [w * 0.92, h * 0.08], [w * 0.92, h * 0.92], [w * 0.08, h * 0.92]]
}

fn default_line_for(tool: Tool, w: f64, h: f64) -> [[f64; 2]; 3] {
    let min_dim = w.min(h);
    match tool {
        Tool::MirrorAxis | Tool::SplitCompareStamp => [[w * 0.5, h * 0.12], [w * 0.5, h * 0.88], [w * 0.5, h * 0.5]],
        Tool::StepRepeat => [[w * 0.5, h * 0.5], [(w * 0.5 + 48.0).min(w - 4.0), h * 0.5], [w * 0.5, h * 0.5]],
        Tool::SpotlightCone => [[w * 0.16, h * 0.16], [w * 0.68, h * 0.68], [w * 0.68, h * 0.68 - (min_dim * 0.16).max(16.0)]],
        Tool::TiltShiftBand | Tool::SkyGradFilter | Tool::HorizonLeveler => {
            let y = h * 0.48;
            let span = (h * 0.16).max(18.0);
            [[w * 0.12, y], [w * 0.88, y], [w * 0.5, y - span]]
        }
        Tool::MagnifierCallout => [[w * 0.35, h * 0.45], [w * 0.68, h * 0.35], [w * 0.68 + (min_dim * 0.15).max(20.0), h * 0.35]],
        Tool::CalloutArrow => [[w * 0.22, h * 0.74], [w * 0.68, h * 0.28], [w * 0.45, h * 0.51]],
        Tool::SpotZapper => {
            let rad = (min_dim * 0.08).clamp(8.0, 48.0);
            [[w * 0.44, h * 0.5], [w * 0.62, h * 0.5], [w * 0.44 + rad, h * 0.5]]
        }
        Tool::FloorReflection => {
            let y = h * 0.72;
            let d = (h * 0.22).max(16.0);
            [[w * 0.5, y], [w * 0.5, (y + d).min(h)], [w * 0.5, y]]
        }
        _ => [[w * 0.25, h * 0.5], [w * 0.75, h * 0.5], [w * 0.5, h * 0.35]],
    }
}

fn default_pin_for(tool: Tool, w: f64, h: f64) -> ([f64; 2], [f64; 2]) {
    let min_dim = w.min(h);
    let center = match tool {
        Tool::GreyCardBalance => [w * 0.28, h * 0.28],
        Tool::SunburstGlow => [w * 0.35, h * 0.30],
        _ => [w * 0.5, h * 0.5],
    };
    let offset = match tool {
        Tool::RotateRing => [(min_dim * 0.28).max(24.0), 0.0],
        Tool::DropShadowPin => [12.0, 14.0],
        Tool::SeamlessOffset => [48.0, 32.0],
        Tool::StepBadge => [18.0, 0.0],
        Tool::GreyCardBalance => [18.0, 0.0],
        _ => [(min_dim * 0.28).max(22.0), 0.0],
    };
    (center, [center[0] + offset[0], center[1] + offset[1]])
}

/// Ensure initialized defaults exist for `tool` and the active document.
pub(crate) fn ensure_seeded(app: &mut PhotocraftApp, tool: Tool) -> Option<(f64, f64)> {
    let (doc_id, w, h) = doc_dims(app)?;
    let needs_reset = app.ui.pk_tools.last_doc != Some(doc_id) || app.ui.pk_tools.last_tool != Some(tool);
    if needs_reset {
        app.ui.pk_tools.drag = None;
        app.ui.pk_tools.last_doc = Some(doc_id);
        app.ui.pk_tools.last_tool = Some(tool);
        app.ui.pk_tools.box_rect = Some(default_box_for(tool, w, h));
        app.ui.pk_tools.quad = Some(default_quad_for(w, h));
        app.ui.pk_tools.line = Some(default_line_for(tool, w, h));
        app.ui.pk_tools.pin = Some(default_pin_for(tool, w, h));
        app.ui.pk_tools.strength = default_strength(tool);
        app.ui.pk_tools.radius_or_blur = default_radius(tool);
    } else {
        if app.ui.pk_tools.box_rect.is_none() {
            app.ui.pk_tools.box_rect = Some(default_box_for(tool, w, h));
        }
        if app.ui.pk_tools.quad.is_none() {
            app.ui.pk_tools.quad = Some(default_quad_for(w, h));
        }
        if app.ui.pk_tools.line.is_none() {
            app.ui.pk_tools.line = Some(default_line_for(tool, w, h));
        }
        if app.ui.pk_tools.pin.is_none() {
            app.ui.pk_tools.pin = Some(default_pin_for(tool, w, h));
        }
    }
    Some((w, h))
}

/// Geometry tuple returned for read-only gizmo rendering and cursor queries.
pub(crate) type PreviewGeometry = ([f64; 4], [[f64; 2]; 4], [[f64; 2]; 3], ([f64; 2], [f64; 2]));

/// Snapshot current geometry for read-only rendering & cursor queries.
pub(crate) fn preview_geometry(app: &PhotocraftApp, tool: Tool) -> Option<PreviewGeometry> {
    let (doc_id, w, h) = doc_dims(app)?;
    let same = app.ui.pk_tools.last_doc == Some(doc_id) && app.ui.pk_tools.last_tool == Some(tool);
    let b = if same { app.ui.pk_tools.box_rect } else { None }.unwrap_or_else(|| default_box_for(tool, w, h));
    let q = if same { app.ui.pk_tools.quad } else { None }.unwrap_or_else(|| default_quad_for(w, h));
    let l = if same { app.ui.pk_tools.line } else { None }.unwrap_or_else(|| default_line_for(tool, w, h));
    let p = if same { app.ui.pk_tools.pin } else { None }.unwrap_or_else(|| default_pin_for(tool, w, h));
    Some((b, q, l, p))
}

fn active_zoom(app: &PhotocraftApp) -> f32 {
    app.session
        .active_index()
        .and_then(|i| app.ui.views.get(i))
        .map_or(1.0, |v| v.zoom.max(0.05))
}

fn hit_dist_sq(a: [f64; 2], b: [f64; 2]) -> f64 {
    (a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2)
}

fn uses_span_handle(tool: Tool) -> bool {
    matches!(
        tool,
        Tool::SpotlightCone | Tool::TiltShiftBand | Tool::SkyGradFilter | Tool::MagnifierCallout | Tool::CalloutArrow | Tool::SpotZapper
    )
}

fn hit_test_gizmo(app: &PhotocraftApp, tool: Tool, zoom: f32, pt: [f64; 2]) -> Option<GizmoHandle> {
    let kind = gizmo_kind(tool)?;
    let (box_r, quad, line, (pin_c, pin_o)) = preview_geometry(app, tool)?;
    let hit_doc = f64::from(HANDLE_HIT_RADIUS_PT / zoom.max(0.05));
    let hit_sq = hit_doc * hit_doc;

    match kind {
        GizmoKind::EightHandleBox => {
            let mut best: Option<(ResizeHandle, f64)> = None;
            for h in ResizeHandle::ALL_EIGHT {
                let d2 = hit_dist_sq(pt, h.doc_pos(box_r));
                if d2 <= hit_sq && best.is_none_or(|(_, b)| d2 < b) {
                    best = Some((h, d2));
                }
            }
            if let Some((h, _)) = best {
                return Some(GizmoHandle::Box(h));
            }
            if pt[0] >= box_r[0] && pt[0] <= box_r[2] && pt[1] >= box_r[1] && pt[1] <= box_r[3] {
                return Some(GizmoHandle::Box(ResizeHandle::Move));
            }
            None
        }
        GizmoKind::FourCornerQuad => {
            for (idx, &corner) in quad.iter().enumerate() {
                if hit_dist_sq(pt, corner) <= hit_sq {
                    return Some(GizmoHandle::QuadCorner(idx));
                }
            }
            Some(GizmoHandle::QuadMove)
        }
        GizmoKind::TwoPointLine => {
            if uses_span_handle(tool) && hit_dist_sq(pt, line[2]) <= hit_sq {
                return Some(GizmoHandle::LineSpan);
            }
            if hit_dist_sq(pt, line[0]) <= hit_sq {
                return Some(GizmoHandle::LineStart);
            }
            if hit_dist_sq(pt, line[1]) <= hit_sq {
                return Some(GizmoHandle::LineEnd);
            }
            let mid = [0.5 * (line[0][0] + line[1][0]), 0.5 * (line[0][1] + line[1][1])];
            if hit_dist_sq(pt, mid) <= hit_sq * 2.2 {
                return Some(GizmoHandle::LineMid);
            }
            None
        }
        GizmoKind::CenterRadiusPin => {
            if hit_dist_sq(pt, pin_o) <= hit_sq {
                return Some(GizmoHandle::PinOuter);
            }
            if hit_dist_sq(pt, pin_c) <= hit_sq * 1.4 {
                return Some(GizmoHandle::PinCenter);
            }
            // Instant click-and-drag placement for spot-sampling tools
            if matches!(tool, Tool::StepBadge | Tool::GreyCardBalance | Tool::ColorSplashPin | Tool::SunburstGlow) {
                return Some(GizmoHandle::PinCenter);
            }
            None
        }
    }
}

/// Hover/drag cursor for the active PhotoKitty gizmo tool.
pub fn cursor(app: &PhotocraftApp, xf: &ViewXform, doc_pt: [f64; 2]) -> Option<CursorIcon> {
    let tool = app.ui.tool;
    if !tool.is_photokitty_gizmo() {
        return None;
    }
    if let Some(drag) = &app.ui.pk_tools.drag {
        return Some(drag.handle.cursor());
    }
    hit_test_gizmo(app, tool, xf.zoom, doc_pt).map(GizmoHandle::cursor)
}

fn update_line_drag(tool: Tool, drag: &GizmoDrag, cur: [f64; 2], snap_angle: bool) -> [[f64; 2]; 3] {
    let dx = cur[0] - drag.start_doc[0];
    let dy = cur[1] - drag.start_doc[1];
    let mut line = drag.start_line;
    match drag.handle {
        GizmoHandle::LineStart => {
            let mut next = [drag.start_line[0][0] + dx, drag.start_line[0][1] + dy];
            if snap_angle {
                next = snap_15_deg(drag.start_line[1], next);
            }
            let delta = [next[0] - drag.start_line[0][0], next[1] - drag.start_line[0][1]];
            line[0] = next;
            if tool == Tool::FloorReflection {
                line[1][1] = drag.start_line[1][1] + delta[1];
                line[1][0] = next[0];
            } else if matches!(tool, Tool::TiltShiftBand | Tool::SkyGradFilter) {
                line[2] = [drag.start_line[2][0] + delta[0] * 0.5, drag.start_line[2][1] + delta[1] * 0.5];
            } else if tool == Tool::SpotZapper {
                line[2] = [drag.start_line[2][0] + delta[0], drag.start_line[2][1] + delta[1]];
            }
        }
        GizmoHandle::LineEnd => {
            let mut next = [drag.start_line[1][0] + dx, drag.start_line[1][1] + dy];
            if tool == Tool::FloorReflection {
                next[0] = drag.start_line[0][0];
                next[1] = next[1].max(drag.start_line[0][1] + 4.0);
            } else if snap_angle {
                next = snap_15_deg(drag.start_line[0], next);
            }
            let delta = [next[0] - drag.start_line[1][0], next[1] - drag.start_line[1][1]];
            line[1] = next;
            if matches!(tool, Tool::SpotlightCone | Tool::MagnifierCallout) {
                line[2] = [drag.start_line[2][0] + delta[0], drag.start_line[2][1] + delta[1]];
            } else if matches!(tool, Tool::TiltShiftBand | Tool::SkyGradFilter) {
                line[2] = [drag.start_line[2][0] + delta[0] * 0.5, drag.start_line[2][1] + delta[1] * 0.5];
            }
        }
        GizmoHandle::LineSpan => {
            line[2] = [drag.start_line[2][0] + dx, drag.start_line[2][1] + dy];
        }
        GizmoHandle::LineMid => {
            for p in &mut line {
                p[0] += dx;
                p[1] += dy;
            }
        }
        _ => {}
    }
    line
}

fn snap_15_deg(origin: [f64; 2], pt: [f64; 2]) -> [f64; 2] {
    let dx = pt[0] - origin[0];
    let dy = pt[1] - origin[1];
    let r = dx.hypot(dy);
    if r < 1.0 {
        return pt;
    }
    let step = std::f64::consts::PI / 12.0;
    let ang = (dy.atan2(dx) / step).round() * step;
    [origin[0] + r * ang.cos(), origin[1] + r * ang.sin()]
}

fn apply_drag(app: &mut PhotocraftApp, tool: Tool, cur: [f64; 2], mods: egui::Modifiers) {
    let Some(drag) = app.ui.pk_tools.drag.as_ref().cloned() else { return };
    if hit_dist_sq(cur, drag.start_doc) > 2.0
        && let Some(d) = &mut app.ui.pk_tools.drag
    {
        d.moved = true;
    }
    let dx = cur[0] - drag.start_doc[0];
    let dy = cur[1] - drag.start_doc[1];
    match drag.handle {
        GizmoHandle::Box(h) => {
            let next = compute_resized_rect(drag.start_box, h, drag.start_doc, cur, mods.shift, mods.alt);
            app.ui.pk_tools.box_rect = Some(next);
        }
        GizmoHandle::QuadCorner(idx) => {
            let mut q = drag.start_quad;
            if let Some(c) = q.get_mut(idx) {
                c[0] += dx;
                c[1] += dy;
            }
            app.ui.pk_tools.quad = Some(q);
        }
        GizmoHandle::QuadMove => {
            let mut q = drag.start_quad;
            for c in &mut q {
                c[0] += dx;
                c[1] += dy;
            }
            app.ui.pk_tools.quad = Some(q);
        }
        GizmoHandle::LineStart | GizmoHandle::LineEnd | GizmoHandle::LineSpan | GizmoHandle::LineMid => {
            app.ui.pk_tools.line = Some(update_line_drag(tool, &drag, cur, mods.shift));
        }
        GizmoHandle::PinCenter => {
            let new_c = [drag.start_pin.0[0] + dx, drag.start_pin.0[1] + dy];
            let delta_outer = [drag.start_pin.1[0] - drag.start_pin.0[0], drag.start_pin.1[1] - drag.start_pin.0[1]];
            app.ui.pk_tools.pin = Some((new_c, [new_c[0] + delta_outer[0], new_c[1] + delta_outer[1]]));
        }
        GizmoHandle::PinOuter => {
            let c = drag.start_pin.0;
            let next = if mods.shift { snap_15_deg(c, [drag.start_pin.1[0] + dx, drag.start_pin.1[1] + dy]) } else { [drag.start_pin.1[0] + dx, drag.start_pin.1[1] + dy] };
            app.ui.pk_tools.pin = Some((c, next));
        }
    }
}

/// Handle canvas pointer events when any of the 30 PhotoKitty gizmo tools is active.
pub fn pointer(app: &mut PhotocraftApp, ev: ToolEvent, mods: egui::Modifiers) -> bool {
    let tool = app.ui.tool;
    if !tool.is_photokitty_gizmo() {
        app.ui.pk_tools.drag = None;
        return false;
    }
    ensure_seeded(app, tool);
    match ev {
        ToolEvent::Down { x, y, .. } => {
            let zoom = active_zoom(app);
            let Some(mut handle) = hit_test_gizmo(app, tool, zoom, [x, y]) else {
                return false;
            };
            // Reposition spot-sampling tools immediately when clicking outside the center handle
            if matches!(tool, Tool::StepBadge | Tool::GreyCardBalance | Tool::ColorSplashPin | Tool::SunburstGlow)
                && handle == GizmoHandle::PinCenter
                && let Some((old_c, old_o)) = app.ui.pk_tools.pin
                && hit_dist_sq([x, y], old_c) > f64::from((HANDLE_HIT_RADIUS_PT / zoom.max(0.05)).powi(2))
            {
                let off = [old_o[0] - old_c[0], old_o[1] - old_c[1]];
                app.ui.pk_tools.pin = Some(([x, y], [x + off[0], y + off[1]]));
                handle = GizmoHandle::PinOuter;
            }
            let Some((box_r, quad, line, pin)) = preview_geometry(app, tool) else {
                return false;
            };
            app.ui.pk_tools.drag = Some(GizmoDrag {
                handle,
                start_doc: [x, y],
                moved: false,
                start_box: box_r,
                start_quad: quad,
                start_line: line,
                start_pin: pin,
            });
            true
        }
        ToolEvent::Move { x, y, .. } => {
            if app.ui.pk_tools.drag.is_none() {
                return false;
            }
            apply_drag(app, tool, [x, y], mods);
            true
        }
        ToolEvent::Up { x, y, .. } => {
            if app.ui.pk_tools.drag.is_none() {
                return false;
            }
            apply_drag(app, tool, [x, y], mods);
            let drag = app.ui.pk_tools.drag.take();
            let click_place = matches!(tool, Tool::StepBadge | Tool::GreyCardBalance | Tool::ColorSplashPin);
            if drag.is_some_and(|d| d.moved || click_place) {
                commit_current(app);
            }
            true
        }
    }
}

/// Paint active PhotoKitty gizmo `#31a1f3` handles and live pill over canvas.
pub fn draw_overlay(app: &PhotocraftApp, painter: &egui::Painter, xf: &ViewXform, hover_pos: Option<Pos2>) {
    render::draw_overlay(app, painter, xf, hover_pos);
}

/// Options Bar UI for whichever of the 30 PhotoKitty gizmo tools is active.
pub fn options_bar(app: &mut PhotocraftApp, ui: &mut egui::Ui, tool: Tool) -> bool {
    options::options_bar(app, ui, tool)
}

fn box_i32(r: [f64; 4]) -> (i32, i32, i32, i32) {
    let x0 = r[0].round() as i32;
    let y0 = r[1].round() as i32;
    let x1 = (r[2].round() as i32).max(x0 + MIN_BOX_SIDE_PX as i32);
    let y1 = (r[3].round() as i32).max(y0 + MIN_BOX_SIDE_PX as i32);
    (x0, y0, x1, y1)
}

fn perp_dist(p0: [f64; 2], p1: [f64; 2], pt: [f64; 2]) -> f64 {
    let dx = p1[0] - p0[0];
    let dy = p1[1] - p0[1];
    let len = dx.hypot(dy).max(1.0);
    ((pt[0] - p0[0]) * (-dy / len) + (pt[1] - p0[1]) * (dx / len)).abs()
}

/// Build the engine JSON parameters for `tool` from current UI gizmo state.
pub fn build_params(app: &PhotocraftApp, tool: Tool) -> Option<Value> {
    let pk = &app.ui.pk_tools;
    let (b, q, l, (pc, po)) = preview_geometry(app, tool)?;
    let (x0, y0, x1, y1) = box_i32(b);
    let p_dx = po[0] - pc[0];
    let p_dy = po[1] - pc[1];
    let p_rad = p_dx.hypot(p_dy).clamp(2.0, 20_000.0);
    let color = pk.accent_hex.as_str();

    Some(match tool {
        Tool::RotateRing => json!({ "cx": pc[0], "cy": pc[1], "angle": p_dy.atan2(p_dx).to_degrees().clamp(-360.0, 360.0) }),
        Tool::SkewShear => json!({ "x0": x0, "y0": y0, "x1": x1, "y1": y1, "shearX": pk.strength.clamp(-70.0, 70.0), "shearY": if pk.invert { pk.radius_or_blur.clamp(-70.0, 70.0) } else { 0.0 } }),
        Tool::CornerPin => json!({ "tl": [q[0][0], q[0][1]], "tr": [q[1][0], q[1][1]], "br": [q[2][0], q[2][1]], "bl": [q[3][0], q[3][1]] }),
        Tool::MirrorAxis => json!({ "x0": l[0][0], "y0": l[0][1], "x1": l[1][0], "y1": l[1][1], "mode": if pk.alt_mode == 1 { "flip" } else { "symmetry" } }),
        Tool::StepRepeat => json!({ "dx": (l[1][0] - l[0][0]).round() as i32, "dy": (l[1][1] - l[0][1]).round() as i32, "count": pk.count.clamp(1, 24), "fadeOpacity": pk.invert, "newLayer": pk.alt_mode == 1 }),
        Tool::SpotlightCone => {
            let axis_len = (l[1][0] - l[0][0]).hypot(l[1][1] - l[0][1]).max(8.0);
            let spread = perp_dist(l[0], l[1], l[2]).atan2(axis_len).to_degrees().clamp(5.0, 85.0);
            json!({ "sx": l[0][0], "sy": l[0][1], "tx": l[1][0], "ty": l[1][1], "spread": spread, "intensity": pk.strength.clamp(0.0, 100.0), "ambient": 45.0, "color": "#FFF5E0" })
        }
        Tool::SunburstGlow => json!({ "cx": pc[0], "cy": pc[1], "radius": p_rad, "intensity": pk.strength.clamp(0.0, 100.0), "rays": pk.count.clamp(0, 32) }),
        Tool::TiltShiftBand => json!({ "x0": l[0][0], "y0": l[0][1], "x1": l[1][0], "y1": l[1][1], "bandWidth": (perp_dist(l[0], l[1], l[2]) * 2.0).clamp(4.0, 10_000.0), "blur": (pk.radius_or_blur.round() as i32).clamp(1, 40) }),
        Tool::RadialBokeh => json!({ "x0": x0, "y0": y0, "x1": x1, "y1": y1, "blur": (pk.radius_or_blur.round() as i32).clamp(1, 40), "feather": pk.strength.clamp(5.0, 100.0) }),
        Tool::SkyGradFilter => json!({ "x0": l[0][0], "y0": l[0][1], "x1": l[1][0], "y1": l[1][1], "span": (perp_dist(l[0], l[1], l[2]) * 2.0).clamp(4.0, 10_000.0), "exposure": pk.strength.clamp(-100.0, 100.0), "tint": color }),
        Tool::PixelateBox => json!({ "x0": x0, "y0": y0, "x1": x1, "y1": y1, "cellSize": (pk.radius_or_blur.round() as i32).clamp(2, 128) }),
        Tool::BlurRedactBox => json!({ "x0": x0, "y0": y0, "x1": x1, "y1": y1, "blur": (pk.radius_or_blur.round() as i32).clamp(2, 48), "cornerRadius": pk.strength.clamp(0.0, 200.0) }),
        Tool::MagnifierCallout => json!({ "sx": l[0][0], "sy": l[0][1], "lx": l[1][0], "ly": l[1][1], "radius": (l[2][0] - l[1][0]).hypot(l[2][1] - l[1][1]).clamp(8.0, 5000.0), "zoom": pk.strength.clamp(1.2, 8.0), "borderColor": color }),
        Tool::CalloutArrow => json!({ "x0": l[0][0], "y0": l[0][1], "x1": l[1][0], "y1": l[1][1], "bend": perp_dist(l[0], l[1], l[2]).clamp(0.0, 400.0) * if l[2][1] < 0.5 * (l[0][1] + l[1][1]) { -1.0 } else { 1.0 }, "thickness": pk.radius_or_blur.clamp(1.5, 32.0), "color": color }),
        Tool::StepBadge => json!({ "cx": pc[0], "cy": pc[1], "radius": p_rad.clamp(6.0, 500.0), "number": pk.step_number.clamp(1, 99), "color": color }),
        Tool::CornerRounder => json!({ "x0": x0, "y0": y0, "x1": x1, "y1": y1, "radius": pk.radius_or_blur.clamp(0.0, 2000.0), "shape": match pk.alt_mode { 1 => "squircle", 2 => "chamfer", _ => "rounded" } }),
        Tool::DropShadowPin => json!({ "dx": p_dx.round() as i32, "dy": p_dy.round() as i32, "blur": (pk.radius_or_blur.round() as i32).clamp(0, 48), "opacity": pk.strength.clamp(5.0, 100.0) }),
        Tool::PolaroidMargin => json!({ "x0": x0, "y0": y0, "x1": x1, "y1": y1, "innerStroke": pk.radius_or_blur.clamp(0.0, 12.0), "color": "#F6F5F0" }),
        Tool::SplitCompareStamp => json!({ "x0": l[0][0], "y0": l[0][1], "x1": l[1][0], "y1": l[1][1], "lineWidth": pk.radius_or_blur.clamp(0.0, 24.0), "lineColor": color }),
        Tool::SocialAspectFrame => json!({ "x0": x0, "y0": y0, "x1": x1, "y1": y1, "mode": if pk.alt_mode == 1 { "crop" } else { "blurPad" } }),
        Tool::GreyCardBalance => json!({ "cx": pc[0], "cy": pc[1], "radius": p_rad.clamp(1.0, 5000.0), "strength": pk.strength.clamp(0.0, 100.0) }),
        Tool::ColorSplashPin => json!({ "cx": pc[0], "cy": pc[1], "radius": p_rad, "tolerance": pk.strength.clamp(5.0, 100.0) }),
        Tool::ExposureZone => json!({ "x0": x0, "y0": y0, "x1": x1, "y1": y1, "exposure": pk.strength.clamp(-100.0, 100.0), "feather": 55.0, "invert": pk.invert }),
        Tool::SpotZapper => json!({ "tx": l[0][0], "ty": l[0][1], "sx": l[1][0], "sy": l[1][1], "radius": (l[2][0] - l[0][0]).hypot(l[2][1] - l[0][1]).clamp(2.0, 2000.0), "feather": pk.strength.clamp(10.0, 100.0) }),
        Tool::HorizonLeveler => json!({ "x0": l[0][0], "y0": l[0][1], "x1": l[1][0], "y1": l[1][1], "autoCrop": !pk.invert }),
        Tool::HalftoneBox => json!({ "x0": x0, "y0": y0, "x1": x1, "y1": y1, "pitch": pk.radius_or_blur.clamp(3.0, 48.0), "angle": 22.5, "style": if pk.alt_mode == 1 { "lines" } else { "dots" } }),
        Tool::NeonTubeFrame => json!({ "x0": x0, "y0": y0, "x1": x1, "y1": y1, "thickness": pk.radius_or_blur.clamp(1.0, 32.0), "glow": (pk.strength.round() as i32).clamp(2, 40), "color": color }),
        Tool::FloorReflection => json!({ "yFloor": l[0][1].max(1.0), "depth": (l[1][1] - l[0][1]).abs().clamp(4.0, 10_000.0), "opacity": pk.strength.clamp(5.0, 100.0), "blur": (pk.radius_or_blur.round() as i32).clamp(0, 24) }),
        Tool::CaptionBanner => json!({ "x0": x0, "y0": y0, "x1": x1, "y1": y1, "text": pk.caption_text.as_str(), "accentColor": color }),
        Tool::SeamlessOffset => json!({ "dx": p_dx.round() as i32, "dy": p_dy.round() as i32, "blendWidth": (pk.radius_or_blur.round() as i32).clamp(0, 128) }),
        _ => return None,
    })
}

/// Commit the active PhotoKitty gizmo tool directly through the engine.
pub fn commit_current(app: &mut PhotocraftApp) {
    let tool = app.ui.tool;
    let Some(cmd_id) = command_id_for(tool) else { return };
    let Some(params) = build_params(app, tool) else { return };
    match app.run(cmd_id, params) {
        Ok(_) => {
            if tool == Tool::StepBadge && app.ui.pk_tools.auto_increment {
                app.ui.pk_tools.step_number = (app.ui.pk_tools.step_number + 1).min(99);
            }
        }
        Err(e) => {
            app.ui.status = e;
            app.ui.status_error = true;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn all_30_gizmo_tools_seed_drag_and_commit_to_live_commands() {
        let gizmo_tools: Vec<Tool> = Tool::ALL.iter().copied().filter(|t| t.is_photokitty_gizmo()).collect();
        assert_eq!(gizmo_tools.len(), 30);

        for tool in gizmo_tools {
            let cmd_id = command_id_for(tool).expect("command_id_for missing");
            assert!(photocraft_engine::commands::find(cmd_id).is_some(), "unregistered engine cmd {cmd_id}");
            assert!(gizmo_kind(tool).is_some(), "missing gizmo_kind for {tool:?}");

            let mut sess = photocraft_engine::Session::new();
            sess.execute("file.new", json!({"width": 64, "height": 48, "background": "white"})).unwrap();
            let mut app = PhotocraftApp::new(sess, crate::Services::default());
            app.ui.tool = tool;
            if tool == Tool::SplitCompareStamp {
                app.run("layer.new.layer", json!({"name": "Top"})).unwrap();
            }

            assert!(ensure_seeded(&mut app, tool).is_some());
            let (box_r, quad, line, (_, pin_o)) = preview_geometry(&app, tool).expect("seeded geometry");
            let hit_pt = match gizmo_kind(tool).expect("kind") {
                GizmoKind::EightHandleBox => [box_r[2], box_r[3]],
                GizmoKind::FourCornerQuad => quad[2],
                GizmoKind::TwoPointLine => line[1],
                GizmoKind::CenterRadiusPin => pin_o,
            };
            assert!(pointer(&mut app, ToolEvent::Down { x: hit_pt[0], y: hit_pt[1], pressure: 1.0 }, egui::Modifiers::NONE));
            assert!(pointer(&mut app, ToolEvent::Move { x: hit_pt[0] + 4.0, y: hit_pt[1] + 3.0, pressure: 1.0 }, egui::Modifiers::NONE));
            assert!(pointer(&mut app, ToolEvent::Up { x: hit_pt[0] + 4.0, y: hit_pt[1] + 3.0 }, egui::Modifiers::NONE));
            assert!(!app.ui.status_error, "{tool:?} ({cmd_id}) drag commit failed: {}", app.ui.status);
            commit_current(&mut app);
            assert!(!app.ui.status_error, "{tool:?} ({cmd_id}) commit failed: {}", app.ui.status);
        }
    }
}
