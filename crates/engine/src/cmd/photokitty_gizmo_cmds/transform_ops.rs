//! Tools 1–5: Transform & Geometry Handle Commands
//! (`rotateRing`, `skewShear`, `cornerPin`, `mirrorAxis`, `stepRepeat`).

use photocraft_doc::{Document, Layer, LayerContent};
use serde_json::{Value, json};

use super::{
    CORNER_PIN, MAX_PIXELS, MIRROR_AXIS, ROTATE_RING, SKEW_SHEAR, STEP_REPEAT, bad, blend_over, bool_param, choice_param, ensure_object, f_range,
    has_active_layer, i_range, read_active_canvas_rgba, rect_params, sample_bilinear_rgba, surface_from_rgba, write_layer_rgba,
};
use crate::commands::CommandSpec;
use crate::{EngineError, Result, Session};

// 1. Rotate Ring Tool
fn run_rotate_ring(s: &mut Session, p: &Value) -> Result<Value> {
    ensure_object(ROTATE_RING, p)?;
    let angle_deg = f_range(ROTATE_RING, p, "angle", -360.0, 360.0, 0.0)?;
    let id = crate::commands::layer_param(s, p)?;

    s.edit("Rotate Ring", |doc: &mut Document, _| {
        let (canvas, fmt, src) = read_active_canvas_rgba(doc, id)?;
        let (w, h) = (canvas.width() as usize, canvas.height() as usize);
        let cx = f_range(ROTATE_RING, p, "cx", -50_000.0, 50_000.0, w as f32 * 0.5)?;
        let cy = f_range(ROTATE_RING, p, "cy", -50_000.0, 50_000.0, h as f32 * 0.5)?;
        let rad = (-angle_deg).to_radians();
        let (cos_a, sin_a) = (rad.cos(), rad.sin());
        let mut dst = vec![[0.0f32; 4]; w * h];
        for y in 0..h {
            let dy = (y as f32 + 0.5) - cy;
            for x in 0..w {
                let dx = (x as f32 + 0.5) - cx;
                let sx = cx + dx * cos_a - dy * sin_a - 0.5;
                let sy = cy + dx * sin_a + dy * cos_a - 0.5;
                dst[y * w + x] = sample_bilinear_rgba(&src, w, h, sx, sy);
            }
        }
        write_layer_rgba(doc, id, canvas, fmt, &dst)
    })?;
    Ok(json!({"layer": id.0, "angle": angle_deg}))
}

// 2. Skew Shear Tool
fn run_skew_shear(s: &mut Session, p: &Value) -> Result<Value> {
    ensure_object(SKEW_SHEAR, p)?;
    let shear_x_deg = f_range(SKEW_SHEAR, p, "shearX", -70.0, 70.0, 15.0)?;
    let shear_y_deg = f_range(SKEW_SHEAR, p, "shearY", -70.0, 70.0, 0.0)?;
    let id = crate::commands::layer_param(s, p)?;

    s.edit("Skew & Shear", |doc: &mut Document, _| {
        let (canvas, fmt, src) = read_active_canvas_rgba(doc, id)?;
        let r = rect_params(SKEW_SHEAR, p, canvas)?;
        let (w, h) = (canvas.width() as usize, canvas.height() as usize);
        let cx = (r.x0 + r.x1) as f32 * 0.5;
        let cy = (r.y0 + r.y1) as f32 * 0.5;
        let shx = shear_x_deg.to_radians().tan();
        let shy = shear_y_deg.to_radians().tan();
        let det = 1.0 - shx * shy;
        if det.abs() < 1e-4 {
            return Err(bad(SKEW_SHEAR, "shear angles are singular"));
        }
        let mut dst = vec![[0.0f32; 4]; w * h];
        for y in 0..h {
            let dy = (y as f32 + 0.5) - cy;
            for x in 0..w {
                let dx = (x as f32 + 0.5) - cx;
                let sx = cx + (dx - shx * dy) / det - 0.5;
                let sy = cy + (dy - shy * dx) / det - 0.5;
                dst[y * w + x] = sample_bilinear_rgba(&src, w, h, sx, sy);
            }
        }
        write_layer_rgba(doc, id, canvas, fmt, &dst)
    })?;
    Ok(json!({"layer": id.0, "shearX": shear_x_deg, "shearY": shear_y_deg}))
}

fn read_pt2(cmd: &str, p: &Value, key: &str, default: [f32; 2]) -> Result<[f32; 2]> {
    match p.get(key) {
        None | Some(Value::Null) => Ok(default),
        Some(Value::Array(arr)) if arr.len() == 2 => {
            let x = arr[0].as_f64().filter(|v| v.is_finite()).ok_or_else(|| bad(cmd, format!("{key}[0] must be finite")))? as f32;
            let y = arr[1].as_f64().filter(|v| v.is_finite()).ok_or_else(|| bad(cmd, format!("{key}[1] must be finite")))? as f32;
            Ok([x.clamp(-50_000.0, 50_000.0), y.clamp(-50_000.0, 50_000.0)])
        }
        _ => Err(bad(cmd, format!("{key} must be [x, y]"))),
    }
}

/// Solve 8x8 linear system `a * x = b` via Gaussian elimination with partial pivoting.
fn solve8(mut a: [[f64; 9]; 8]) -> Option<[f64; 8]> {
    for col in 0..8 {
        let mut piv = col;
        for row in (col + 1)..8 {
            if a[row][col].abs() > a[piv][col].abs() {
                piv = row;
            }
        }
        if a[piv][col].abs() < 1e-10 {
            return None;
        }
        a.swap(col, piv);
        let div = a[col][col];
        for v in &mut a[col][col..=8] {
            *v /= div;
        }
        for row in 0..8 {
            if row != col {
                let factor = a[row][col];
                let piv_row = a[col];
                for c in col..=8 {
                    a[row][c] -= factor * piv_row[c];
                }
            }
        }
    }
    let mut out = [0.0f64; 8];
    for (i, slot) in out.iter_mut().enumerate() {
        *slot = a[i][8];
    }
    Some(out)
}

/// Compute inverse homography mapping destination quad `q` (`TL, TR, BR, BL`) -> unit square `(0..w, 0..h)`.
fn quad_to_rect_homography(q: [[f32; 2]; 4], w: f32, h: f32) -> Option<[f64; 8]> {
    let dst = [[0.0, 0.0], [f64::from(w), 0.0], [f64::from(w), f64::from(h)], [0.0, f64::from(h)]];
    let mut mat = [[0.0f64; 9]; 8];
    for i in 0..4 {
        let (x, y) = (f64::from(q[i][0]), f64::from(q[i][1]));
        let (u, v) = (dst[i][0], dst[i][1]);
        mat[i * 2] = [x, y, 1.0, 0.0, 0.0, 0.0, -x * u, -y * u, u];
        mat[i * 2 + 1] = [0.0, 0.0, 0.0, x, y, 1.0, -x * v, -y * v, v];
    }
    solve8(mat)
}

// 3. Corner Pin (4-Point Perspective) Tool
fn run_corner_pin(s: &mut Session, p: &Value) -> Result<Value> {
    ensure_object(CORNER_PIN, p)?;
    let id = crate::commands::layer_param(s, p)?;

    s.edit("Corner Pin Perspective", |doc: &mut Document, _| {
        let (canvas, fmt, src) = read_active_canvas_rgba(doc, id)?;
        let (w, h) = (canvas.width() as usize, canvas.height() as usize);
        let tl = read_pt2(CORNER_PIN, p, "tl", [0.0, 0.0])?;
        let tr = read_pt2(CORNER_PIN, p, "tr", [w as f32, 0.0])?;
        let br = read_pt2(CORNER_PIN, p, "br", [w as f32, h as f32])?;
        let bl = read_pt2(CORNER_PIN, p, "bl", [0.0, h as f32])?;
        let hom = quad_to_rect_homography([tl, tr, br, bl], w as f32, h as f32).ok_or_else(|| bad(CORNER_PIN, "degenerate corner quad"))?;

        let mut dst = vec![[0.0f32; 4]; w * h];
        for y in 0..h {
            let py = f64::from(y as u32) + 0.5;
            for x in 0..w {
                let px = f64::from(x as u32) + 0.5;
                let denom = hom[6] * px + hom[7] * py + 1.0;
                if denom.abs() > 1e-6 {
                    let u = ((hom[0] * px + hom[1] * py + hom[2]) / denom) as f32 - 0.5;
                    let v = ((hom[3] * px + hom[4] * py + hom[5]) / denom) as f32 - 0.5;
                    dst[y * w + x] = sample_bilinear_rgba(&src, w, h, u, v);
                }
            }
        }
        write_layer_rgba(doc, id, canvas, fmt, &dst)
    })?;
    Ok(json!({"layer": id.0}))
}

// 4. Mirror Axis Tool
fn run_mirror_axis(s: &mut Session, p: &Value) -> Result<Value> {
    ensure_object(MIRROR_AXIS, p)?;
    let mode = choice_param(MIRROR_AXIS, p, "mode", &["symmetry", "flip"], "symmetry")?;
    let id = crate::commands::layer_param(s, p)?;

    s.edit("Mirror Axis", |doc: &mut Document, _| {
        let (canvas, fmt, src) = read_active_canvas_rgba(doc, id)?;
        let (w, h) = (canvas.width() as usize, canvas.height() as usize);
        let x0 = f_range(MIRROR_AXIS, p, "x0", -50_000.0, 50_000.0, w as f32 * 0.5)?;
        let y0 = f_range(MIRROR_AXIS, p, "y0", -50_000.0, 50_000.0, 0.0)?;
        let x1 = f_range(MIRROR_AXIS, p, "x1", -50_000.0, 50_000.0, w as f32 * 0.5)?;
        let y1 = f_range(MIRROR_AXIS, p, "y1", -50_000.0, 50_000.0, h as f32)?;
        let dx = x1 - x0;
        let dy = y1 - y0;
        let len = dx.hypot(dy);
        if len < 1.0 {
            return Err(bad(MIRROR_AXIS, "mirror axis endpoints must be distinct"));
        }
        let (ux, uy) = (dx / len, dy / len);
        let (nx, ny) = (-uy, ux);
        let mut dst = vec![[0.0f32; 4]; w * h];
        for y in 0..h {
            let py = y as f32 + 0.5;
            for x in 0..w {
                let px = x as f32 + 0.5;
                let signed_d = (px - x0) * nx + (py - y0) * ny;
                if mode == "symmetry" && signed_d <= 0.0 {
                    dst[y * w + x] = src[y * w + x];
                } else {
                    let rx = px - 2.0 * signed_d * nx - 0.5;
                    let ry = py - 2.0 * signed_d * ny - 0.5;
                    dst[y * w + x] = sample_bilinear_rgba(&src, w, h, rx, ry);
                }
            }
        }
        write_layer_rgba(doc, id, canvas, fmt, &dst)
    })?;
    Ok(json!({"layer": id.0, "mode": mode}))
}

// 5. Step & Repeat Array Tool
fn run_step_repeat(s: &mut Session, p: &Value) -> Result<Value> {
    ensure_object(STEP_REPEAT, p)?;
    let dx = i_range(STEP_REPEAT, p, "dx", -4096, 4096, 32)?;
    let dy = i_range(STEP_REPEAT, p, "dy", -4096, 4096, 0)?;
    let count = i_range(STEP_REPEAT, p, "count", 1, 24, 3)? as usize;
    let fade = bool_param(STEP_REPEAT, p, "fadeOpacity", false)?;
    let new_layer = bool_param(STEP_REPEAT, p, "newLayer", false)?;
    let id = crate::commands::layer_param(s, p)?;

    let mut out_layer = id.0;
    s.edit("Step & Repeat Array", |doc: &mut Document, active| {
        let (canvas, fmt, src) = read_active_canvas_rgba(doc, id)?;
        let (w, h) = (canvas.width() as usize, canvas.height() as usize);
        if u64::from(canvas.width()) * u64::from(canvas.height()) > MAX_PIXELS {
            return Err(EngineError::Other("canvas exceeds safety limit".into()));
        }
        let mut dst = if new_layer { vec![[0.0f32; 4]; w * h] } else { src.clone() };
        for step in 1..=count {
            let ox = dx.saturating_mul(step as i32);
            let oy = dy.saturating_mul(step as i32);
            let alpha_mul = if fade { 1.0 - (step as f32 / (count + 1) as f32) * 0.75 } else { 1.0 };
            for y in 0..h {
                let sy = y as i32 - oy;
                if sy < 0 || sy >= h as i32 {
                    continue;
                }
                for x in 0..w {
                    let sx = x as i32 - ox;
                    if sx < 0 || sx >= w as i32 {
                        continue;
                    }
                    let mut sp = src[sy as usize * w + sx as usize];
                    sp[3] *= alpha_mul;
                    blend_over(&mut dst[y * w + x], sp);
                }
            }
        }
        if new_layer {
            let surf = surface_from_rgba(fmt, canvas, &dst);
            let layer = Layer::new("Step & Repeat Copies", LayerContent::Raster(surf));
            out_layer = layer.id.0;
            *active = Some(layer.id);
            doc.layers.push(layer);
            Ok(())
        } else {
            write_layer_rgba(doc, id, canvas, fmt, &dst)
        }
    })?;
    Ok(json!({"layer": out_layer, "count": count}))
}

pub(super) fn specs() -> Vec<CommandSpec> {
    vec![
        CommandSpec {
            id: ROTATE_RING,
            label: "Rotate Ring",
            menu: &[],
            shortcut: None,
            params: r##"{"cx":f32,"cy":f32,"angle":-360..360=0}"##,
            enabled: has_active_layer,
            run: run_rotate_ring,
            journal: true,
        },
        CommandSpec {
            id: SKEW_SHEAR,
            label: "Skew Shear",
            menu: &[],
            shortcut: None,
            params: r##"{"x0":i32,"y0":i32,"x1":i32,"y1":i32,"shearX":-70..70=15,"shearY":-70..70=0}"##,
            enabled: has_active_layer,
            run: run_skew_shear,
            journal: true,
        },
        CommandSpec {
            id: CORNER_PIN,
            label: "Corner Pin Perspective",
            menu: &[],
            shortcut: None,
            params: r##"{"tl":[f32,f32],"tr":[f32,f32],"br":[f32,f32],"bl":[f32,f32]}"##,
            enabled: has_active_layer,
            run: run_corner_pin,
            journal: true,
        },
        CommandSpec {
            id: MIRROR_AXIS,
            label: "Mirror Axis",
            menu: &[],
            shortcut: None,
            params: r##"{"x0":f32,"y0":f32,"x1":f32,"y1":f32,"mode":"symmetry|flip"="symmetry"}"##,
            enabled: has_active_layer,
            run: run_mirror_axis,
            journal: true,
        },
        CommandSpec {
            id: STEP_REPEAT,
            label: "Step & Repeat Array",
            menu: &[],
            shortcut: None,
            params: r##"{"dx":i32=32,"dy":i32=0,"count":1..24=3,"fadeOpacity":bool=false,"newLayer":bool=false}"##,
            enabled: has_active_layer,
            run: run_step_repeat,
            journal: true,
        },
    ]
}
