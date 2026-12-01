//! Tools 16–20: Framing, Shadow, Margin & Social Layout Handle Commands
//! (`cornerRounder`, `dropShadowPin`, `polaroidMargin`, `splitCompareStamp`, `socialAspectFrame`).

use photocraft_doc::{Document, Layer, LayerContent, LayerMask};
use photocraft_geom::{Rect, Size};
use serde_json::{Value, json};

use super::{
    CORNER_ROUNDER, DROP_SHADOW_PIN, MAX_PIXELS, MAX_SIDE, POLAROID_MARGIN, SOCIAL_ASPECT_FRAME, SPLIT_COMPARE_STAMP, bad, blend_over,
    box_blur_rgba, choice_param, ensure_object, f_range, has_active_layer, has_doc, i_range, parse_color, push_overlay_layer,
    read_active_canvas_rgba, rect_params, sample_bilinear_rgba, surface_from_rgba, unlock_if_background,
};
use crate::commands::CommandSpec;
use crate::{EngineError, Result, Session};

fn shape_sdf(px: f32, py: f32, r: Rect, radius: f32, shape: &str) -> f32 {
    let cx = (r.x0 + r.x1) as f32 * 0.5;
    let cy = (r.y0 + r.y1) as f32 * 0.5;
    let hw = r.width() as f32 * 0.5;
    let hh = r.height() as f32 * 0.5;
    let rad = radius.clamp(0.0, hw.min(hh));
    let dx = (px - cx).abs();
    let dy = (py - cy).abs();
    match shape {
        "chamfer" => {
            let edge_x = dx - hw;
            let edge_y = dy - hh;
            let cut = (dx + dy) - (hw + hh - rad);
            edge_x.max(edge_y).max(cut * std::f32::consts::FRAC_1_SQRT_2)
        }
        "squircle" => {
            let nx = (dx / hw.max(1.0)).powi(4);
            let ny = (dy / hh.max(1.0)).powi(4);
            ((nx + ny).powf(0.25) - 1.0) * hw.min(hh)
        }
        _ => {
            let qx = dx - (hw - rad);
            let qy = dy - (hh - rad);
            qx.max(0.0).hypot(qy.max(0.0)) + qx.max(qy).min(0.0) - rad
        }
    }
}

// 16. Corner Rounder Handle Tool
fn run_corner_rounder(s: &mut Session, p: &Value) -> Result<Value> {
    ensure_object(CORNER_ROUNDER, p)?;
    let radius = f_range(CORNER_ROUNDER, p, "radius", 0.0, 2000.0, 24.0)?;
    let shape = choice_param(CORNER_ROUNDER, p, "shape", &["rounded", "squircle", "chamfer"], "rounded")?;
    let id = crate::commands::layer_param(s, p)?;

    s.edit("Corner Rounder", |doc: &mut Document, _| {
        unlock_if_background(doc, id);
        let canvas = doc.bounds();
        let r = rect_params(CORNER_ROUNDER, p, canvas)?;
        let (w, h) = (canvas.width() as usize, canvas.height() as usize);
        if u64::from(canvas.width()) * u64::from(canvas.height()) > MAX_PIXELS {
            return Err(EngineError::Other("canvas exceeds safety limit".into()));
        }
        let mut mask_vals = vec![0.0f32; w * h];
        for y in 0..h {
            let py = y as f32 + 0.5;
            for x in 0..w {
                let px = x as f32 + 0.5;
                let sdf = shape_sdf(px, py, r, radius, shape);
                mask_vals[y * w + x] = (0.5 - sdf).clamp(0.0, 1.0);
            }
        }
        let l = doc.layer_mut(id).ok_or(EngineError::NoLayer(id))?;
        let mut lm = LayerMask::hide_all();
        lm.surface.write_region(canvas, &mask_vals);
        lm.surface.prune();
        l.mask = Some(lm);
        Ok(())
    })?;
    Ok(json!({"layer": id.0, "radius": radius, "shape": shape}))
}

// 17. Drop Shadow Offset Pin Tool
fn run_drop_shadow_pin(s: &mut Session, p: &Value) -> Result<Value> {
    ensure_object(DROP_SHADOW_PIN, p)?;
    let dx = i_range(DROP_SHADOW_PIN, p, "dx", -2048, 2048, 10)?;
    let dy = i_range(DROP_SHADOW_PIN, p, "dy", -2048, 2048, 12)?;
    let blur = i_range(DROP_SHADOW_PIN, p, "blur", 0, 48, 10)? as usize;
    let opacity = f_range(DROP_SHADOW_PIN, p, "opacity", 5.0, 100.0, 55.0)? / 100.0;
    let color = parse_color(DROP_SHADOW_PIN, p, "color", [0.0, 0.0, 0.0, 1.0])?;
    let id = crate::commands::layer_param(s, p)?;
    let mut shadow_id_out = 0u64;

    s.edit("Drop Shadow Pin", |doc: &mut Document, _| {
        let (canvas, fmt, src) = read_active_canvas_rgba(doc, id)?;
        let (w, h) = (canvas.width() as usize, canvas.height() as usize);
        let mut shadow = vec![[0.0f32; 4]; w * h];
        for y in 0..h {
            let sy = y as i32 - dy;
            if sy < 0 || sy >= h as i32 {
                continue;
            }
            for x in 0..w {
                let sx = x as i32 - dx;
                if sx < 0 || sx >= w as i32 {
                    continue;
                }
                let a = src[sy as usize * w + sx as usize][3] * opacity;
                shadow[y * w + x] = [color[0], color[1], color[2], a];
            }
        }
        let blurred = box_blur_rgba(&shadow, w, h, blur);
        let surf = surface_from_rgba(fmt, canvas, &blurred);
        let mut sh_layer = Layer::new("Drop Shadow", LayerContent::Raster(surf));
        sh_layer.opacity = 1.0;
        shadow_id_out = sh_layer.id.0;
        if let Some(pos) = doc.layers.iter().position(|l| l.id == id) {
            doc.layers.insert(pos, sh_layer);
        } else {
            doc.layers.insert(0, sh_layer);
        }
        Ok(())
    })?;
    Ok(json!({"shadowLayer": shadow_id_out, "dx": dx, "dy": dy}))
}

// 18. Polaroid & Matte Margin Handle Tool
fn run_polaroid_margin(s: &mut Session, p: &Value) -> Result<Value> {
    ensure_object(POLAROID_MARGIN, p)?;
    let color = parse_color(POLAROID_MARGIN, p, "color", [0.965, 0.96, 0.94, 1.0])?;
    let inner_line = f_range(POLAROID_MARGIN, p, "innerStroke", 0.0, 12.0, 1.5)?;
    let mut layer_out = 0u64;

    s.edit("Polaroid Margin", |doc: &mut Document, active| {
        let canvas = doc.bounds();
        let inner = rect_params(POLAROID_MARGIN, p, canvas)?;
        let (w, h) = (canvas.width() as usize, canvas.height() as usize);
        if u64::from(canvas.width()) * u64::from(canvas.height()) > MAX_PIXELS {
            return Err(EngineError::Other("canvas exceeds safety limit".into()));
        }
        let mut frame = vec![[0.0f32; 4]; w * h];
        for y in 0..h {
            let py = y as i32;
            for x in 0..w {
                let px = x as i32;
                let inside = px >= inner.x0 && px < inner.x1 && py >= inner.y0 && py < inner.y1;
                if !inside {
                    frame[y * w + x] = [color[0], color[1], color[2], 1.0];
                } else if inner_line > 0.2 {
                    let edge_d = (px - inner.x0)
                        .min(inner.x1 - 1 - px)
                        .min(py - inner.y0)
                        .min(inner.y1 - 1 - py) as f32;
                    if edge_d < inner_line {
                        frame[y * w + x] = [0.0, 0.0, 0.0, 0.16];
                    }
                }
            }
        }
        layer_out = push_overlay_layer(doc, active, "Polaroid Matte Frame", &frame);
        Ok(())
    })?;
    Ok(json!({"layer": layer_out}))
}

// 19. Split-Compare Divider Stamp Tool
fn run_split_compare_stamp(s: &mut Session, p: &Value) -> Result<Value> {
    ensure_object(SPLIT_COMPARE_STAMP, p)?;
    let line_w = f_range(SPLIT_COMPARE_STAMP, p, "lineWidth", 0.0, 24.0, 2.5)?;
    let line_col = parse_color(SPLIT_COMPARE_STAMP, p, "lineColor", [0.19, 0.63, 0.95, 1.0])?;
    let mut layer_out = 0u64;

    s.edit("Split-Compare Stamp", |doc: &mut Document, active| {
        let canvas = doc.bounds();
        let (w, h) = (canvas.width() as usize, canvas.height() as usize);
        if u64::from(canvas.width()) * u64::from(canvas.height()) > MAX_PIXELS {
            return Err(EngineError::Other("canvas exceeds safety limit".into()));
        }
        let x0 = f_range(SPLIT_COMPARE_STAMP, p, "x0", -50_000.0, 50_000.0, w as f32 * 0.5)?;
        let y0 = f_range(SPLIT_COMPARE_STAMP, p, "y0", -50_000.0, 50_000.0, 0.0)?;
        let x1 = f_range(SPLIT_COMPARE_STAMP, p, "x1", -50_000.0, 50_000.0, w as f32 * 0.5)?;
        let y1 = f_range(SPLIT_COMPARE_STAMP, p, "y1", -50_000.0, 50_000.0, h as f32)?;
        let dx = x1 - x0;
        let dy = y1 - y0;
        let len = dx.hypot(dy);
        if len < 1.0 {
            return Err(bad(SPLIT_COMPARE_STAMP, "divider endpoints must be distinct"));
        }
        let (nx, ny) = (-dy / len, dx / len);

        let full = photocraft_compose::flatten_to_surface(doc, doc.pixel_format(), None);
        let mut after_px = vec![[0.0f32; 4]; w * h];
        full.read_rgba_into(canvas, &mut after_px);

        let mut before_px = vec![[0.12f32, 0.14, 0.18, 1.0]; w * h];
        if let Some(base) = doc.layers.first()
            && let LayerContent::Raster(bs) = &base.content
        {
            bs.read_rgba_into(canvas, &mut before_px);
        }

        let mut out = vec![[0.0f32; 4]; w * h];
        for y in 0..h {
            let py = y as f32 + 0.5;
            for x in 0..w {
                let px = x as f32 + 0.5;
                let signed = (px - x0) * nx + (py - y0) * ny;
                let mut col = if signed < 0.0 { before_px[y * w + x] } else { after_px[y * w + x] };
                if signed.abs() <= line_w * 0.5 + 0.8 {
                    let a = (line_w * 0.5 + 0.8 - signed.abs()).clamp(0.0, 1.0);
                    blend_over(&mut col, [line_col[0], line_col[1], line_col[2], a]);
                }
                out[y * w + x] = col;
            }
        }
        layer_out = push_overlay_layer(doc, active, "Split Comparison", &out);
        Ok(())
    })?;
    Ok(json!({"layer": layer_out}))
}

// 20. Social Aspect Frame & Blur-Pad Tool
fn run_social_aspect_frame(s: &mut Session, p: &Value) -> Result<Value> {
    ensure_object(SOCIAL_ASPECT_FRAME, p)?;
    let mode = choice_param(SOCIAL_ASPECT_FRAME, p, "mode", &["crop", "blurPad"], "blurPad")?;
    let mut out_dims = [0u32; 2];

    s.edit("Social Aspect Frame", |doc: &mut Document, active| {
        let canvas = doc.bounds();
        let r = rect_params(SOCIAL_ASPECT_FRAME, p, canvas)?;
        let (ow, oh) = (canvas.width() as usize, canvas.height() as usize);
        let tw = r.width().clamp(4, MAX_SIDE);
        let th = r.height().clamp(4, MAX_SIDE);
        if u64::from(tw) * u64::from(th) > MAX_PIXELS {
            return Err(EngineError::Other("frame dimensions exceed safety limit".into()));
        }

        let flat = photocraft_compose::flatten_to_surface(doc, doc.pixel_format(), None);
        let mut src = vec![[0.0f32; 4]; ow * oh];
        flat.read_rgba_into(canvas, &mut src);

        let (dw, dh) = (tw as usize, th as usize);
        let mut dst = vec![[0.0f32; 4]; dw * dh];
        if mode == "crop" {
            for y in 0..dh {
                for x in 0..dw {
                    let sx = (r.x0 + x as i32) as f32;
                    let sy = (r.y0 + y as i32) as f32;
                    dst[y * dw + x] = sample_bilinear_rgba(&src, ow, oh, sx, sy);
                }
            }
        } else {
            // Cover-fit blurred darkened backdrop + contain-fit crisp foreground
            let blurred = box_blur_rgba(&src, ow, oh, 18);
            let cover_scale = (dw as f32 / ow as f32).max(dh as f32 / oh as f32);
            let contain_scale = (dw as f32 / ow as f32).min(dh as f32 / oh as f32);
            let fg_w = ow as f32 * contain_scale;
            let fg_h = oh as f32 * contain_scale;
            let fg_x0 = (dw as f32 - fg_w) * 0.5;
            let fg_y0 = (dh as f32 - fg_h) * 0.5;
            let bg_w = ow as f32 * cover_scale;
            let bg_h = oh as f32 * cover_scale;
            let bg_x0 = (dw as f32 - bg_w) * 0.5;
            let bg_y0 = (dh as f32 - bg_h) * 0.5;

            for y in 0..dh {
                let py = y as f32 + 0.5;
                for x in 0..dw {
                    let px = x as f32 + 0.5;
                    let bx = (px - bg_x0) / cover_scale - 0.5;
                    let by = (py - bg_y0) / cover_scale - 0.5;
                    let mut b_col = sample_bilinear_rgba(&blurred, ow, oh, bx, by);
                    for c in b_col.iter_mut().take(3) {
                        *c *= 0.72;
                    }
                    b_col[3] = 1.0;
                    if px >= fg_x0 && px <= fg_x0 + fg_w && py >= fg_y0 && py <= fg_y0 + fg_h {
                        let fx = (px - fg_x0) / contain_scale - 0.5;
                        let fy = (py - fg_y0) / contain_scale - 0.5;
                        let fg = sample_bilinear_rgba(&src, ow, oh, fx, fy);
                        blend_over(&mut b_col, fg);
                    }
                    dst[y * dw + x] = b_col;
                }
            }
        }

        doc.size = Size::new(tw, th);
        doc.selection = None;
        let new_bounds = Rect::new(0, 0, tw as i32, th as i32);
        let surf = surface_from_rgba(doc.pixel_format(), new_bounds, &dst);
        let layer = Layer::new(format!("Social Frame ({tw}×{th})"), LayerContent::Raster(surf));
        let lid = layer.id;
        doc.layers = vec![layer];
        *active = Some(lid);
        out_dims = [tw, th];
        Ok(())
    })?;
    Ok(json!({"width": out_dims[0], "height": out_dims[1], "mode": mode}))
}

pub(super) fn specs() -> Vec<CommandSpec> {
    vec![
        CommandSpec {
            id: CORNER_ROUNDER,
            label: "Corner Rounder",
            menu: &[],
            shortcut: None,
            params: r##"{"x0":i32,"y0":i32,"x1":i32,"y1":i32,"radius":0..2000=24,"shape":"rounded|squircle|chamfer"="rounded"}"##,
            enabled: has_active_layer,
            run: run_corner_rounder,
            journal: true,
        },
        CommandSpec {
            id: DROP_SHADOW_PIN,
            label: "Drop Shadow Pin",
            menu: &[],
            shortcut: None,
            params: r##"{"dx":-2048..2048=10,"dy":-2048..2048=12,"blur":0..48=10,"opacity":5..100=55,"color":color=#000000}"##,
            enabled: has_active_layer,
            run: run_drop_shadow_pin,
            journal: true,
        },
        CommandSpec {
            id: POLAROID_MARGIN,
            label: "Polaroid Margin",
            menu: &[],
            shortcut: None,
            params: r##"{"x0":i32,"y0":i32,"x1":i32,"y1":i32,"color":color=#F6F5F0,"innerStroke":0..12=1.5}"##,
            enabled: has_doc,
            run: run_polaroid_margin,
            journal: true,
        },
        CommandSpec {
            id: SPLIT_COMPARE_STAMP,
            label: "Split-Compare Stamp",
            menu: &[],
            shortcut: None,
            params: r##"{"x0":f32,"y0":f32,"x1":f32,"y1":f32,"lineWidth":0..24=2.5,"lineColor":color=#31A1F3}"##,
            enabled: has_doc,
            run: run_split_compare_stamp,
            journal: true,
        },
        CommandSpec {
            id: SOCIAL_ASPECT_FRAME,
            label: "Social Aspect Frame",
            menu: &[],
            shortcut: None,
            params: r##"{"x0":i32,"y0":i32,"x1":i32,"y1":i32,"mode":"crop|blurPad"="blurPad"}"##,
            enabled: has_doc,
            run: run_social_aspect_frame,
            journal: true,
        },
    ]
}
