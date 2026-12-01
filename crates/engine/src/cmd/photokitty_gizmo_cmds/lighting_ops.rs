//! Tools 6–10: Lighting, Focus & Atmospheric Handle Commands
//! (`spotlightCone`, `sunburstGlow`, `tiltShiftBand`, `radialBokeh`, `skyGradFilter`).

use photocraft_doc::Document;
use serde_json::{Value, json};

use super::{
    RADIAL_BOKEH, SKY_GRAD_FILTER, SPOTLIGHT_CONE, SUNBURST_GLOW, TILT_SHIFT_BAND, bad, box_blur_rgba, ensure_object, f_range, has_active_layer,
    i_range, parse_color, read_active_canvas_rgba, rect_params, write_layer_rgba,
};
use crate::commands::CommandSpec;
use crate::{Result, Session};

// 6. Spotlight Cone Tool
fn run_spotlight_cone(s: &mut Session, p: &Value) -> Result<Value> {
    ensure_object(SPOTLIGHT_CONE, p)?;
    let intensity = f_range(SPOTLIGHT_CONE, p, "intensity", 0.0, 100.0, 65.0)? / 100.0;
    let ambient = f_range(SPOTLIGHT_CONE, p, "ambient", 0.0, 100.0, 45.0)? / 100.0;
    let spread_deg = f_range(SPOTLIGHT_CONE, p, "spread", 5.0, 85.0, 32.0)?;
    let color = parse_color(SPOTLIGHT_CONE, p, "color", [1.0, 0.96, 0.88, 1.0])?;
    let id = crate::commands::layer_param(s, p)?;

    s.edit("Spotlight Cone", |doc: &mut Document, _| {
        let (canvas, fmt, mut rgba) = read_active_canvas_rgba(doc, id)?;
        let (w, h) = (canvas.width() as usize, canvas.height() as usize);
        let sx = f_range(SPOTLIGHT_CONE, p, "sx", -50_000.0, 50_000.0, w as f32 * 0.15)?;
        let sy = f_range(SPOTLIGHT_CONE, p, "sy", -50_000.0, 50_000.0, h as f32 * 0.15)?;
        let tx = f_range(SPOTLIGHT_CONE, p, "tx", -50_000.0, 50_000.0, w as f32 * 0.65)?;
        let ty = f_range(SPOTLIGHT_CONE, p, "ty", -50_000.0, 50_000.0, h as f32 * 0.65)?;
        let dx = tx - sx;
        let dy = ty - sy;
        let beam_len = dx.hypot(dy).max(4.0);
        let (ux, uy) = (dx / beam_len, dy / beam_len);
        let cos_outer = spread_deg.to_radians().cos();
        let cos_inner = (spread_deg * 0.45).to_radians().cos();

        for y in 0..h {
            let py = y as f32 + 0.5 - sy;
            for x in 0..w {
                let px = x as f32 + 0.5 - sx;
                let dist = px.hypot(py).max(1e-3);
                let cos_ang = (px * ux + py * uy) / dist;
                let cone = ((cos_ang - cos_outer) / (cos_inner - cos_outer).max(1e-3)).clamp(0.0, 1.0);
                let smooth_cone = cone * cone * (3.0 - 2.0 * cone);
                let falloff = (1.0 - (dist / (beam_len * 1.65)).clamp(0.0, 1.0)).powf(0.85);
                let spot = smooth_cone * falloff * intensity;
                let p_slot = &mut rgba[y * w + x];
                for c in 0..3 {
                    let lit = p_slot[c] * (ambient + (1.0 - ambient) * smooth_cone) + spot * color[c] * 0.55;
                    p_slot[c] = lit.clamp(0.0, 1.0);
                }
            }
        }
        write_layer_rgba(doc, id, canvas, fmt, &rgba)
    })?;
    Ok(json!({"layer": id.0, "spread": spread_deg}))
}

// 7. Sunburst & Radial Glow Tool
fn run_sunburst_glow(s: &mut Session, p: &Value) -> Result<Value> {
    ensure_object(SUNBURST_GLOW, p)?;
    let intensity = f_range(SUNBURST_GLOW, p, "intensity", 0.0, 100.0, 60.0)? / 100.0;
    let rays = i_range(SUNBURST_GLOW, p, "rays", 0, 32, 12)?;
    let color = parse_color(SUNBURST_GLOW, p, "color", [1.0, 0.88, 0.62, 1.0])?;
    let id = crate::commands::layer_param(s, p)?;

    s.edit("Sunburst Glow", |doc: &mut Document, _| {
        let (canvas, fmt, mut rgba) = read_active_canvas_rgba(doc, id)?;
        let (w, h) = (canvas.width() as usize, canvas.height() as usize);
        let cx = f_range(SUNBURST_GLOW, p, "cx", -50_000.0, 50_000.0, w as f32 * 0.5)?;
        let cy = f_range(SUNBURST_GLOW, p, "cy", -50_000.0, 50_000.0, h as f32 * 0.35)?;
        let radius = f_range(SUNBURST_GLOW, p, "radius", 4.0, 20_000.0, (w.min(h) as f32 * 0.45).max(8.0))?;

        for y in 0..h {
            let dy = (y as f32 + 0.5) - cy;
            for x in 0..w {
                let dx = (x as f32 + 0.5) - cx;
                let dist = dx.hypot(dy);
                let norm = (1.0 - (dist / radius).clamp(0.0, 1.0)).powi(2);
                let ray_mod = if rays > 0 {
                    let ang = dy.atan2(dx);
                    0.78 + 0.22 * ((ang * rays as f32).cos() * 0.5 + 0.5).powi(3)
                } else {
                    1.0
                };
                let g = (norm * ray_mod * intensity).clamp(0.0, 1.0);
                let px = &mut rgba[y * w + x];
                for c in 0..3 {
                    // Screen blend warm sun glow
                    let tint = g * color[c];
                    px[c] = (1.0 - (1.0 - px[c]) * (1.0 - tint)).clamp(0.0, 1.0);
                }
            }
        }
        write_layer_rgba(doc, id, canvas, fmt, &rgba)
    })?;
    Ok(json!({"layer": id.0, "rays": rays}))
}

// 8. Tilt-Shift Focus Band Tool
fn run_tilt_shift_band(s: &mut Session, p: &Value) -> Result<Value> {
    ensure_object(TILT_SHIFT_BAND, p)?;
    let blur = i_range(TILT_SHIFT_BAND, p, "blur", 1, 40, 10)? as usize;
    let feather_pct = f_range(TILT_SHIFT_BAND, p, "feather", 5.0, 100.0, 50.0)? / 100.0;
    let id = crate::commands::layer_param(s, p)?;

    s.edit("Tilt-Shift Focus Band", |doc: &mut Document, _| {
        let (canvas, fmt, src) = read_active_canvas_rgba(doc, id)?;
        let (w, h) = (canvas.width() as usize, canvas.height() as usize);
        let x0 = f_range(TILT_SHIFT_BAND, p, "x0", -50_000.0, 50_000.0, 0.0)?;
        let y0 = f_range(TILT_SHIFT_BAND, p, "y0", -50_000.0, 50_000.0, h as f32 * 0.5)?;
        let x1 = f_range(TILT_SHIFT_BAND, p, "x1", -50_000.0, 50_000.0, w as f32)?;
        let y1 = f_range(TILT_SHIFT_BAND, p, "y1", -50_000.0, 50_000.0, h as f32 * 0.5)?;
        let band_w = f_range(TILT_SHIFT_BAND, p, "bandWidth", 2.0, 10_000.0, (h as f32 * 0.22).max(4.0))?;
        let dx = x1 - x0;
        let dy = y1 - y0;
        let len = dx.hypot(dy);
        if len < 1.0 {
            return Err(bad(TILT_SHIFT_BAND, "horizon endpoints must be distinct"));
        }
        let (nx, ny) = (-dy / len, dx / len);
        let blurred = box_blur_rgba(&src, w, h, blur);
        let blurred2 = box_blur_rgba(&blurred, w, h, (blur / 2).max(1));
        let half = band_w * 0.5;
        let transition = (band_w * feather_pct).max(2.0);

        let mut dst = src;
        for y in 0..h {
            let py = y as f32 + 0.5;
            for x in 0..w {
                let px = x as f32 + 0.5;
                let dist = ((px - x0) * nx + (py - y0) * ny).abs();
                let t = ((dist - half) / transition).clamp(0.0, 1.0);
                let k = t * t * (3.0 - 2.0 * t);
                let b_px = blurred2[y * w + x];
                let d_px = &mut dst[y * w + x];
                for c in 0..4 {
                    d_px[c] = d_px[c] + (b_px[c] - d_px[c]) * k;
                }
            }
        }
        write_layer_rgba(doc, id, canvas, fmt, &dst)
    })?;
    Ok(json!({"layer": id.0, "blur": blur}))
}

// 9. Radial Depth Bokeh Tool
fn run_radial_bokeh(s: &mut Session, p: &Value) -> Result<Value> {
    ensure_object(RADIAL_BOKEH, p)?;
    let blur = i_range(RADIAL_BOKEH, p, "blur", 1, 40, 10)? as usize;
    let feather = f_range(RADIAL_BOKEH, p, "feather", 5.0, 100.0, 45.0)? / 100.0;
    let id = crate::commands::layer_param(s, p)?;

    s.edit("Radial Bokeh", |doc: &mut Document, _| {
        let (canvas, fmt, src) = read_active_canvas_rgba(doc, id)?;
        let r = rect_params(RADIAL_BOKEH, p, canvas)?;
        let (w, h) = (canvas.width() as usize, canvas.height() as usize);
        let cx = (r.x0 + r.x1) as f32 * 0.5;
        let cy = (r.y0 + r.y1) as f32 * 0.5;
        let rx = (r.width() as f32 * 0.5).max(2.0);
        let ry = (r.height() as f32 * 0.5).max(2.0);
        let inner = (1.0 - feather * 0.65).clamp(0.15, 0.95);

        let blurred = box_blur_rgba(&src, w, h, blur);
        let blurred2 = box_blur_rgba(&blurred, w, h, (blur / 2).max(1));
        let mut dst = src;
        for y in 0..h {
            let ny = ((y as f32 + 0.5) - cy) / ry;
            for x in 0..w {
                let nx = ((x as f32 + 0.5) - cx) / rx;
                let d = nx.hypot(ny);
                let t = ((d - inner) / (1.15 - inner).max(0.05)).clamp(0.0, 1.0);
                let k = t * t * (3.0 - 2.0 * t);
                let b_px = blurred2[y * w + x];
                let d_px = &mut dst[y * w + x];
                for c in 0..4 {
                    d_px[c] = d_px[c] + (b_px[c] - d_px[c]) * k;
                }
            }
        }
        write_layer_rgba(doc, id, canvas, fmt, &dst)
    })?;
    Ok(json!({"layer": id.0, "blur": blur}))
}

// 10. Sky Graduated Filter (GND) Tool
fn run_sky_grad_filter(s: &mut Session, p: &Value) -> Result<Value> {
    ensure_object(SKY_GRAD_FILTER, p)?;
    let exposure = f_range(SKY_GRAD_FILTER, p, "exposure", -100.0, 100.0, -45.0)? / 100.0;
    let tint = parse_color(SKY_GRAD_FILTER, p, "tint", [0.22, 0.52, 0.88, 1.0])?;
    let tint_strength = f_range(SKY_GRAD_FILTER, p, "tintStrength", 0.0, 100.0, 25.0)? / 100.0;
    let id = crate::commands::layer_param(s, p)?;

    s.edit("Sky Graduated Filter", |doc: &mut Document, _| {
        let (canvas, fmt, mut rgba) = read_active_canvas_rgba(doc, id)?;
        let (w, h) = (canvas.width() as usize, canvas.height() as usize);
        let x0 = f_range(SKY_GRAD_FILTER, p, "x0", -50_000.0, 50_000.0, 0.0)?;
        let y0 = f_range(SKY_GRAD_FILTER, p, "y0", -50_000.0, 50_000.0, h as f32 * 0.45)?;
        let x1 = f_range(SKY_GRAD_FILTER, p, "x1", -50_000.0, 50_000.0, w as f32)?;
        let y1 = f_range(SKY_GRAD_FILTER, p, "y1", -50_000.0, 50_000.0, h as f32 * 0.45)?;
        let span = f_range(SKY_GRAD_FILTER, p, "span", 2.0, 10_000.0, (h as f32 * 0.25).max(4.0))?;
        let dx = x1 - x0;
        let dy = y1 - y0;
        let len = dx.hypot(dy);
        if len < 1.0 {
            return Err(bad(SKY_GRAD_FILTER, "horizon endpoints must be distinct"));
        }
        // Normal pointing upward (toward sky for left-to-right horizon)
        let (nx, ny) = (dy / len, -dx / len);
        let gain = 2.0f32.powf(exposure * 1.6);

        for y in 0..h {
            let py = y as f32 + 0.5;
            for x in 0..w {
                let px = x as f32 + 0.5;
                let signed = (px - x0) * nx + (py - y0) * ny;
                let t = ((signed + span * 0.5) / span).clamp(0.0, 1.0);
                let k = t * t * (3.0 - 2.0 * t);
                let slot = &mut rgba[y * w + x];
                for c in 0..3 {
                    let exposed = slot[c] * (1.0 + (gain - 1.0) * k);
                    let tinted = exposed * (1.0 - tint_strength * k) + exposed * tint[c] * 1.25 * (tint_strength * k);
                    slot[c] = tinted.clamp(0.0, 1.0);
                }
            }
        }
        write_layer_rgba(doc, id, canvas, fmt, &rgba)
    })?;
    Ok(json!({"layer": id.0, "exposure": exposure}))
}

pub(super) fn specs() -> Vec<CommandSpec> {
    vec![
        CommandSpec {
            id: SPOTLIGHT_CONE,
            label: "Spotlight Cone",
            menu: &[],
            shortcut: None,
            params: r##"{"sx":f32,"sy":f32,"tx":f32,"ty":f32,"spread":5..85=32,"intensity":0..100=65,"ambient":0..100=45,"color":color=#FFF5E0}"##,
            enabled: has_active_layer,
            run: run_spotlight_cone,
            journal: true,
        },
        CommandSpec {
            id: SUNBURST_GLOW,
            label: "Sunburst Glow",
            menu: &[],
            shortcut: None,
            params: r##"{"cx":f32,"cy":f32,"radius":4..20000=240,"intensity":0..100=60,"rays":0..32=12,"color":color=#FFE09E}"##,
            enabled: has_active_layer,
            run: run_sunburst_glow,
            journal: true,
        },
        CommandSpec {
            id: TILT_SHIFT_BAND,
            label: "Tilt-Shift Band",
            menu: &[],
            shortcut: None,
            params: r##"{"x0":f32,"y0":f32,"x1":f32,"y1":f32,"bandWidth":2..10000=120,"blur":1..40=10,"feather":5..100=50}"##,
            enabled: has_active_layer,
            run: run_tilt_shift_band,
            journal: true,
        },
        CommandSpec {
            id: RADIAL_BOKEH,
            label: "Radial Bokeh",
            menu: &[],
            shortcut: None,
            params: r##"{"x0":i32,"y0":i32,"x1":i32,"y1":i32,"blur":1..40=10,"feather":5..100=45}"##,
            enabled: has_active_layer,
            run: run_radial_bokeh,
            journal: true,
        },
        CommandSpec {
            id: SKY_GRAD_FILTER,
            label: "Sky Graduated Filter",
            menu: &[],
            shortcut: None,
            params: r##"{"x0":f32,"y0":f32,"x1":f32,"y1":f32,"span":2..10000=140,"exposure":-100..100=-45,"tint":color=#3885E0,"tintStrength":0..100=25}"##,
            enabled: has_active_layer,
            run: run_sky_grad_filter,
            journal: true,
        },
    ]
}
