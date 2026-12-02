//! Tools 11–15: Privacy Redaction & Callout Handle Commands
//! (`pixelateBox`, `blurRedactBox`, `magnifierCallout`, `calloutArrow`, `stepBadge`).

use photocraft_doc::Document;
use serde_json::{Value, json};

use super::{
    BLUR_REDACT_BOX, CALLOUT_ARROW, MAGNIFIER_CALLOUT, MAX_PIXELS, PIXELATE_BOX, STEP_BADGE, bad, blend_over, box_blur_rgba, ensure_object, f_range,
    has_active_layer, has_doc, i_range, parse_color, push_overlay_layer, read_active_canvas_rgba, rect_params, sample_bilinear_rgba, write_layer_rgba,
};
use crate::commands::CommandSpec;
use crate::{EngineError, Result, Session};

// 11. Pixelate Censor Box Tool
fn run_pixelate_box(s: &mut Session, p: &Value) -> Result<Value> {
    ensure_object(PIXELATE_BOX, p)?;
    let cell = i_range(PIXELATE_BOX, p, "cellSize", 2, 128, 12)? as usize;
    let id = crate::commands::layer_param(s, p)?;

    s.edit("Pixelate Box", |doc: &mut Document, _| {
        let (canvas, fmt, mut rgba) = read_active_canvas_rgba(doc, id)?;
        let r = rect_params(PIXELATE_BOX, p, canvas)?;
        let (w, h) = (canvas.width() as usize, canvas.height() as usize);
        let x0 = r.x0.clamp(0, w as i32) as usize;
        let y0 = r.y0.clamp(0, h as i32) as usize;
        let x1 = r.x1.clamp(0, w as i32) as usize;
        let y1 = r.y1.clamp(0, h as i32) as usize;

        let mut by = y0;
        while by < y1 {
            let bh = (by + cell).min(y1);
            let mut bx = x0;
            while bx < x1 {
                let bw = (bx + cell).min(x1);
                let mut avg = [0.0f32; 4];
                let mut n = 0usize;
                for y in by..bh {
                    for x in bx..bw {
                        let px = rgba[y * w + x];
                        for (a, &v) in avg.iter_mut().zip(px.iter()) {
                            *a += v;
                        }
                        n += 1;
                    }
                }
                if n > 0 {
                    let inv = 1.0 / n as f32;
                    let col = [avg[0] * inv, avg[1] * inv, avg[2] * inv, avg[3] * inv];
                    for y in by..bh {
                        for x in bx..bw {
                            rgba[y * w + x] = col;
                        }
                    }
                }
                bx = bw;
            }
            by = bh;
        }
        write_layer_rgba(doc, id, canvas, fmt, &rgba)
    })?;
    Ok(json!({"layer": id.0, "cellSize": cell}))
}

fn rounded_box_sdf(px: f32, py: f32, r: photocraft_geom::Rect, radius: f32) -> f32 {
    let cx = (r.x0 + r.x1) as f32 * 0.5;
    let cy = (r.y0 + r.y1) as f32 * 0.5;
    let hx = (r.width() as f32 * 0.5 - radius).max(0.0);
    let hy = (r.height() as f32 * 0.5 - radius).max(0.0);
    let qx = (px - cx).abs() - hx;
    let qy = (py - cy).abs() - hy;
    qx.max(0.0).hypot(qy.max(0.0)) + qx.max(qy).min(0.0) - radius
}

// 12. Frosted Blur Redact Box Tool
fn run_blur_redact_box(s: &mut Session, p: &Value) -> Result<Value> {
    ensure_object(BLUR_REDACT_BOX, p)?;
    let blur = i_range(BLUR_REDACT_BOX, p, "blur", 2, 48, 14)? as usize;
    let corner_r = f_range(BLUR_REDACT_BOX, p, "cornerRadius", 0.0, 200.0, 8.0)?;
    let frost = f_range(BLUR_REDACT_BOX, p, "frost", 0.0, 60.0, 12.0)? / 100.0;
    let id = crate::commands::layer_param(s, p)?;

    s.edit("Blur Redact Box", |doc: &mut Document, _| {
        let (canvas, fmt, mut rgba) = read_active_canvas_rgba(doc, id)?;
        let r = rect_params(BLUR_REDACT_BOX, p, canvas)?;
        let (w, h) = (canvas.width() as usize, canvas.height() as usize);
        let b1 = box_blur_rgba(&rgba, w, h, blur);
        let b2 = box_blur_rgba(&b1, w, h, (blur / 2).max(1));
        let rad = corner_r.min(r.width().min(r.height()) as f32 * 0.5);

        for y in 0..h {
            let py = y as f32 + 0.5;
            for x in 0..w {
                let px = x as f32 + 0.5;
                let sdf = rounded_box_sdf(px, py, r, rad);
                let cov = (0.5 - sdf).clamp(0.0, 1.0);
                if cov > 1e-4 {
                    let mut blurred = b2[y * w + x];
                    for ch in blurred.iter_mut().take(3) {
                        *ch = (*ch + (1.0 - *ch) * frost).clamp(0.0, 1.0);
                    }
                    let dst = &mut rgba[y * w + x];
                    for c in 0..4 {
                        dst[c] = dst[c] + (blurred[c] - dst[c]) * cov;
                    }
                }
            }
        }
        write_layer_rgba(doc, id, canvas, fmt, &rgba)
    })?;
    Ok(json!({"layer": id.0, "blur": blur}))
}

fn dist_to_segment(px: f32, py: f32, ax: f32, ay: f32, bx: f32, by: f32) -> f32 {
    let vx = bx - ax;
    let vy = by - ay;
    let len2 = vx * vx + vy * vy;
    if len2 < 1e-5 {
        return (px - ax).hypot(py - ay);
    }
    let t = (((px - ax) * vx + (py - ay) * vy) / len2).clamp(0.0, 1.0);
    (px - (ax + t * vx)).hypot(py - (ay + t * vy))
}

// 13. Magnifier Callout Loupe Tool
fn run_magnifier_callout(s: &mut Session, p: &Value) -> Result<Value> {
    ensure_object(MAGNIFIER_CALLOUT, p)?;
    let zoom = f_range(MAGNIFIER_CALLOUT, p, "zoom", 1.2, 8.0, 2.5)?;
    let border_col = parse_color(MAGNIFIER_CALLOUT, p, "borderColor", [0.19, 0.63, 0.95, 1.0])?;
    let mut layer_out = 0u64;

    s.edit("Magnifier Callout", |doc: &mut Document, active| {
        let (w, h) = (doc.size.width as usize, doc.size.height as usize);
        if u64::from(doc.size.width) * u64::from(doc.size.height) > MAX_PIXELS {
            return Err(EngineError::Other("canvas exceeds safety limit".into()));
        }
        let flat = photocraft_compose::flatten_to_surface(doc, doc.pixel_format(), None);
        let mut comp = vec![[0.0f32; 4]; w * h];
        flat.read_rgba_into(doc.bounds(), &mut comp);

        let sx = f_range(MAGNIFIER_CALLOUT, p, "sx", -50_000.0, 50_000.0, w as f32 * 0.35)?;
        let sy = f_range(MAGNIFIER_CALLOUT, p, "sy", -50_000.0, 50_000.0, h as f32 * 0.45)?;
        let lx = f_range(MAGNIFIER_CALLOUT, p, "lx", -50_000.0, 50_000.0, w as f32 * 0.68)?;
        let ly = f_range(MAGNIFIER_CALLOUT, p, "ly", -50_000.0, 50_000.0, h as f32 * 0.35)?;
        let rad = f_range(MAGNIFIER_CALLOUT, p, "radius", 8.0, 5_000.0, (w.min(h) as f32 * 0.16).max(12.0))?;
        let src_rad = (rad / zoom).max(4.0);

        let mut overlay = vec![[0.0f32; 4]; w * h];
        for y in 0..h {
            let py = y as f32 + 0.5;
            for x in 0..w {
                let px = x as f32 + 0.5;
                let mut out = [0.0f32; 4];
                // Connector line & source ring
                let d_src = ((px - sx).hypot(py - sy) - src_rad).abs();
                if d_src < 1.8 {
                    let a = (1.8 - d_src).clamp(0.0, 1.0);
                    blend_over(&mut out, [border_col[0], border_col[1], border_col[2], a * 0.9]);
                }
                let d_seg = dist_to_segment(px, py, sx, sy, lx, ly);
                let d_loupe = (px - lx).hypot(py - ly);
                if d_seg < 1.4 && d_loupe > rad && (px - sx).hypot(py - sy) > src_rad {
                    let a = (1.4 - d_seg).clamp(0.0, 1.0);
                    blend_over(&mut out, [border_col[0], border_col[1], border_col[2], a * 0.85]);
                }
                // Drop shadow behind loupe
                let d_sh = (px - (lx + 3.0)).hypot(py - (ly + 4.0)) - rad;
                if d_sh < 6.0 && d_loupe > rad {
                    let sh_a = ((6.0 - d_sh) / 6.0).clamp(0.0, 1.0).powi(2) * 0.45;
                    blend_over(&mut out, [0.0, 0.0, 0.0, sh_a]);
                }
                // Zoomed interior + crisp ring
                if d_loupe <= rad + 2.5 {
                    if d_loupe <= rad {
                        let qx = sx + (px - lx) / zoom - 0.5;
                        let qy = sy + (py - ly) / zoom - 0.5;
                        let mut z_px = sample_bilinear_rgba(&comp, w, h, qx, qy);
                        z_px[3] = 1.0;
                        blend_over(&mut out, z_px);
                    }
                    let ring_d = (d_loupe - rad).abs();
                    if ring_d < 2.4 {
                        let a = (2.4 - ring_d).clamp(0.0, 1.0);
                        blend_over(&mut out, [border_col[0], border_col[1], border_col[2], a]);
                    }
                }
                overlay[y * w + x] = out;
            }
        }
        layer_out = push_overlay_layer(doc, active, "Magnifier Callout", &overlay);
        Ok(())
    })?;
    Ok(json!({"layer": layer_out, "zoom": zoom}))
}

struct ArrowCurve {
    p0: [f32; 2],
    ctrl: [f32; 2],
    p1: [f32; 2],
}

impl ArrowCurve {
    fn eval(&self, t: f32) -> [f32; 2] {
        let u = 1.0 - t;
        [
            u * u * self.p0[0] + 2.0 * u * t * self.ctrl[0] + t * t * self.p1[0],
            u * u * self.p0[1] + 2.0 * u * t * self.ctrl[1] + t * t * self.p1[1],
        ]
    }
}

// 14. Callout Arrow Pointer Tool
fn run_callout_arrow(s: &mut Session, p: &Value) -> Result<Value> {
    ensure_object(CALLOUT_ARROW, p)?;
    let thickness = f_range(CALLOUT_ARROW, p, "thickness", 1.5, 32.0, 4.0)?;
    let bend = f_range(CALLOUT_ARROW, p, "bend", -400.0, 400.0, 0.0)?;
    let color = parse_color(CALLOUT_ARROW, p, "color", [0.19, 0.63, 0.95, 1.0])?;
    let mut layer_out = 0u64;

    s.edit("Callout Arrow", |doc: &mut Document, active| {
        let (w, h) = (doc.size.width as usize, doc.size.height as usize);
        if u64::from(doc.size.width) * u64::from(doc.size.height) > MAX_PIXELS {
            return Err(EngineError::Other("canvas exceeds safety limit".into()));
        }
        let x0 = f_range(CALLOUT_ARROW, p, "x0", -50_000.0, 50_000.0, w as f32 * 0.2)?;
        let y0 = f_range(CALLOUT_ARROW, p, "y0", -50_000.0, 50_000.0, h as f32 * 0.75)?;
        let x1 = f_range(CALLOUT_ARROW, p, "x1", -50_000.0, 50_000.0, w as f32 * 0.65)?;
        let y1 = f_range(CALLOUT_ARROW, p, "y1", -50_000.0, 50_000.0, h as f32 * 0.3)?;
        let dx = x1 - x0;
        let dy = y1 - y0;
        let len = dx.hypot(dy);
        if len < 2.0 {
            return Err(bad(CALLOUT_ARROW, "arrow endpoints must be distinct"));
        }
        let (nx, ny) = (-dy / len, dx / len);
        let curve = ArrowCurve {
            p0: [x0, y0],
            ctrl: [(x0 + x1) * 0.5 + nx * bend, (y0 + y1) * 0.5 + ny * bend],
            p1: [x1, y1],
        };
        // Tangent at arrow tip (t = 1)
        let tx = x1 - curve.ctrl[0];
        let ty = y1 - curve.ctrl[1];
        let tlen = tx.hypot(ty).max(1e-3);
        let (ux, uy) = (tx / tlen, ty / tlen);
        let head_len = (thickness * 3.8).max(10.0);
        let wing_a = [x1 - ux * head_len + (-uy) * head_len * 0.62, y1 - uy * head_len + ux * head_len * 0.62];
        let wing_b = [x1 - ux * head_len - (-uy) * head_len * 0.62, y1 - uy * head_len - ux * head_len * 0.62];

        let mut samples = Vec::with_capacity(49);
        for i in 0..=48 {
            samples.push(curve.eval(i as f32 / 48.0));
        }

        let mut overlay = vec![[0.0f32; 4]; w * h];
        let half_t = thickness * 0.5;
        for y in 0..h {
            let py = y as f32 + 0.5;
            for x in 0..w {
                let px = x as f32 + 0.5;
                let mut min_d = dist_to_segment(px, py, x1, y1, wing_a[0], wing_a[1]).min(dist_to_segment(px, py, x1, y1, wing_b[0], wing_b[1]));
                for seg in samples.windows(2) {
                    min_d = min_d.min(dist_to_segment(px, py, seg[0][0], seg[0][1], seg[1][0], seg[1][1]));
                }
                if min_d <= half_t + 2.5 {
                    let mut out = [0.0f32; 4];
                    let sh = ((half_t + 2.5 - min_d) / 2.5).clamp(0.0, 1.0) * 0.35;
                    blend_over(&mut out, [0.0, 0.0, 0.0, sh]);
                    let fg = (half_t + 0.8 - min_d).clamp(0.0, 1.0);
                    blend_over(&mut out, [color[0], color[1], color[2], fg * color[3]]);
                    overlay[y * w + x] = out;
                }
            }
        }
        layer_out = push_overlay_layer(doc, active, "Callout Arrow", &overlay);
        Ok(())
    })?;
    Ok(json!({"layer": layer_out}))
}

fn digit_bitmap(d: u8) -> [u8; 7] {
    match d {
        0 => [0b01110, 0b10001, 0b10011, 0b10101, 0b11001, 0b10001, 0b01110],
        1 => [0b00100, 0b01100, 0b00100, 0b00100, 0b00100, 0b00100, 0b01110],
        2 => [0b01110, 0b10001, 0b00001, 0b00110, 0b01000, 0b10000, 0b11111],
        3 => [0b11110, 0b00001, 0b00001, 0b01110, 0b00001, 0b00001, 0b11110],
        4 => [0b00010, 0b00110, 0b01010, 0b10010, 0b11111, 0b00010, 0b00010],
        5 => [0b11111, 0b10000, 0b11110, 0b00001, 0b00001, 0b10001, 0b01110],
        6 => [0b00110, 0b01000, 0b10000, 0b11110, 0b10001, 0b10001, 0b01110],
        7 => [0b11111, 0b00001, 0b00010, 0b00100, 0b01000, 0b01000, 0b01000],
        8 => [0b01110, 0b10001, 0b10001, 0b01110, 0b10001, 0b10001, 0b01110],
        _ => [0b01110, 0b10001, 0b10001, 0b01111, 0b00001, 0b00010, 0b01100],
    }
}

fn sample_number_glyph(text: &str, px: f32, py: f32, cx: f32, cy: f32, scale: f32) -> bool {
    let digits: Vec<u8> = text.bytes().filter(u8::is_ascii_digit).map(|b| b - b'0').collect();
    if digits.is_empty() || scale < 0.5 {
        return false;
    }
    let total_cols = digits.len() * 6 - 1;
    let gw = total_cols as f32 * scale;
    let gh = 7.0 * scale;
    let gx = ((px - (cx - gw * 0.5)) / scale).floor() as isize;
    let gy = ((py - (cy - gh * 0.5)) / scale).floor() as isize;
    if !(0..total_cols as isize).contains(&gx) || !(0..7).contains(&gy) {
        return false;
    }
    let d_idx = (gx / 6) as usize;
    let col = (gx % 6) as usize;
    if col >= 5 {
        return false;
    }
    let Some(&d) = digits.get(d_idx) else { return false };
    (digit_bitmap(d)[gy as usize] >> (4 - col)) & 1 == 1
}

// 15. Numbered Step Badge Tool
fn run_step_badge(s: &mut Session, p: &Value) -> Result<Value> {
    ensure_object(STEP_BADGE, p)?;
    let num = i_range(STEP_BADGE, p, "number", 1, 99, 1)?;
    let color = parse_color(STEP_BADGE, p, "color", [0.19, 0.63, 0.95, 1.0])?;
    let mut layer_out = 0u64;

    s.edit("Step Badge", |doc: &mut Document, active| {
        let (w, h) = (doc.size.width as usize, doc.size.height as usize);
        if u64::from(doc.size.width) * u64::from(doc.size.height) > MAX_PIXELS {
            return Err(EngineError::Other("canvas exceeds safety limit".into()));
        }
        let cx = f_range(STEP_BADGE, p, "cx", -50_000.0, 50_000.0, w as f32 * 0.5)?;
        let cy = f_range(STEP_BADGE, p, "cy", -50_000.0, 50_000.0, h as f32 * 0.5)?;
        let radius = f_range(STEP_BADGE, p, "radius", 6.0, 500.0, 18.0)?;
        let label = num.to_string();
        let glyph_scale = (radius * 0.14).max(1.0);

        let mut overlay = vec![[0.0f32; 4]; w * h];
        for y in 0..h {
            let py = y as f32 + 0.5;
            for x in 0..w {
                let px = x as f32 + 0.5;
                let d = (px - cx).hypot(py - cy);
                let d_sh = (px - (cx + 2.0)).hypot(py - (cy + 3.0));
                if d <= radius + 4.0 || d_sh <= radius + 3.0 {
                    let mut out = [0.0f32; 4];
                    if d_sh <= radius + 3.0 {
                        let sh = ((radius + 3.0 - d_sh) / 3.5).clamp(0.0, 1.0) * 0.4;
                        blend_over(&mut out, [0.0, 0.0, 0.0, sh]);
                    }
                    if d <= radius + 1.0 {
                        let fill_a = (radius + 0.6 - d).clamp(0.0, 1.0);
                        blend_over(&mut out, [color[0], color[1], color[2], fill_a]);
                        let ring_d = (d - (radius - 1.2)).abs();
                        if ring_d < 1.2 {
                            blend_over(&mut out, [1.0, 1.0, 1.0, (1.2 - ring_d).clamp(0.0, 1.0) * 0.9]);
                        }
                        if d < radius - 2.0 && sample_number_glyph(&label, px, py, cx, cy, glyph_scale) {
                            blend_over(&mut out, [1.0, 1.0, 1.0, 1.0]);
                        }
                    }
                    overlay[y * w + x] = out;
                }
            }
        }
        layer_out = push_overlay_layer(doc, active, format!("Badge #{num}"), &overlay);
        Ok(())
    })?;
    Ok(json!({"layer": layer_out, "number": num}))
}

pub(super) fn specs() -> Vec<CommandSpec> {
    vec![
        CommandSpec {
            id: PIXELATE_BOX,
            label: "Pixelate Box",
            menu: &[],
            shortcut: None,
            params: r##"{"x0":i32,"y0":i32,"x1":i32,"y1":i32,"cellSize":2..128=12}"##,
            enabled: has_active_layer,
            run: run_pixelate_box,
            journal: true,
        },
        CommandSpec {
            id: BLUR_REDACT_BOX,
            label: "Blur Redact Box",
            menu: &[],
            shortcut: None,
            params: r##"{"x0":i32,"y0":i32,"x1":i32,"y1":i32,"blur":2..48=14,"cornerRadius":0..200=8,"frost":0..60=12}"##,
            enabled: has_active_layer,
            run: run_blur_redact_box,
            journal: true,
        },
        CommandSpec {
            id: MAGNIFIER_CALLOUT,
            label: "Magnifier Callout",
            menu: &[],
            shortcut: None,
            params: r##"{"sx":f32,"sy":f32,"lx":f32,"ly":f32,"radius":8..5000=64,"zoom":1.2..8=2.5,"borderColor":color=#31A1F3}"##,
            enabled: has_doc,
            run: run_magnifier_callout,
            journal: true,
        },
        CommandSpec {
            id: CALLOUT_ARROW,
            label: "Callout Arrow",
            menu: &[],
            shortcut: None,
            params: r##"{"x0":f32,"y0":f32,"x1":f32,"y1":f32,"bend":-400..400=0,"thickness":1.5..32=4,"color":color=#31A1F3}"##,
            enabled: has_doc,
            run: run_callout_arrow,
            journal: true,
        },
        CommandSpec {
            id: STEP_BADGE,
            label: "Step Badge",
            menu: &[],
            shortcut: None,
            params: r##"{"cx":f32,"cy":f32,"radius":6..500=18,"number":1..99=1,"color":color=#31A1F3}"##,
            enabled: has_doc,
            run: run_step_badge,
            journal: true,
        },
    ]
}
