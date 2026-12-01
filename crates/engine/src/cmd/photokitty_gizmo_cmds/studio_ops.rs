//! Tools 26–30: Creative Studio, Graphic & Texture Handle Commands
//! (`halftoneBox`, `neonTubeFrame`, `floorReflection`, `captionBanner`, `seamlessOffset`).

use photocraft_doc::Document;
use serde_json::{Value, json};

use super::{
    CAPTION_BANNER, FLOOR_REFLECTION, HALFTONE_BOX, MAX_PIXELS, NEON_TUBE_FRAME, SEAMLESS_OFFSET, blend_over, box_blur_rgba, choice_param,
    ensure_object, f_range, has_active_layer, has_doc, i_range, luma, parse_color, push_overlay_layer, read_active_canvas_rgba, rect_params,
    text_param, write_layer_rgba,
};
use crate::commands::CommandSpec;
use crate::{EngineError, Result, Session};

// 26. Halftone & Dot-Screen Box Tool
fn run_halftone_box(s: &mut Session, p: &Value) -> Result<Value> {
    ensure_object(HALFTONE_BOX, p)?;
    let pitch = f_range(HALFTONE_BOX, p, "pitch", 3.0, 48.0, 8.0)?;
    let angle_deg = f_range(HALFTONE_BOX, p, "angle", -90.0, 90.0, 22.5)?;
    let style = choice_param(HALFTONE_BOX, p, "style", &["dots", "lines"], "dots")?;
    let ink = parse_color(HALFTONE_BOX, p, "inkColor", [0.08, 0.10, 0.14, 1.0])?;
    let paper = parse_color(HALFTONE_BOX, p, "paperColor", [0.98, 0.97, 0.94, 1.0])?;
    let id = crate::commands::layer_param(s, p)?;

    s.edit("Halftone Box", |doc: &mut Document, _| {
        let (canvas, fmt, mut rgba) = read_active_canvas_rgba(doc, id)?;
        let r = rect_params(HALFTONE_BOX, p, canvas)?;
        let (w, h) = (canvas.width() as usize, canvas.height() as usize);
        let rad = angle_deg.to_radians();
        let (ca, sa) = (rad.cos(), rad.sin());
        let x0 = r.x0.clamp(0, w as i32) as usize;
        let y0 = r.y0.clamp(0, h as i32) as usize;
        let x1 = r.x1.clamp(0, w as i32) as usize;
        let y1 = r.y1.clamp(0, h as i32) as usize;

        for y in y0..y1 {
            let py = y as f32 + 0.5;
            for x in x0..x1 {
                let px_pos = x as f32 + 0.5;
                let px = &mut rgba[y * w + x];
                let darkness = (1.0 - luma([px[0], px[1], px[2]])).clamp(0.0, 1.0);
                let rx = (px_pos * ca + py * sa) / pitch;
                let ry = (-px_pos * sa + py * ca) / pitch;
                let cell_x = rx - rx.floor() - 0.5;
                let cell_y = ry - ry.floor() - 0.5;
                let d = if style == "lines" { cell_y.abs() * 2.0 } else { cell_x.hypot(cell_y) * std::f32::consts::SQRT_2 };
                let cov = ((darkness - d) * pitch * 0.75 + 0.5).clamp(0.0, 1.0);
                for c in 0..3 {
                    px[c] = paper[c] + (ink[c] - paper[c]) * cov;
                }
            }
        }
        write_layer_rgba(doc, id, canvas, fmt, &rgba)
    })?;
    Ok(json!({"layer": id.0, "pitch": pitch, "style": style}))
}

fn box_ring_sdf(px: f32, py: f32, r: photocraft_geom::Rect, corner_r: f32) -> f32 {
    let cx = (r.x0 + r.x1) as f32 * 0.5;
    let cy = (r.y0 + r.y1) as f32 * 0.5;
    let rad = corner_r.min(r.width().min(r.height()) as f32 * 0.5);
    let hx = (r.width() as f32 * 0.5 - rad).max(0.0);
    let hy = (r.height() as f32 * 0.5 - rad).max(0.0);
    let qx = (px - cx).abs() - hx;
    let qy = (py - cy).abs() - hy;
    let signed = qx.max(0.0).hypot(qy.max(0.0)) + qx.max(qy).min(0.0) - rad;
    signed.abs()
}

// 27. Neon Glow Tube Frame Tool
fn run_neon_tube_frame(s: &mut Session, p: &Value) -> Result<Value> {
    ensure_object(NEON_TUBE_FRAME, p)?;
    let thickness = f_range(NEON_TUBE_FRAME, p, "thickness", 1.0, 32.0, 3.5)?;
    let glow_rad = i_range(NEON_TUBE_FRAME, p, "glow", 2, 40, 12)? as usize;
    let corner_r = f_range(NEON_TUBE_FRAME, p, "cornerRadius", 0.0, 300.0, 14.0)?;
    let color = parse_color(NEON_TUBE_FRAME, p, "color", [0.19, 0.63, 0.95, 1.0])?;
    let mut layer_out = 0u64;

    s.edit("Neon Tube Frame", |doc: &mut Document, active| {
        let canvas = doc.bounds();
        let r = rect_params(NEON_TUBE_FRAME, p, canvas)?;
        let (w, h) = (canvas.width() as usize, canvas.height() as usize);
        if u64::from(canvas.width()) * u64::from(canvas.height()) > MAX_PIXELS {
            return Err(EngineError::Other("canvas exceeds safety limit".into()));
        }
        let mut glow_src = vec![[0.0f32; 4]; w * h];
        let mut core_src = vec![[0.0f32; 4]; w * h];
        let half_t = thickness * 0.5;

        for y in 0..h {
            let py = y as f32 + 0.5;
            for x in 0..w {
                let px = x as f32 + 0.5;
                let d = box_ring_sdf(px, py, r, corner_r);
                if d <= half_t * 2.5 + 2.0 {
                    let g_a = (1.0 - (d / (half_t * 2.5 + 2.0))).clamp(0.0, 1.0);
                    glow_src[y * w + x] = [color[0], color[1], color[2], g_a];
                }
                if d <= half_t + 1.0 {
                    let c_a = (half_t + 0.8 - d).clamp(0.0, 1.0);
                    let hot = (1.0 - (d / half_t.max(1.0))).clamp(0.0, 1.0) * 0.7;
                    core_src[y * w + x] = [
                        (color[0] + (1.0 - color[0]) * hot).clamp(0.0, 1.0),
                        (color[1] + (1.0 - color[1]) * hot).clamp(0.0, 1.0),
                        (color[2] + (1.0 - color[2]) * hot).clamp(0.0, 1.0),
                        c_a,
                    ];
                }
            }
        }
        let mut bloom = box_blur_rgba(&glow_src, w, h, glow_rad);
        for (dst, &core) in bloom.iter_mut().zip(core_src.iter()) {
            dst[3] = (dst[3] * 1.35).clamp(0.0, 1.0);
            blend_over(dst, core);
        }
        layer_out = push_overlay_layer(doc, active, "Neon Tube Frame", &bloom);
        Ok(())
    })?;
    Ok(json!({"layer": layer_out}))
}

// 28. Floor Reflection Plane Tool
fn run_floor_reflection(s: &mut Session, p: &Value) -> Result<Value> {
    ensure_object(FLOOR_REFLECTION, p)?;
    let opacity = f_range(FLOOR_REFLECTION, p, "opacity", 5.0, 100.0, 55.0)? / 100.0;
    let blur = i_range(FLOOR_REFLECTION, p, "blur", 0, 24, 3)? as usize;
    let id = crate::commands::layer_param(s, p)?;

    s.edit("Floor Reflection", |doc: &mut Document, _| {
        let (canvas, fmt, src) = read_active_canvas_rgba(doc, id)?;
        let (w, h) = (canvas.width() as usize, canvas.height() as usize);
        let y_floor = f_range(FLOOR_REFLECTION, p, "yFloor", 1.0, (h as f32).max(2.0), h as f32 * 0.72)?;
        let depth = f_range(FLOOR_REFLECTION, p, "depth", 4.0, 10_000.0, (h as f32 * 0.25).max(8.0))?;
        let soft_src = box_blur_rgba(&src, w, h, blur);

        let mut dst = src;
        let start_y = (y_floor.floor() as isize).clamp(0, h as isize) as usize;
        for y in start_y..h {
            let py = y as f32 + 0.5;
            let dist_below = py - y_floor;
            if dist_below > depth {
                continue;
            }
            let fade = (1.0 - dist_below / depth).powi(2) * opacity;
            let mirror_y = (2.0 * y_floor - py).round() as isize;
            if mirror_y >= 0 && mirror_y < h as isize {
                let sy = mirror_y as usize;
                for x in 0..w {
                    let mut refl = soft_src[sy * w + x];
                    refl[3] *= fade;
                    // Place reflection underneath opaque subject pixels
                    let mut under = refl;
                    blend_over(&mut under, dst[y * w + x]);
                    dst[y * w + x] = under;
                }
            }
        }
        write_layer_rgba(doc, id, canvas, fmt, &dst)
    })?;
    Ok(json!({"layer": id.0}))
}

fn mini_glyph(ch: char) -> [u8; 7] {
    match ch.to_ascii_uppercase() {
        'A' => [0b01110, 0b10001, 0b10001, 0b11111, 0b10001, 0b10001, 0b10001],
        'B' => [0b11110, 0b10001, 0b10001, 0b11110, 0b10001, 0b10001, 0b11110],
        'C' => [0b01110, 0b10001, 0b10000, 0b10000, 0b10000, 0b10001, 0b01110],
        'D' => [0b11100, 0b10010, 0b10001, 0b10001, 0b10001, 0b10010, 0b11100],
        'E' => [0b11111, 0b10000, 0b10000, 0b11110, 0b10000, 0b10000, 0b11111],
        'F' => [0b11111, 0b10000, 0b10000, 0b11110, 0b10000, 0b10000, 0b10000],
        'G' => [0b01110, 0b10001, 0b10000, 0b10111, 0b10001, 0b10001, 0b01110],
        'H' => [0b10001, 0b10001, 0b10001, 0b11111, 0b10001, 0b10001, 0b10001],
        'I' => [0b01110, 0b00100, 0b00100, 0b00100, 0b00100, 0b00100, 0b01110],
        'J' => [0b00111, 0b00010, 0b00010, 0b00010, 0b10010, 0b10010, 0b01100],
        'K' => [0b10001, 0b10010, 0b10100, 0b11000, 0b10100, 0b10010, 0b10001],
        'L' => [0b10000, 0b10000, 0b10000, 0b10000, 0b10000, 0b10000, 0b11111],
        'M' => [0b10001, 0b11011, 0b10101, 0b10101, 0b10001, 0b10001, 0b10001],
        'N' => [0b10001, 0b11001, 0b10101, 0b10011, 0b10001, 0b10001, 0b10001],
        'O' => [0b01110, 0b10001, 0b10001, 0b10001, 0b10001, 0b10001, 0b01110],
        'P' => [0b11110, 0b10001, 0b10001, 0b11110, 0b10000, 0b10000, 0b10000],
        'Q' => [0b01110, 0b10001, 0b10001, 0b10001, 0b10101, 0b10010, 0b01101],
        'R' => [0b11110, 0b10001, 0b10001, 0b11110, 0b10100, 0b10010, 0b10001],
        'S' => [0b01111, 0b10000, 0b10000, 0b01110, 0b00001, 0b00001, 0b11110],
        'T' => [0b11111, 0b00100, 0b00100, 0b00100, 0b00100, 0b00100, 0b00100],
        'U' => [0b10001, 0b10001, 0b10001, 0b10001, 0b10001, 0b10001, 0b01110],
        'V' => [0b10001, 0b10001, 0b10001, 0b10001, 0b10001, 0b01010, 0b00100],
        'W' => [0b10001, 0b10001, 0b10001, 0b10101, 0b10101, 0b11011, 0b10001],
        'X' => [0b10001, 0b10001, 0b01010, 0b00100, 0b01010, 0b10001, 0b10001],
        'Y' => [0b10001, 0b10001, 0b01010, 0b00100, 0b00100, 0b00100, 0b00100],
        'Z' => [0b11111, 0b00001, 0b00010, 0b00100, 0b01000, 0b10000, 0b11111],
        '0'..='9' => [0b01110, 0b10001, 0b10011, 0b10101, 0b11001, 0b10001, 0b01110],
        '-' => [0, 0, 0, 0b11111, 0, 0, 0],
        '.' => [0, 0, 0, 0, 0, 0b00100, 0b00100],
        ':' => [0, 0b00100, 0, 0, 0, 0b00100, 0],
        ' ' => [0; 7],
        _ => [0b00100, 0b01010, 0b10001, 0b10101, 0b10001, 0b01010, 0b00100],
    }
}

fn stamp_banner_text(buf: &mut [[f32; 4]], size: (usize, usize), text: &str, pos: (i32, i32), scale: usize, col: [f32; 4]) {
    let (w, h) = size;
    let (left_x, center_y) = pos;
    let chars: Vec<char> = text.chars().take(48).collect();
    let sc = scale.max(1) as i32;
    let y_top = center_y - (7 * sc) / 2;
    for (ci, &ch) in chars.iter().enumerate() {
        let g = mini_glyph(ch);
        let gx = left_x + (ci as i32) * 6 * sc;
        for (ry, &bits) in g.iter().enumerate() {
            for rx in 0..5 {
                if (bits >> (4 - rx)) & 1 == 1 {
                    for dy in 0..sc {
                        for dx in 0..sc {
                            let px = gx + rx * sc + dx;
                            let py = y_top + (ry as i32) * sc + dy;
                            if px >= 0 && py >= 0 && (px as usize) < w && (py as usize) < h {
                                blend_over(&mut buf[py as usize * w + px as usize], col);
                            }
                        }
                    }
                }
            }
        }
    }
}

// 29. Caption Banner & Lower-Third Tool
fn run_caption_banner(s: &mut Session, p: &Value) -> Result<Value> {
    ensure_object(CAPTION_BANNER, p)?;
    let text = text_param(CAPTION_BANNER, p, "text", "PhotoKitty Studio")?;
    let bg = parse_color(CAPTION_BANNER, p, "bgColor", [0.07, 0.09, 0.12, 0.86])?;
    let accent = parse_color(CAPTION_BANNER, p, "accentColor", [0.19, 0.63, 0.95, 1.0])?;
    let fg = parse_color(CAPTION_BANNER, p, "textColor", [1.0, 1.0, 1.0, 1.0])?;
    let mut layer_out = 0u64;

    s.edit("Caption Banner", |doc: &mut Document, active| {
        let canvas = doc.bounds();
        let r = rect_params(CAPTION_BANNER, p, canvas)?;
        let (w, h) = (canvas.width() as usize, canvas.height() as usize);
        if u64::from(canvas.width()) * u64::from(canvas.height()) > MAX_PIXELS {
            return Err(EngineError::Other("canvas exceeds safety limit".into()));
        }
        let mut overlay = vec![[0.0f32; 4]; w * h];
        let x0 = r.x0.clamp(0, w as i32) as usize;
        let y0 = r.y0.clamp(0, h as i32) as usize;
        let x1 = r.x1.clamp(0, w as i32) as usize;
        let y1 = r.y1.clamp(0, h as i32) as usize;
        let stripe_w = ((r.height() / 6).clamp(3, 12) as usize).min(x1.saturating_sub(x0));

        for y in y0..y1 {
            for x in x0..x1 {
                overlay[y * w + x] = if x < x0 + stripe_w {
                    [accent[0], accent[1], accent[2], 1.0]
                } else {
                    bg
                };
            }
        }
        let scale = ((r.height() as usize) / 14).clamp(1, 8);
        let pad_x = r.x0 + stripe_w as i32 + (scale as i32 * 4).max(6);
        let mid_y = (r.y0 + r.y1) / 2;
        stamp_banner_text(&mut overlay, (w, h), &text, (pad_x, mid_y), scale, fg);
        layer_out = push_overlay_layer(doc, active, format!("Banner — {}", text.trim()), &overlay);
        Ok(())
    })?;
    Ok(json!({"layer": layer_out, "text": text}))
}

// 30. Seamless Pattern Offset & Blend Tool
fn run_seamless_offset(s: &mut Session, p: &Value) -> Result<Value> {
    ensure_object(SEAMLESS_OFFSET, p)?;
    let dx = i_range(SEAMLESS_OFFSET, p, "dx", -16_384, 16_384, 64)?;
    let dy = i_range(SEAMLESS_OFFSET, p, "dy", -16_384, 16_384, 64)?;
    let blend_w = i_range(SEAMLESS_OFFSET, p, "blendWidth", 0, 128, 12)? as usize;
    let id = crate::commands::layer_param(s, p)?;

    s.edit("Seamless Offset", |doc: &mut Document, _| {
        let (canvas, fmt, src) = read_active_canvas_rgba(doc, id)?;
        let (w, h) = (canvas.width() as usize, canvas.height() as usize);
        let mut shifted = vec![[0.0f32; 4]; w * h];
        for y in 0..h {
            let sy = (y as i32 - dy).rem_euclid(h as i32) as usize;
            for x in 0..w {
                let sx = (x as i32 - dx).rem_euclid(w as i32) as usize;
                shifted[y * w + x] = src[sy * w + sx];
            }
        }
        if blend_w > 0 && w > 4 && h > 4 {
            let soft = box_blur_rgba(&shifted, w, h, (blend_w / 2).clamp(1, 24));
            let seam_x = dx.rem_euclid(w as i32) as f32;
            let seam_y = dy.rem_euclid(h as i32) as f32;
            let bw = blend_w as f32;
            for y in 0..h {
                let dy_s = ((y as f32 - seam_y).abs()).min(h as f32 - (y as f32 - seam_y).abs());
                for x in 0..w {
                    let dx_s = ((x as f32 - seam_x).abs()).min(w as f32 - (x as f32 - seam_x).abs());
                    let kx = (1.0 - dx_s / bw).clamp(0.0, 1.0);
                    let ky = (1.0 - dy_s / bw).clamp(0.0, 1.0);
                    let k = kx.max(ky) * 0.65;
                    if k > 0.0 {
                        let s_px = soft[y * w + x];
                        let d_px = &mut shifted[y * w + x];
                        for c in 0..4 {
                            d_px[c] = d_px[c] + (s_px[c] - d_px[c]) * k;
                        }
                    }
                }
            }
        }
        write_layer_rgba(doc, id, canvas, fmt, &shifted)
    })?;
    Ok(json!({"layer": id.0, "dx": dx, "dy": dy}))
}

pub(super) fn specs() -> Vec<CommandSpec> {
    vec![
        CommandSpec {
            id: HALFTONE_BOX,
            label: "Halftone Box",
            menu: &[],
            shortcut: None,
            params: r##"{"x0":i32,"y0":i32,"x1":i32,"y1":i32,"pitch":3..48=8,"angle":-90..90=22.5,"style":"dots|lines"="dots","inkColor":color=#141A24,"paperColor":color=#FAF8F0}"##,
            enabled: has_active_layer,
            run: run_halftone_box,
            journal: true,
        },
        CommandSpec {
            id: NEON_TUBE_FRAME,
            label: "Neon Tube Frame",
            menu: &[],
            shortcut: None,
            params: r##"{"x0":i32,"y0":i32,"x1":i32,"y1":i32,"thickness":1..32=3.5,"glow":2..40=12,"cornerRadius":0..300=14,"color":color=#31A1F3}"##,
            enabled: has_doc,
            run: run_neon_tube_frame,
            journal: true,
        },
        CommandSpec {
            id: FLOOR_REFLECTION,
            label: "Floor Reflection",
            menu: &[],
            shortcut: None,
            params: r##"{"yFloor":f32,"depth":4..10000=120,"opacity":5..100=55,"blur":0..24=3}"##,
            enabled: has_active_layer,
            run: run_floor_reflection,
            journal: true,
        },
        CommandSpec {
            id: CAPTION_BANNER,
            label: "Caption Banner",
            menu: &[],
            shortcut: None,
            params: r##"{"x0":i32,"y0":i32,"x1":i32,"y1":i32,"text":text,"bgColor":color=#12171F,"accentColor":color=#31A1F3,"textColor":color=#FFFFFF}"##,
            enabled: has_doc,
            run: run_caption_banner,
            journal: true,
        },
        CommandSpec {
            id: SEAMLESS_OFFSET,
            label: "Seamless Offset",
            menu: &[],
            shortcut: None,
            params: r##"{"dx":-16384..16384=64,"dy":-16384..16384=64,"blendWidth":0..128=12}"##,
            enabled: has_active_layer,
            run: run_seamless_offset,
            journal: true,
        },
    ]
}
