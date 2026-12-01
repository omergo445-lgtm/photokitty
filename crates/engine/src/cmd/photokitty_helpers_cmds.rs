//! PhotoKitty 10 Everyday Utility & Workflow Helper Commands:
//! 1. `layer.photokitty.resizeRect` — Backing command for Interactive 8-Handle Resize Tool
//! 2. `image.photokitty.aspectCropPad` — Image › PhotoKitty Helpers › Aspect-Ratio Crop & Pad…
//! 3. `layer.photokitty.quickCutout` — Layer › PhotoKitty Helpers › Quick Subject Cutout Mask…
//! 4. `layer.photokitty.photoFrame` — Layer › PhotoKitty Helpers › Photo Border & Frame…
//! 5. `layer.photokitty.watermark` — Layer › PhotoKitty Helpers › Watermark Studio…
//! 6. `image.photokitty.autoHorizon` — Image › PhotoKitty Helpers › Auto-Horizon Straighten…
//! 7. `filter.photokitty.dustCleaner` — Filter › PhotoKitty Photo › Sensor Dust & Hot-Pixel Cleaner…
//! 8. `image.photokitty.photoGrid` — Image › PhotoKitty Helpers › Photo Collage & Grid…
//! 9. `layer.photokitty.autoOrganize` — Layer › PhotoKitty Helpers › Cleanup & Auto-Organize…
//! 10. `layer.photokitty.roundedShapeMask` — Layer › PhotoKitty Helpers › Rounded Corners & Shape Mask…

use std::collections::VecDeque;

use photocraft_color::{ColorMode, PixelFormat, SampleType};
use photocraft_doc::{Document, Layer, LayerContent, LayerMask, Locks, SmartFilter};
use photocraft_geom::{Rect, Size};
use photocraft_raster::{Surface, from_rgba_into};
use serde_json::{Value, json};

use crate::commands::CommandSpec;
use crate::{EngineError, Result, Session};

pub const RESIZE_RECT: &str = "layer.photokitty.resizeRect";
pub const ASPECT_CROP_PAD: &str = "image.photokitty.aspectCropPad";
pub const QUICK_CUTOUT: &str = "layer.photokitty.quickCutout";
pub const PHOTO_FRAME: &str = "layer.photokitty.photoFrame";
pub const WATERMARK: &str = "layer.photokitty.watermark";
pub const AUTO_HORIZON: &str = "image.photokitty.autoHorizon";
pub const DUST_CLEANER: &str = "filter.photokitty.dustCleaner";
pub const PHOTO_GRID: &str = "image.photokitty.photoGrid";
pub const AUTO_ORGANIZE: &str = "layer.photokitty.autoOrganize";
pub const ROUNDED_SHAPE_MASK: &str = "layer.photokitty.roundedShapeMask";

/// Maximum pixel buffer allocation for helper ops (32 MP cap against hostile inputs).
const MAX_PIXELS: u64 = 32 * 1024 * 1024;
const MAX_SIDE: u32 = 16_384;

// ---------- parameter helpers ----------

fn bad(cmd: &str, msg: impl Into<String>) -> EngineError {
    EngineError::BadParams { cmd: cmd.into(), msg: msg.into() }
}

fn ensure_object(cmd: &str, p: &Value) -> Result<()> {
    if p.is_null() || p.is_object() {
        Ok(())
    } else {
        Err(bad(cmd, "params must be a JSON object"))
    }
}

fn f_range(cmd: &str, p: &Value, key: &str, min: f32, max: f32, default: f32) -> Result<f32> {
    match p.get(key) {
        None | Some(Value::Null) => Ok(default),
        Some(v) => {
            let n = v.as_f64().ok_or_else(|| bad(cmd, format!("{key} must be a number")))?;
            if !n.is_finite() || n < f64::from(min) || n > f64::from(max) {
                return Err(bad(cmd, format!("{key} must be between {min} and {max}")));
            }
            Ok(n as f32)
        }
    }
}

fn i_range(cmd: &str, p: &Value, key: &str, min: i32, max: i32, default: i32) -> Result<i32> {
    match p.get(key) {
        None | Some(Value::Null) => Ok(default),
        Some(v) => {
            let n = v.as_i64().or_else(|| v.as_f64().filter(|x| x.is_finite()).map(|x| x.round() as i64));
            let n = n.ok_or_else(|| bad(cmd, format!("{key} must be an integer")))?;
            if n < i64::from(min) || n > i64::from(max) {
                return Err(bad(cmd, format!("{key} must be between {min} and {max}")));
            }
            Ok(n as i32)
        }
    }
}

fn bool_param(cmd: &str, p: &Value, key: &str, default: bool) -> Result<bool> {
    match p.get(key) {
        None | Some(Value::Null) => Ok(default),
        Some(v) => v.as_bool().ok_or_else(|| bad(cmd, format!("{key} must be a boolean"))),
    }
}

fn choice_param(cmd: &str, p: &Value, key: &str, allowed: &[&'static str], default: &'static str) -> Result<&'static str> {
    match p.get(key) {
        None | Some(Value::Null) => Ok(default),
        Some(Value::String(s)) => allowed
            .iter()
            .copied()
            .find(|&opt| opt == s.as_str())
            .ok_or_else(|| bad(cmd, format!("{key} must be one of {allowed:?}"))),
        _ => Err(bad(cmd, format!("{key} must be a string"))),
    }
}

fn text_param(cmd: &str, p: &Value, key: &str, default: &str) -> Result<String> {
    match p.get(key) {
        None | Some(Value::Null) => Ok(default.to_string()),
        Some(Value::String(s)) => {
            if s.is_empty() {
                Ok(default.to_string())
            } else {
                Ok(s.chars().take(128).collect())
            }
        }
        _ => Err(bad(cmd, format!("{key} must be a string"))),
    }
}

fn parse_color(cmd: &str, p: &Value, key: &str, default: [f32; 4]) -> Result<[f32; 4]> {
    match p.get(key) {
        None | Some(Value::Null) => Ok(default),
        Some(Value::String(s)) => {
            let hex = s.trim().trim_start_matches('#');
            if hex.len() == 6 || hex.len() == 8 {
                let r = u8::from_str_radix(&hex[0..2], 16).map_err(|_| bad(cmd, format!("invalid {key} hex")))?;
                let g = u8::from_str_radix(&hex[2..4], 16).map_err(|_| bad(cmd, format!("invalid {key} hex")))?;
                let b = u8::from_str_radix(&hex[4..6], 16).map_err(|_| bad(cmd, format!("invalid {key} hex")))?;
                let a = if hex.len() == 8 {
                    u8::from_str_radix(&hex[6..8], 16).map_err(|_| bad(cmd, format!("invalid {key} hex")))?
                } else {
                    255
                };
                Ok([f32::from(r) / 255.0, f32::from(g) / 255.0, f32::from(b) / 255.0, f32::from(a) / 255.0])
            } else {
                Err(bad(cmd, format!("{key} must be #RRGGBB or #RRGGBBAA")))
            }
        }
        Some(Value::Array(arr)) if arr.len() == 3 || arr.len() == 4 => {
            let mut out = [0.0f32, 0.0, 0.0, 1.0];
            for (idx, val) in arr.iter().enumerate() {
                let n = val.as_f64().filter(|x| x.is_finite()).ok_or_else(|| bad(cmd, format!("{key} channel must be finite")))?;
                let norm = if n > 1.0 { (n / 255.0).clamp(0.0, 1.0) } else { n.clamp(0.0, 1.0) };
                if let Some(slot) = out.get_mut(idx) {
                    *slot = norm as f32;
                }
            }
            Ok(out)
        }
        _ => Err(bad(cmd, format!("{key} must be a hex color or RGBA array"))),
    }
}

fn has_doc(s: &Session) -> std::result::Result<(), String> {
    if s.active().is_some() { Ok(()) } else { Err("no document open".into()) }
}

fn has_active_layer(s: &Session) -> std::result::Result<(), String> {
    let st = s.active().ok_or("no document open")?;
    if st.active_layer.is_some() { Ok(()) } else { Err("no active layer".into()) }
}

fn filterable_rgb_or_gray(s: &Session) -> std::result::Result<(), String> {
    let st = s.active().ok_or("no document open")?;
    if !matches!(st.doc.mode, ColorMode::Rgb | ColorMode::Grayscale) {
        return Err(format!("requires RGB or Grayscale document (current: {:?})", st.doc.mode));
    }
    let id = st.active_layer.ok_or("no active layer")?;
    let l = st.doc.layer(id).ok_or("no active layer")?;
    match l.content {
        LayerContent::Raster(_) | LayerContent::Smart(_) => Ok(()),
        _ => Err("requires a raster or smart layer".into()),
    }
}

fn luma(c: [f32; 3]) -> f32 {
    0.2126 * c[0] + 0.7152 * c[1] + 0.0722 * c[2]
}

fn unlock_if_background(doc: &mut Document, id: photocraft_doc::LayerId) {
    if doc.is_background(id)
        && let Some(l) = doc.layer_mut(id)
    {
        if l.name == "Background" {
            l.name = "Layer 0".into();
        }
        l.locks = Locks::default();
    }
}

// ---------- fast resampling & blur helpers ----------

fn sample_bilinear(src: &[[f32; 4]], w: usize, h: usize, fx: f32, fy: f32) -> [f32; 4] {
    if w == 0 || h == 0 || !fx.is_finite() || !fy.is_finite() {
        return [0.0; 4];
    }
    let x = fx.clamp(0.0, (w - 1) as f32);
    let y = fy.clamp(0.0, (h - 1) as f32);
    let x0 = x.floor() as usize;
    let y0 = y.floor() as usize;
    let x1 = (x0 + 1).min(w - 1);
    let y1 = (y0 + 1).min(h - 1);
    let tx = x - x0 as f32;
    let ty = y - y0 as f32;
    let p00 = src.get(y0 * w + x0).copied().unwrap_or([0.0; 4]);
    let p10 = src.get(y0 * w + x1).copied().unwrap_or([0.0; 4]);
    let p01 = src.get(y1 * w + x0).copied().unwrap_or([0.0; 4]);
    let p11 = src.get(y1 * w + x1).copied().unwrap_or([0.0; 4]);
    let mut out = [0.0f32; 4];
    for c in 0..4 {
        let top = p00[c] + (p10[c] - p00[c]) * tx;
        let bot = p01[c] + (p11[c] - p01[c]) * tx;
        out[c] = top + (bot - top) * ty;
    }
    out
}

fn sample_nearest(src: &[[f32; 4]], w: usize, h: usize, fx: f32, fy: f32) -> [f32; 4] {
    if w == 0 || h == 0 || !fx.is_finite() || !fy.is_finite() {
        return [0.0; 4];
    }
    let x = (fx.round().clamp(0.0, (w - 1) as f32)) as usize;
    let y = (fy.round().clamp(0.0, (h - 1) as f32)) as usize;
    src.get(y * w + x).copied().unwrap_or([0.0; 4])
}

fn cubic_weight(x: f32) -> f32 {
    let a = -0.5f32;
    let ax = x.abs();
    if ax <= 1.0 {
        (a + 2.0) * ax * ax * ax - (a + 3.0) * ax * ax + 1.0
    } else if ax < 2.0 {
        a * ax * ax * ax - 5.0 * a * ax * ax + 8.0 * a * ax - 4.0 * a
    } else {
        0.0
    }
}

fn sample_bicubic(src: &[[f32; 4]], w: usize, h: usize, fx: f32, fy: f32) -> [f32; 4] {
    if w < 4 || h < 4 {
        return sample_bilinear(src, w, h, fx, fy);
    }
    if !fx.is_finite() || !fy.is_finite() {
        return [0.0; 4];
    }
    let ix = fx.floor() as isize;
    let iy = fy.floor() as isize;
    let dx = fx - ix as f32;
    let dy = fy - iy as f32;
    let mut acc = [0.0f32; 4];
    let mut wsum = 0.0f32;
    for ky in -1..=2 {
        let wy = cubic_weight(ky as f32 - dy);
        let sy = (iy + ky).clamp(0, (h - 1) as isize) as usize;
        for kx in -1..=2 {
            let wx = cubic_weight(kx as f32 - dx);
            let wt = wx * wy;
            let sx = (ix + kx).clamp(0, (w - 1) as isize) as usize;
            let p = src.get(sy * w + sx).copied().unwrap_or([0.0; 4]);
            for c in 0..4 {
                acc[c] += p[c] * wt;
            }
            wsum += wt;
        }
    }
    if wsum.abs() > 1e-6 {
        for v in &mut acc {
            *v = (*v / wsum).clamp(0.0, 1.0);
        }
    }
    acc
}

fn resample_rgba(src: &[[f32; 4]], sw: usize, sh: usize, dw: usize, dh: usize, mode: &str) -> Vec<[f32; 4]> {
    let mut dst = vec![[0.0f32; 4]; dw.saturating_mul(dh)];
    if sw == 0 || sh == 0 || dw == 0 || dh == 0 {
        return dst;
    }
    let sx_scale = sw as f32 / dw as f32;
    let sy_scale = sh as f32 / dh as f32;
    for y in 0..dh {
        let fy = (y as f32 + 0.5) * sy_scale - 0.5;
        for x in 0..dw {
            let fx = (x as f32 + 0.5) * sx_scale - 0.5;
            let c = match mode {
                "nearest" => sample_nearest(src, sw, sh, fx, fy),
                "bilinear" => sample_bilinear(src, sw, sh, fx, fy),
                _ => sample_bicubic(src, sw, sh, fx, fy),
            };
            if let Some(slot) = dst.get_mut(y * dw + x) {
                *slot = c;
            }
        }
    }
    dst
}

fn box_blur_rgba(src: &[[f32; 4]], w: usize, h: usize, radius: usize) -> Vec<[f32; 4]> {
    if radius == 0 || w == 0 || h == 0 {
        return src.to_vec();
    }
    let r = radius.min(64);
    let mut tmp = vec![[0.0f32; 4]; w * h];
    let mut dst = vec![[0.0f32; 4]; w * h];
    let win = (2 * r + 1) as f32;
    for y in 0..h {
        let row = y * w;
        let mut sum = [0.0f32; 4];
        for k in -(r as isize)..=(r as isize) {
            let sx = k.clamp(0, (w - 1) as isize) as usize;
            let p = src[row + sx];
            for c in 0..4 {
                sum[c] += p[c];
            }
        }
        for x in 0..w {
            tmp[row + x] = [sum[0] / win, sum[1] / win, sum[2] / win, sum[3] / win];
            let rem = (x as isize - r as isize).clamp(0, (w - 1) as isize) as usize;
            let add = (x as isize + r as isize + 1).clamp(0, (w - 1) as isize) as usize;
            let pr = src[row + rem];
            let pa = src[row + add];
            for c in 0..4 {
                sum[c] += pa[c] - pr[c];
            }
        }
    }
    for x in 0..w {
        let mut sum = [0.0f32; 4];
        for k in -(r as isize)..=(r as isize) {
            let sy = k.clamp(0, (h - 1) as isize) as usize;
            let p = tmp[sy * w + x];
            for c in 0..4 {
                sum[c] += p[c];
            }
        }
        for y in 0..h {
            dst[y * w + x] = [sum[0] / win, sum[1] / win, sum[2] / win, sum[3] / win];
            let rem = (y as isize - r as isize).clamp(0, (h - 1) as isize) as usize;
            let add = (y as isize + r as isize + 1).clamp(0, (h - 1) as isize) as usize;
            let pr = tmp[rem * w + x];
            let pa = tmp[add * w + x];
            for c in 0..4 {
                sum[c] += pa[c] - pr[c];
            }
        }
    }
    dst
}

fn box_blur_f32(src: &[f32], w: usize, h: usize, radius: usize) -> Vec<f32> {
    if radius == 0 || w == 0 || h == 0 {
        return src.to_vec();
    }
    let r = radius.min(48);
    let mut tmp = vec![0.0f32; w * h];
    let mut dst = vec![0.0f32; w * h];
    let win = (2 * r + 1) as f32;
    for y in 0..h {
        let row = y * w;
        let mut sum = 0.0f32;
        for k in -(r as isize)..=(r as isize) {
            let sx = k.clamp(0, (w - 1) as isize) as usize;
            sum += src[row + sx];
        }
        for x in 0..w {
            tmp[row + x] = sum / win;
            let rem = (x as isize - r as isize).clamp(0, (w - 1) as isize) as usize;
            let add = (x as isize + r as isize + 1).clamp(0, (w - 1) as isize) as usize;
            sum += src[row + add] - src[row + rem];
        }
    }
    for x in 0..w {
        let mut sum = 0.0f32;
        for k in -(r as isize)..=(r as isize) {
            let sy = k.clamp(0, (h - 1) as isize) as usize;
            sum += tmp[sy * w + x];
        }
        for y in 0..h {
            dst[y * w + x] = sum / win;
            let rem = (y as isize - r as isize).clamp(0, (h - 1) as isize) as usize;
            let add = (y as isize + r as isize + 1).clamp(0, (h - 1) as isize) as usize;
            sum += tmp[add * w + x] - tmp[rem * w + x];
        }
    }
    dst
}

fn surface_from_rgba(fmt: PixelFormat, rect: Rect, rgba: &[[f32; 4]]) -> Surface {
    let n = fmt.channels();
    let mut data = vec![0.0f32; rgba.len().saturating_mul(n)];
    for (p, dst) in rgba.iter().zip(data.chunks_exact_mut(n)) {
        from_rgba_into(&fmt, *p, dst);
    }
    let mut s = Surface::new(fmt);
    if !rect.is_empty() && !data.is_empty() {
        s.write_region(rect, &data);
        s.prune();
    }
    s
}

fn translate_surface(surf: &Surface, dx: i32, dy: i32) -> Surface {
    let b = photocraft_compose::bounds::content_bounds(surf);
    if b.is_empty() || (dx == 0 && dy == 0) {
        return surf.clone();
    }
    let n_px = u64::from(b.width()) * u64::from(b.height());
    if n_px == 0 || n_px > MAX_PIXELS {
        return surf.clone();
    }
    let mut rgba = vec![[0.0f32; 4]; n_px as usize];
    surf.read_rgba_into(b, &mut rgba);
    surface_from_rgba(surf.format(), b.translate(dx, dy), &rgba)
}

fn translate_layer_tree(layer: &mut Layer, dx: i32, dy: i32) {
    if dx == 0 && dy == 0 {
        return;
    }
    if let LayerContent::Raster(s) = &mut layer.content {
        *s = translate_surface(s, dx, dy);
    }
    if let Some(m) = &mut layer.mask {
        let b = photocraft_compose::bounds::content_bounds(&m.surface);
        if !b.is_empty() {
            let n_px = u64::from(b.width()) * u64::from(b.height());
            if n_px > 0 && n_px <= MAX_PIXELS {
                let mut raw = vec![0.0f32; n_px as usize];
                m.surface.read_region_into(b, &mut raw);
                let mut ns = Surface::with_default(m.surface.format(), &m.surface.default_pixel());
                ns.write_region(b.translate(dx, dy), &raw);
                ns.prune();
                m.surface = ns;
            }
        }
    }
    if let Some(children) = layer.children_mut() {
        for ch in children {
            translate_layer_tree(ch, dx, dy);
        }
    }
}

fn mix_by_selection(orig: &Surface, edited: &Surface, sel: &Surface) -> Surface {
    let fmt = orig.format();
    let b = photocraft_compose::bounds::content_bounds(orig).union(&photocraft_compose::bounds::content_bounds(edited));
    if b.is_empty() {
        return orig.clone();
    }
    let n_px = u64::from(b.width()) * u64::from(b.height());
    if n_px == 0 || n_px > MAX_PIXELS {
        return edited.clone();
    }
    let len = n_px as usize;
    let mut o_px = vec![[0.0f32; 4]; len];
    let mut e_px = vec![[0.0f32; 4]; len];
    orig.read_rgba_into(b, &mut o_px);
    edited.read_rgba_into(b, &mut e_px);
    let mut mask = vec![0.0f32; len];
    sel.read_region_into(b, &mut mask);
    for ((o, e), &m) in o_px.iter_mut().zip(e_px.iter()).zip(mask.iter()) {
        let t = m.clamp(0.0, 1.0);
        for c in 0..4 {
            o[c] = o[c] + (e[c] - o[c]) * t;
        }
    }
    surface_from_rgba(fmt, b, &o_px)
}

// ---------- Feature 1 backing command: layer.photokitty.resizeRect ----------

fn run_resize_rect(s: &mut Session, p: &Value) -> Result<Value> {
    ensure_object(RESIZE_RECT, p)?;
    let x0 = i_range(RESIZE_RECT, p, "x0", -300_000, 300_000, 0)?;
    let y0 = i_range(RESIZE_RECT, p, "y0", -300_000, 300_000, 0)?;
    let x1 = i_range(RESIZE_RECT, p, "x1", -300_000, 300_000, 100)?;
    let y1 = i_range(RESIZE_RECT, p, "y1", -300_000, 300_000, 100)?;
    let resample = choice_param(RESIZE_RECT, p, "resample", &["bicubic", "bilinear", "nearest"], "bicubic")?;
    let unlock_bg = bool_param(RESIZE_RECT, p, "unlockBackground", true)?;

    if x1 <= x0 || y1 <= y0 {
        return Err(bad(RESIZE_RECT, "target rectangle must have positive width and height"));
    }
    let dst_rect = Rect::new(x0, y0, x1, y1);
    let dw = dst_rect.width();
    let dh = dst_rect.height();
    if dw > MAX_SIDE || dh > MAX_SIDE || u64::from(dw) * u64::from(dh) > MAX_PIXELS {
        return Err(bad(RESIZE_RECT, format!("target dimensions {dw}×{dh} exceed safety limit")));
    }

    let id = crate::commands::layer_param(s, p)?;
    s.edit("Resize Layer", |doc: &mut Document, _| {
        if unlock_bg {
            unlock_if_background(doc, id);
        }
        let locks = doc.effective_locks(id);
        let canvas = doc.bounds();
        let l = doc.layer_mut(id).ok_or(EngineError::NoLayer(id))?;
        if locks.all || locks.pixels {
            return Err(EngineError::Other(format!("layer \"{}\" is locked", l.name)));
        }
        let LayerContent::Raster(surf) = &mut l.content else {
            return Err(EngineError::Other("Resize Tool requires a pixel layer".into()));
        };
        let mut src_rect = photocraft_compose::bounds::content_bounds(surf);
        if src_rect.is_empty() {
            src_rect = canvas;
        }
        let sw = src_rect.width() as usize;
        let sh = src_rect.height() as usize;
        let n_src = u64::from(src_rect.width()) * u64::from(src_rect.height());
        if n_src == 0 || n_src > MAX_PIXELS {
            return Err(EngineError::Other("source layer is too large to resize".into()));
        }
        let mut src_rgba = vec![[0.0f32; 4]; n_src as usize];
        surf.read_rgba_into(src_rect, &mut src_rgba);
        let out_rgba = resample_rgba(&src_rgba, sw, sh, dw as usize, dh as usize, resample);
        *surf = surface_from_rgba(surf.format(), dst_rect, &out_rgba);
        Ok(())
    })?;

    Ok(json!({ "layer": id.0, "rect": [x0, y0, x1, y1], "width": dw, "height": dh }))
}

// ---------- Feature 2: image.photokitty.aspectCropPad ----------

fn aspect_ratio_value(ratio: &str) -> (f64, f64) {
    match ratio {
        "4:5" => (4.0, 5.0),
        "16:9" => (16.0, 9.0),
        "9:16" => (9.0, 16.0),
        "3:2" => (3.0, 2.0),
        "21:9" => (21.0, 9.0),
        _ => (1.0, 1.0),
    }
}

fn saliency_focus_center(doc: &Document) -> (f64, f64) {
    let thumb = photocraft_compose::render_reduced(doc, 96, 96);
    let w = thumb.rect.width() as usize;
    let h = thumb.rect.height() as usize;
    if w < 3 || h < 3 || thumb.px.len() < w * h {
        return (0.5, 0.5);
    }
    let mut sum_w = 0.0f64;
    let mut sum_x = 0.0f64;
    let mut sum_y = 0.0f64;
    for y in 1..(h - 1) {
        for x in 1..(w - 1) {
            let idx = y * w + x;
            let c = luma([thumb.px[idx][0], thumb.px[idx][1], thumb.px[idx][2]]);
            let lx = luma([thumb.px[idx - 1][0], thumb.px[idx - 1][1], thumb.px[idx - 1][2]]);
            let rx = luma([thumb.px[idx + 1][0], thumb.px[idx + 1][1], thumb.px[idx + 1][2]]);
            let uy = luma([thumb.px[idx - w][0], thumb.px[idx - w][1], thumb.px[idx - w][2]]);
            let dy = luma([thumb.px[idx + w][0], thumb.px[idx + w][1], thumb.px[idx + w][2]]);
            let grad = f64::from((rx - lx).abs() + (dy - uy).abs() + (4.0 * c - lx - rx - uy - dy).abs() * 0.35);
            let wt = grad * grad + 0.002;
            sum_w += wt;
            sum_x += wt * ((x as f64 + 0.5) / w as f64);
            sum_y += wt * ((y as f64 + 0.5) / h as f64);
        }
    }
    if sum_w > 1e-6 {
        ((sum_x / sum_w).clamp(0.15, 0.85), (sum_y / sum_w).clamp(0.15, 0.85))
    } else {
        (0.5, 0.5)
    }
}

fn run_aspect_crop_pad(s: &mut Session, p: &Value) -> Result<Value> {
    ensure_object(ASPECT_CROP_PAD, p)?;
    let ratio = choice_param(ASPECT_CROP_PAD, p, "ratio", &["1:1", "4:5", "16:9", "9:16", "3:2", "21:9"], "1:1")?;
    let mode = choice_param(ASPECT_CROP_PAD, p, "mode", &["crop", "blurPad", "solidPad", "transparentPad"], "crop")?;
    let anchor = choice_param(ASPECT_CROP_PAD, p, "anchor", &["center", "focusWeighted", "top", "bottom", "left", "right"], "focusWeighted")?;
    let blur_radius = i_range(ASPECT_CROP_PAD, p, "blurRadius", 1, 60, 22)? as usize;
    let pad_color = parse_color(ASPECT_CROP_PAD, p, "padColor", [0.08, 0.09, 0.11, 1.0])?;

    let (rw, rh) = aspect_ratio_value(ratio);
    let target_aspect = rw / rh;
    let mut out_size = [0u32; 2];

    s.edit("Aspect-Ratio Crop & Pad", |doc: &mut Document, _| {
        let orig_w = doc.size.width.max(1);
        let orig_h = doc.size.height.max(1);
        let orig_aspect = f64::from(orig_w) / f64::from(orig_h);

        if mode == "crop" {
            let (cw, ch) = if orig_aspect > target_aspect {
                (((f64::from(orig_h) * target_aspect).round() as u32).clamp(1, orig_w), orig_h)
            } else {
                (orig_w, ((f64::from(orig_w) / target_aspect).round() as u32).clamp(1, orig_h))
            };
            let (fx, fy) = match anchor {
                "center" => (0.5, 0.5),
                "top" => (0.5, 0.0),
                "bottom" => (0.5, 1.0),
                "left" => (0.0, 0.5),
                "right" => (1.0, 0.5),
                _ => saliency_focus_center(doc),
            };
            let x0 = ((f64::from(orig_w) * fx - f64::from(cw) * 0.5).round() as i32).clamp(0, (orig_w - cw) as i32);
            let y0 = ((f64::from(orig_h) * fy - f64::from(ch) * 0.5).round() as i32).clamp(0, (orig_h - ch) as i32);
            for l in &mut doc.layers {
                translate_layer_tree(l, -x0, -y0);
            }
            doc.size = Size::new(cw, ch);
            doc.selection = None;
            out_size = [cw, ch];
        } else {
            let (nw, nh) = if orig_aspect > target_aspect {
                (orig_w, ((f64::from(orig_w) / target_aspect).round() as u32).clamp(orig_h, MAX_SIDE))
            } else {
                (((f64::from(orig_h) * target_aspect).round() as u32).clamp(orig_w, MAX_SIDE), orig_h)
            };
            if u64::from(nw) * u64::from(nh) > MAX_PIXELS {
                return Err(bad(ASPECT_CROP_PAD, format!("padded canvas {nw}×{nh} exceeds limit")));
            }
            let ox = ((nw - orig_w) / 2) as i32;
            let oy = ((nh - orig_h) / 2) as i32;
            let blur_backdrop = if mode == "blurPad" {
                let thumb = photocraft_compose::render_reduced(doc, 220, 220);
                let tw = thumb.rect.width() as usize;
                let th = thumb.rect.height() as usize;
                let rad = (blur_radius / 3).clamp(2, 24);
                let blurred = box_blur_rgba(&thumb.px, tw, th, rad);
                let mut darkened = blurred;
                for px in &mut darkened {
                    px[0] *= 0.72;
                    px[1] *= 0.72;
                    px[2] *= 0.72;
                    px[3] = 1.0;
                }
                let scaled = resample_rgba(&darkened, tw, th, nw as usize, nh as usize, "bilinear");
                Some(surface_from_rgba(doc.pixel_format(), Rect::new(0, 0, nw as i32, nh as i32), &scaled))
            } else if mode == "solidPad" {
                let fill = vec![pad_color; (nw as usize) * (nh as usize)];
                Some(surface_from_rgba(doc.pixel_format(), Rect::new(0, 0, nw as i32, nh as i32), &fill))
            } else {
                None
            };
            if let Some(bg_id) = doc.layers.first().filter(|l| doc.is_background(l.id)).map(|l| l.id) {
                unlock_if_background(doc, bg_id);
            }
            for l in &mut doc.layers {
                translate_layer_tree(l, ox, oy);
            }
            doc.size = Size::new(nw, nh);
            doc.selection = None;
            if let Some(bg_surf) = blur_backdrop {
                let bg_name = if mode == "blurPad" { "Blurred Aspect Backdrop" } else { "Aspect Pad Backdrop" };
                doc.layers.insert(0, Layer::new(bg_name, LayerContent::Raster(bg_surf)));
            }
            out_size = [nw, nh];
        }
        Ok(())
    })?;

    Ok(json!({ "ratio": ratio, "mode": mode, "width": out_size[0], "height": out_size[1] }))
}

// ---------- Feature 3: layer.photokitty.quickCutout ----------

fn estimate_border_bg_color(rgba: &[[f32; 4]], w: usize, h: usize) -> [f32; 3] {
    let mut bg_sum = [0.0f64; 3];
    let mut bg_cnt = 0u64;
    let mut add = |px: [f32; 4]| {
        if px[3] > 0.1 {
            bg_sum[0] += f64::from(px[0]);
            bg_sum[1] += f64::from(px[1]);
            bg_sum[2] += f64::from(px[2]);
            bg_cnt += 1;
        }
    };
    for x in 0..w {
        add(rgba[x]);
        add(rgba[h.saturating_sub(1) * w + x]);
    }
    for y in 0..h {
        add(rgba[y * w]);
        add(rgba[y * w + w.saturating_sub(1)]);
    }
    if bg_cnt > 0 {
        [(bg_sum[0] / bg_cnt as f64) as f32, (bg_sum[1] / bg_cnt as f64) as f32, (bg_sum[2] / bg_cnt as f64) as f32]
    } else {
        [1.0, 1.0, 1.0]
    }
}

fn run_quick_cutout(s: &mut Session, p: &Value) -> Result<Value> {
    ensure_object(QUICK_CUTOUT, p)?;
    let method = choice_param(QUICK_CUTOUT, p, "method", &["cornerFlood", "colorKey", "lumaBright", "lumaDark"], "cornerFlood")?;
    let tolerance = f_range(QUICK_CUTOUT, p, "tolerance", 1.0, 100.0, 26.0)?;
    let feather = i_range(QUICK_CUTOUT, p, "feather", 0, 30, 2)? as usize;
    let decontaminate = f_range(QUICK_CUTOUT, p, "decontaminate", 0.0, 100.0, 35.0)?;
    let invert = bool_param(QUICK_CUTOUT, p, "invert", false)?;

    let id = crate::commands::layer_param(s, p)?;
    let tol = (tolerance / 100.0) * 0.85;
    let soft = (tol * 0.35).max(0.03);
    let decon = (decontaminate / 100.0).clamp(0.0, 1.0);

    s.edit("Quick Subject Cutout Mask", |doc: &mut Document, _| {
        unlock_if_background(doc, id);
        let canvas = doc.bounds();
        let l = doc.layer_mut(id).ok_or(EngineError::NoLayer(id))?;
        let LayerContent::Raster(surf) = &mut l.content else {
            return Err(EngineError::Other("Quick Subject Cutout requires a pixel layer".into()));
        };
        let (w, h) = (canvas.width() as usize, canvas.height() as usize);
        let n_px = u64::from(canvas.width()) * u64::from(canvas.height());
        if n_px == 0 || n_px > MAX_PIXELS {
            return Err(EngineError::Other("canvas is too large for Quick Subject Cutout".into()));
        }
        let len = n_px as usize;
        let mut rgba = vec![[0.0f32; 4]; len];
        surf.read_rgba_into(canvas, &mut rgba);

        let bg_ref = estimate_border_bg_color(&rgba, w, h);

        let color_dist = |p: [f32; 4]| -> f32 {
            let dr = p[0] - bg_ref[0];
            let dg = p[1] - bg_ref[1];
            let db = p[2] - bg_ref[2];
            (dr * dr + dg * dg + db * db).sqrt() / 1.732_050_8
        };

        let mut mask = vec![1.0f32; len];
        match method {
            "cornerFlood" => {
                let mut visited = vec![false; len];
                let mut q = VecDeque::new();
                for x in 0..w {
                    for &y in &[0usize, h.saturating_sub(1)] {
                        let idx = y * w + x;
                        if !visited[idx] && color_dist(rgba[idx]) <= tol + soft {
                            visited[idx] = true;
                            q.push_back(idx);
                        }
                    }
                }
                for y in 0..h {
                    for &x in &[0usize, w.saturating_sub(1)] {
                        let idx = y * w + x;
                        if !visited[idx] && color_dist(rgba[idx]) <= tol + soft {
                            visited[idx] = true;
                            q.push_back(idx);
                        }
                    }
                }
                while let Some(idx) = q.pop_front() {
                    let d = color_dist(rgba[idx]);
                    let m = if d <= tol { 0.0 } else { ((d - tol) / soft).clamp(0.0, 1.0) };
                    mask[idx] = m;
                    if d <= tol + soft * 0.5 {
                        let x = idx % w;
                        let y = idx / w;
                        for (nx, ny) in [
                            (x.wrapping_sub(1), y),
                            (x + 1, y),
                            (x, y.wrapping_sub(1)),
                            (x, y + 1),
                        ] {
                            if nx < w && ny < h {
                                let nidx = ny * w + nx;
                                if !visited[nidx] && color_dist(rgba[nidx]) <= tol + soft {
                                    visited[nidx] = true;
                                    q.push_back(nidx);
                                }
                            }
                        }
                    }
                }
            }
            "colorKey" => {
                for (i, &px) in rgba.iter().enumerate() {
                    let d = color_dist(px);
                    mask[i] = ((d - tol) / soft).clamp(0.0, 1.0);
                }
            }
            "lumaBright" => {
                let thr = (1.0 - tol).clamp(0.05, 0.98);
                for (i, &px) in rgba.iter().enumerate() {
                    let lv = luma([px[0], px[1], px[2]]);
                    mask[i] = ((thr - lv) / soft + 0.5).clamp(0.0, 1.0);
                }
            }
            _ => {
                // lumaDark
                let thr = tol.clamp(0.02, 0.95);
                for (i, &px) in rgba.iter().enumerate() {
                    let lv = luma([px[0], px[1], px[2]]);
                    mask[i] = ((lv - thr) / soft + 0.5).clamp(0.0, 1.0);
                }
            }
        }

        if feather > 0 {
            mask = box_blur_f32(&mask, w, h, feather);
        }
        if invert {
            for v in &mut mask {
                *v = 1.0 - *v;
            }
        }

        // Edge color decontamination on semi-transparent fringe pixels
        if decon > 0.01 {
            let mut changed = false;
            for (px, &m) in rgba.iter_mut().zip(mask.iter()) {
                if m > 0.02 && m < 0.92 {
                    let k = (1.0 - m) * decon * 0.55;
                    for c in 0..3 {
                        px[c] = (px[c] + (px[c] - bg_ref[c]) * k).clamp(0.0, 1.0);
                    }
                    changed = true;
                }
            }
            if changed {
                *surf = surface_from_rgba(surf.format(), canvas, &rgba);
            }
        }

        let mut layer_mask = LayerMask::hide_all();
        layer_mask.surface.write_region(canvas, &mask);
        layer_mask.surface.prune();
        l.mask = Some(layer_mask);
        Ok(())
    })?;

    Ok(json!({ "layer": id.0, "method": method, "tolerance": tolerance, "feather": feather }))
}

// ---------- Feature 4: layer.photokitty.photoFrame ----------

fn run_photo_frame(s: &mut Session, p: &Value) -> Result<Value> {
    ensure_object(PHOTO_FRAME, p)?;
    let style = choice_param(PHOTO_FRAME, p, "style", &["minimal", "gallery", "polaroid", "filmStrip", "floatingCard"], "polaroid")?;
    let thickness = i_range(PHOTO_FRAME, p, "thickness", 2, 200, 36)?;
    let frame_color = parse_color(PHOTO_FRAME, p, "color", [0.96, 0.96, 0.94, 1.0])?;
    let expand = bool_param(PHOTO_FRAME, p, "expandCanvas", true)?;
    let shadow = f_range(PHOTO_FRAME, p, "shadow", 0.0, 100.0, 45.0)? / 100.0;

    let mut frame_layer_id = 0u64;
    s.edit("Photo Border & Frame", |doc: &mut Document, active| {
        let orig_w = doc.size.width as i32;
        let orig_h = doc.size.height as i32;
        let (pad_l, pad_t, pad_r, pad_b) = match style {
            "polaroid" => (thickness, thickness, thickness, (thickness * 3).min(480)),
            "gallery" => (thickness * 2, thickness * 2, thickness * 2, thickness * 2),
            "filmStrip" => (thickness, (thickness * 5 / 4).max(16), thickness, (thickness * 5 / 4).max(16)),
            "floatingCard" => (thickness * 2, thickness * 2, thickness * 2, thickness * 2),
            _ => (thickness, thickness, thickness, thickness),
        };

        let (cw, ch, inner) = if expand {
            let nw = (orig_w + pad_l + pad_r) as u32;
            let nh = (orig_h + pad_t + pad_b) as u32;
            if nw > MAX_SIDE || nh > MAX_SIDE || u64::from(nw) * u64::from(nh) > MAX_PIXELS {
                return Err(bad(PHOTO_FRAME, format!("expanded canvas {nw}×{nh} exceeds limit")));
            }
            if let Some(bg_id) = doc.layers.first().filter(|l| doc.is_background(l.id)).map(|l| l.id) {
                unlock_if_background(doc, bg_id);
            }
            for l in &mut doc.layers {
                translate_layer_tree(l, pad_l, pad_t);
            }
            doc.size = Size::new(nw, nh);
            (nw as usize, nh as usize, Rect::new(pad_l, pad_t, pad_l + orig_w, pad_t + orig_h))
        } else {
            let pl = pad_l.min(orig_w / 3);
            let pr = pad_r.min(orig_w / 3);
            let pt = pad_t.min(orig_h / 3);
            let pb = pad_b.min(orig_h / 2);
            (orig_w as usize, orig_h as usize, Rect::new(pl, pt, (orig_w - pr).max(pl + 1), (orig_h - pb).max(pt + 1)))
        };

        let mut rgba = vec![[0.0f32; 4]; cw * ch];
        let base_col = if style == "filmStrip" { [0.07, 0.07, 0.08, 1.0] } else { frame_color };
        let bevel_dark = [base_col[0] * 0.72, base_col[1] * 0.72, base_col[2] * 0.72, 1.0];

        for y in 0..ch {
            let yi = y as i32;
            for x in 0..cw {
                let xi = x as i32;
                let inside = xi >= inner.x0 && xi < inner.x1 && yi >= inner.y0 && yi < inner.y1;
                if inside {
                    // Inner hairline bevel on gallery / polaroid
                    if matches!(style, "gallery" | "polaroid")
                        && (xi == inner.x0 || xi == inner.x1 - 1 || yi == inner.y0 || yi == inner.y1 - 1)
                    {
                        rgba[y * cw + x] = [0.0, 0.0, 0.0, 0.25];
                    }
                    continue;
                }
                let mut px = base_col;
                if style == "gallery" {
                    let dist = (inner.x0 - xi).max(xi - inner.x1 + 1).max(inner.y0 - yi).max(yi - inner.y1 + 1);
                    if dist <= 2 {
                        px = bevel_dark;
                    }
                } else if style == "filmStrip" {
                    // Punch clean 35mm sprocket holes in top and bottom rebates
                    let in_top_band = yi >= (pad_t / 4) && yi <= (pad_t * 3 / 4);
                    let in_bot_band = yi >= (ch as i32 - pad_b * 3 / 4) && yi <= (ch as i32 - pad_b / 4);
                    let pitch = (pad_t.max(16) * 2) as usize;
                    let hole_w = (pitch * 4 / 10).max(4);
                    if (in_top_band || in_bot_band) && (x % pitch) < hole_w {
                        px = [0.92, 0.93, 0.95, 1.0];
                    }
                } else if style == "floatingCard" {
                    let dx = if xi < inner.x0 { inner.x0 - xi } else if xi >= inner.x1 { xi - inner.x1 + 1 } else { 0 };
                    let dy = if yi < inner.y0 { inner.y0 - yi } else if yi >= inner.y1 { yi - inner.y1 + 1 } else { 0 };
                    let off_y = (dy - (thickness / 6).max(2)).max(0);
                    let d = ((dx * dx + off_y * off_y) as f32).sqrt();
                    let spread = (thickness as f32 * 0.9).max(8.0);
                    let s_alpha = ((1.0 - d / spread).clamp(0.0, 1.0)).powi(2) * shadow * 0.55;
                    px = [
                        base_col[0] * (1.0 - s_alpha),
                        base_col[1] * (1.0 - s_alpha),
                        base_col[2] * (1.0 - s_alpha),
                        1.0,
                    ];
                }
                rgba[y * cw + x] = px;
            }
        }

        let surf = surface_from_rgba(doc.pixel_format(), Rect::new(0, 0, cw as i32, ch as i32), &rgba);
        let layer = Layer::new(format!("Photo Frame ({style})"), LayerContent::Raster(surf));
        frame_layer_id = layer.id.0;
        let new_id = layer.id;
        doc.layers.push(layer);
        *active = Some(new_id);
        Ok(())
    })?;

    Ok(json!({ "layer": frame_layer_id, "style": style, "thickness": thickness }))
}

// ---------- Feature 5: layer.photokitty.watermark ----------

/// Crisp 5×7 bitmap glyphs for watermark rendering without system font dependencies.
fn glyph_5x7(ch: char) -> [u8; 7] {
    match ch.to_ascii_uppercase() {
        'A' => [0b01110, 0b10001, 0b10001, 0b11111, 0b10001, 0b10001, 0b10001],
        'B' => [0b11110, 0b10001, 0b10001, 0b11110, 0b10001, 0b10001, 0b11110],
        'C' => [0b01110, 0b10001, 0b10000, 0b10000, 0b10000, 0b10001, 0b01110],
        'D' => [0b11110, 0b10001, 0b10001, 0b10001, 0b10001, 0b10001, 0b11110],
        'E' => [0b11111, 0b10000, 0b10000, 0b11110, 0b10000, 0b10000, 0b11111],
        'F' => [0b11111, 0b10000, 0b10000, 0b11110, 0b10000, 0b10000, 0b10000],
        'G' => [0b01110, 0b10001, 0b10000, 0b10111, 0b10001, 0b10001, 0b01111],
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
        '0' => [0b01110, 0b10001, 0b10011, 0b10101, 0b11001, 0b10001, 0b01110],
        '1' => [0b00100, 0b01100, 0b00100, 0b00100, 0b00100, 0b00100, 0b01110],
        '2' => [0b01110, 0b10001, 0b00001, 0b00110, 0b01000, 0b10000, 0b11111],
        '3' => [0b11110, 0b00001, 0b00001, 0b01110, 0b00001, 0b00001, 0b11110],
        '4' => [0b00010, 0b00110, 0b01010, 0b10010, 0b11111, 0b00010, 0b00010],
        '5' => [0b11111, 0b10000, 0b11110, 0b00001, 0b00001, 0b10001, 0b01110],
        '6' => [0b01110, 0b10000, 0b11110, 0b10001, 0b10001, 0b10001, 0b01110],
        '7' => [0b11111, 0b00001, 0b00010, 0b00100, 0b01000, 0b01000, 0b01000],
        '8' => [0b01110, 0b10001, 0b10001, 0b01110, 0b10001, 0b10001, 0b01110],
        '9' => [0b01110, 0b10001, 0b10001, 0b01111, 0b00001, 0b00001, 0b01110],
        '©' => [0b01110, 0b10001, 0b10111, 0b10100, 0b10111, 0b10001, 0b01110],
        '.' => [0b00000, 0b00000, 0b00000, 0b00000, 0b00000, 0b01100, 0b01100],
        ',' => [0b00000, 0b00000, 0b00000, 0b00000, 0b00100, 0b00100, 0b01000],
        '-' => [0b00000, 0b00000, 0b00000, 0b11111, 0b00000, 0b00000, 0b00000],
        '_' => [0b00000, 0b00000, 0b00000, 0b00000, 0b00000, 0b00000, 0b11111],
        '/' => [0b00001, 0b00010, 0b00010, 0b00100, 0b01000, 0b01000, 0b10000],
        ':' => [0b00000, 0b00100, 0b00100, 0b00000, 0b00100, 0b00100, 0b00000],
        '@' => [0b01110, 0b10001, 0b10111, 0b10101, 0b10111, 0b10000, 0b01110],
        '!' => [0b00100, 0b00100, 0b00100, 0b00100, 0b00100, 0b00000, 0b00100],
        ' ' => [0b00000; 7],
        _ => [0b00000, 0b01110, 0b01010, 0b01010, 0b01110, 0b00000, 0b00000],
    }
}

fn rasterize_text_bitmap(text: &str, px_scale: usize) -> (usize, usize, Vec<f32>) {
    let chars: Vec<char> = text.chars().collect();
    if chars.is_empty() {
        return (1, 1, vec![0.0]);
    }
    let scale = px_scale.clamp(1, 24);
    let bw = (chars.len() * 6).saturating_sub(1) * scale;
    let bh = 7 * scale;
    let mut alpha = vec![0.0f32; bw * bh];
    for (ci, &ch) in chars.iter().enumerate() {
        let g = glyph_5x7(ch);
        let ox = ci * 6 * scale;
        for (gy, &row_bits) in g.iter().enumerate() {
            for gx in 0..5 {
                if (row_bits >> (4 - gx)) & 1 != 0 {
                    for sy in 0..scale {
                        for sx in 0..scale {
                            let x = ox + gx * scale + sx;
                            let y = gy * scale + sy;
                            if x < bw && y < bh {
                                alpha[y * bw + x] = 1.0;
                            }
                        }
                    }
                }
            }
        }
    }
    (bw, bh, alpha)
}

struct StampBitmap<'a> {
    alpha: &'a [f32],
    w: usize,
    h: usize,
}

#[derive(Clone, Copy)]
struct StampStyle {
    angle_deg: f32,
    color: [f32; 4],
    shadow: bool,
}

fn blend_stamp(dst: &mut [[f32; 4]], canvas_size: (usize, usize), stamp: &StampBitmap<'_>, center: (f32, f32), style: StampStyle) {
    let (cw, ch) = canvas_size;
    let (cx, cy) = center;
    let (sw, sh) = (stamp.w, stamp.h);
    let rad = style.angle_deg.to_radians();
    let (cos_a, sin_a) = (rad.cos(), rad.sin());
    let half_w = sw as f32 * 0.5;
    let half_h = sh as f32 * 0.5;
    let bound = (half_w.hypot(half_h) + 6.0).ceil() as isize;
    let x0 = ((cx as isize - bound).max(0) as usize).min(cw);
    let x1 = ((cx as isize + bound + 1).min(cw as isize).max(0)) as usize;
    let y0 = ((cy as isize - bound).max(0) as usize).min(ch);
    let y1 = ((cy as isize + bound + 1).min(ch as isize).max(0)) as usize;

    let sample_stamp = |px: f32, py: f32| -> f32 {
        let dx = px - cx;
        let dy = py - cy;
        let lx = dx * cos_a + dy * sin_a + half_w;
        let ly = -dx * sin_a + dy * cos_a + half_h;
        if lx < 0.0 || ly < 0.0 || lx >= sw as f32 || ly >= sh as f32 {
            return 0.0;
        }
        stamp.alpha[(ly as usize) * sw + (lx as usize)]
    };

    for y in y0..y1 {
        for x in x0..x1 {
            let a_fg = sample_stamp(x as f32, y as f32) * style.color[3];
            let a_sh = if style.shadow { sample_stamp(x as f32 - 2.0, y as f32 - 2.0) * style.color[3] * 0.55 } else { 0.0 };
            if a_fg <= 1e-4 && a_sh <= 1e-4 {
                continue;
            }
            let dst_px = &mut dst[y * cw + x];
            if a_sh > 1e-4 {
                let prev_a = dst_px[3];
                let out_a = a_sh + prev_a * (1.0 - a_sh);
                if out_a > 1e-5 {
                    for ch in dst_px.iter_mut().take(3) {
                        *ch = (*ch * prev_a * (1.0 - a_sh)) / out_a;
                    }
                    dst_px[3] = out_a;
                }
            }
            if a_fg > 1e-4 {
                let out_a = a_fg + dst_px[3] * (1.0 - a_fg);
                if out_a > 1e-5 {
                    for c in 0..3 {
                        dst_px[c] = (style.color[c] * a_fg + dst_px[c] * dst_px[3] * (1.0 - a_fg)) / out_a;
                    }
                    dst_px[3] = out_a;
                }
            }
        }
    }
}

fn run_watermark(s: &mut Session, p: &Value) -> Result<Value> {
    ensure_object(WATERMARK, p)?;
    let text = text_param(WATERMARK, p, "text", "© PhotoKitty")?;
    if text.trim().is_empty() {
        return Err(bad(WATERMARK, "text cannot be empty"));
    }
    let placement = choice_param(WATERMARK, p, "placement", &["bottomRight", "bottomLeft", "topRight", "topLeft", "center", "tiledDiagonal"], "bottomRight")?;
    let scale_pct = f_range(WATERMARK, p, "scale", 5.0, 100.0, 28.0)?;
    let opacity = f_range(WATERMARK, p, "opacity", 5.0, 100.0, 45.0)? / 100.0;
    let angle = f_range(WATERMARK, p, "angle", -45.0, 45.0, -25.0)?;
    let mut color = parse_color(WATERMARK, p, "color", [1.0, 1.0, 1.0, 1.0])?;
    color[3] = 1.0;
    let shadow = bool_param(WATERMARK, p, "shadow", true)?;

    let mut layer_id_out = 0u64;
    s.edit("Watermark Studio", |doc: &mut Document, active| {
        let (cw, ch) = (doc.size.width as usize, doc.size.height as usize);
        let n_px = u64::from(doc.size.width) * u64::from(doc.size.height);
        if n_px == 0 || n_px > MAX_PIXELS {
            return Err(EngineError::Other("canvas is too large for Watermark Studio".into()));
        }
        let px_scale = ((cw.min(ch) as f32 * (scale_pct / 100.0) / 36.0).round() as usize).clamp(1, 20);
        let (sw, sh, stamp_alpha) = rasterize_text_bitmap(&text, px_scale);
        let stamp = StampBitmap { alpha: &stamp_alpha, w: sw, h: sh };
        let mut rgba = vec![[0.0f32; 4]; cw * ch];
        let margin = ((cw.min(ch) as f32) * 0.045).clamp(10.0, 96.0);
        let angled = StampStyle { angle_deg: angle, color, shadow };
        let straight = StampStyle { angle_deg: 0.0, color, shadow };

        match placement {
            "tiledDiagonal" => {
                let step_x = (sw as f32 * 1.65).max(80.0);
                let step_y = (sh as f32 * 4.5).max(64.0);
                let mut row = 0usize;
                let mut y = -step_y;
                while y < ch as f32 + step_y {
                    let stagger = if row % 2 == 1 { step_x * 0.5 } else { 0.0 };
                    let mut x = -step_x + stagger;
                    while x < cw as f32 + step_x {
                        blend_stamp(&mut rgba, (cw, ch), &stamp, (x, y), angled);
                        x += step_x;
                    }
                    y += step_y;
                    row += 1;
                }
            }
            "topLeft" => blend_stamp(&mut rgba, (cw, ch), &stamp, (margin + sw as f32 * 0.5, margin + sh as f32 * 0.5), straight),
            "topRight" => blend_stamp(&mut rgba, (cw, ch), &stamp, (cw as f32 - margin - sw as f32 * 0.5, margin + sh as f32 * 0.5), straight),
            "bottomLeft" => blend_stamp(&mut rgba, (cw, ch), &stamp, (margin + sw as f32 * 0.5, ch as f32 - margin - sh as f32 * 0.5), straight),
            "center" => blend_stamp(&mut rgba, (cw, ch), &stamp, (cw as f32 * 0.5, ch as f32 * 0.5), angled),
            _ => blend_stamp(&mut rgba, (cw, ch), &stamp, (cw as f32 - margin - sw as f32 * 0.5, ch as f32 - margin - sh as f32 * 0.5), straight),
        }

        let surf = surface_from_rgba(doc.pixel_format(), doc.bounds(), &rgba);
        let mut layer = Layer::new(format!("Watermark — {}", text.trim()), LayerContent::Raster(surf));
        layer.opacity = opacity;
        layer_id_out = layer.id.0;
        let new_id = layer.id;
        doc.layers.push(layer);
        *active = Some(new_id);
        Ok(())
    })?;

    Ok(json!({ "layer": layer_id_out, "placement": placement, "text": text }))
}

// ---------- Feature 6: image.photokitty.autoHorizon ----------

fn estimate_horizon_angle_deg(doc: &Document) -> f32 {
    let thumb = photocraft_compose::render_reduced(doc, 160, 160);
    let w = thumb.rect.width() as usize;
    let h = thumb.rect.height() as usize;
    if w < 5 || h < 5 || thumb.px.len() < w * h {
        return 0.0;
    }
    // Histogram over [-15.0, +15.0] deg at 0.5 deg bins (61 bins)
    let mut bins = [0.0f64; 61];
    for y in 1..(h - 1) {
        for x in 1..(w - 1) {
            let at = |ix: usize, iy: usize| luma([thumb.px[iy * w + ix][0], thumb.px[iy * w + ix][1], thumb.px[iy * w + ix][2]]);
            let gx = -at(x - 1, y - 1) - 2.0 * at(x - 1, y) - at(x - 1, y + 1) + at(x + 1, y - 1) + 2.0 * at(x + 1, y) + at(x + 1, y + 1);
            let gy = -at(x - 1, y - 1) - 2.0 * at(x, y - 1) - at(x + 1, y - 1) + at(x - 1, y + 1) + 2.0 * at(x, y + 1) + at(x + 1, y + 1);
            let mag = gx.hypot(gy);
            if mag < 0.14 {
                continue;
            }
            // Edge tangent angle relative to horizontal/vertical
            let mut deg = gy.atan2(gx).to_degrees() - 90.0;
            while deg > 45.0 {
                deg -= 90.0;
            }
            while deg < -45.0 {
                deg += 90.0;
            }
            if (-15.0..=15.0).contains(&deg) {
                let bin = ((deg + 15.0) * 2.0).round() as usize;
                if let Some(slot) = bins.get_mut(bin.min(60)) {
                    *slot += f64::from(mag);
                }
            }
        }
    }
    let mut best_bin = 30usize;
    let mut best_val = 0.0f64;
    for (bi, &v) in bins.iter().enumerate() {
        if v > best_val {
            best_val = v;
            best_bin = bi;
        }
    }
    if best_val < 1.0 { 0.0 } else { -(best_bin as f32 * 0.5 - 15.0) }
}

fn inscribed_rect_size(w: f64, h: f64, angle_rad: f64) -> (u32, u32) {
    let a = angle_rad.abs();
    if a < 1e-4 {
        return (w.round().max(1.0) as u32, h.round().max(1.0) as u32);
    }
    let (sa, ca) = a.sin_cos();
    let long_side = w.max(h);
    let short_side = w.min(h);
    let (nw, nh) = if short_side <= 2.0 * sa * ca * long_side {
        let x = 0.5 * short_side;
        if w >= h { (x / sa, x / ca) } else { (x / ca, x / sa) }
    } else {
        let cos2a = ca * ca - sa * sa;
        ((w * ca - h * sa) / cos2a, (h * ca - w * sa) / cos2a)
    };
    (nw.floor().clamp(1.0, w) as u32, nh.floor().clamp(1.0, h) as u32)
}

fn rotate_surface_about(surf: &Surface, src_bounds: Rect, dst_w: u32, dst_h: u32, angle_rad: f32) -> Surface {
    let sw = src_bounds.width() as usize;
    let sh = src_bounds.height() as usize;
    let dw = dst_w as usize;
    let dh = dst_h as usize;
    let n_src = u64::from(src_bounds.width()) * u64::from(src_bounds.height());
    let n_dst = u64::from(dst_w) * u64::from(dst_h);
    if n_src == 0 || n_dst == 0 || n_src > MAX_PIXELS || n_dst > MAX_PIXELS {
        return surf.clone();
    }
    let mut src_rgba = vec![[0.0f32; 4]; n_src as usize];
    surf.read_rgba_into(src_bounds, &mut src_rgba);
    let mut dst_rgba = vec![[0.0f32; 4]; n_dst as usize];
    let (ca, sa) = (angle_rad.cos(), angle_rad.sin());
    let scx = sw as f32 * 0.5;
    let scy = sh as f32 * 0.5;
    let dcx = dw as f32 * 0.5;
    let dcy = dh as f32 * 0.5;
    for y in 0..dh {
        let dy = y as f32 + 0.5 - dcy;
        for x in 0..dw {
            let dx = x as f32 + 0.5 - dcx;
            let sx = dx * ca + dy * sa + scx - 0.5;
            let sy = -dx * sa + dy * ca + scy - 0.5;
            if sx >= 0.0 && sy >= 0.0 && sx <= (sw - 1) as f32 && sy <= (sh - 1) as f32 {
                dst_rgba[y * dw + x] = sample_bilinear(&src_rgba, sw, sh, sx, sy);
            }
        }
    }
    surface_from_rgba(surf.format(), Rect::new(0, 0, dst_w as i32, dst_h as i32), &dst_rgba)
}

fn run_auto_horizon(s: &mut Session, p: &Value) -> Result<Value> {
    ensure_object(AUTO_HORIZON, p)?;
    let auto_detect = bool_param(AUTO_HORIZON, p, "autoDetect", true)?;
    let offset = f_range(AUTO_HORIZON, p, "angleOffset", -25.0, 25.0, 0.0)?;
    let auto_crop = bool_param(AUTO_HORIZON, p, "autoCrop", true)?;

    let mut applied_angle = 0.0f32;
    let mut new_size = [0u32; 2];

    s.edit("Auto-Horizon Straighten", |doc: &mut Document, _| {
        let detected = if auto_detect { estimate_horizon_angle_deg(doc) } else { 0.0 };
        applied_angle = (detected + offset).clamp(-45.0, 45.0);
        let bounds = doc.bounds();
        let rad = applied_angle.to_radians();
        let (nw, nh) = if auto_crop {
            inscribed_rect_size(f64::from(doc.size.width), f64::from(doc.size.height), f64::from(rad))
        } else {
            (doc.size.width, doc.size.height)
        };
        if applied_angle.abs() >= 0.02 {
            fn rotate_layers(layers: &mut [Layer], bounds: Rect, nw: u32, nh: u32, rad: f32) {
                for l in layers {
                    if let LayerContent::Raster(s) = &mut l.content {
                        *s = rotate_surface_about(s, bounds, nw, nh, rad);
                    }
                    if let Some(ch) = l.children_mut() {
                        rotate_layers(ch, bounds, nw, nh, rad);
                    }
                }
            }
            rotate_layers(&mut doc.layers, bounds, nw, nh, rad);
            doc.size = Size::new(nw, nh);
            doc.selection = None;
        }
        new_size = [doc.size.width, doc.size.height];
        Ok(())
    })?;

    Ok(json!({ "angle": applied_angle, "width": new_size[0], "height": new_size[1], "autoCrop": auto_crop }))
}

// ---------- Feature 7: filter.photokitty.dustCleaner ----------

pub fn apply_dust_cleaner_surface(surf: &Surface, canvas: Rect, radius: usize, threshold: f32, mode: &str) -> Surface {
    let area = photocraft_compose::bounds::content_bounds(surf).intersect(&canvas);
    if area.is_empty() {
        return surf.clone();
    }
    let n_px = u64::from(area.width()) * u64::from(area.height());
    if n_px == 0 || n_px > MAX_PIXELS {
        return surf.clone();
    }
    let (w, h) = (area.width() as usize, area.height() as usize);
    let mut src = vec![[0.0f32; 4]; n_px as usize];
    surf.read_rgba_into(area, &mut src);
    let mut out = src.clone();
    let r = radius.clamp(1, 6) as isize;
    let thr = (threshold / 100.0).clamp(0.02, 0.95) * 0.55;
    let is_f32 = surf.format().sample == SampleType::F32;

    let mut ring_l = Vec::with_capacity(64);
    let mut ring_px = Vec::with_capacity(64);

    for y in 0..h {
        for x in 0..w {
            let idx = y * w + x;
            let p = src[idx];
            if p[3] < 0.05 {
                continue;
            }
            let pl = luma([p[0], p[1], p[2]]);
            ring_l.clear();
            ring_px.clear();
            for ky in -r..=r {
                let ny = (y as isize + ky).clamp(0, (h - 1) as isize) as usize;
                for kx in -r..=r {
                    if kx == 0 && ky == 0 {
                        continue;
                    }
                    // Sample the perimeter ring for speed on larger radii
                    if r > 2 && kx.abs() < r && ky.abs() < r {
                        continue;
                    }
                    let nx = (x as isize + kx).clamp(0, (w - 1) as isize) as usize;
                    let q = src[ny * w + nx];
                    ring_l.push(luma([q[0], q[1], q[2]]));
                    ring_px.push(q);
                }
            }
            if ring_l.is_empty() {
                continue;
            }
            ring_l.sort_by(f32::total_cmp);
            let med_l = ring_l[ring_l.len() / 2];
            let diff = pl - med_l;
            let outlier = match mode {
                "hotPixels" => diff > thr,
                "darkDust" => -diff > thr,
                _ => diff.abs() > thr,
            };
            if outlier {
                let mut rs: Vec<f32> = ring_px.iter().map(|q| q[0]).collect();
                let mut gs: Vec<f32> = ring_px.iter().map(|q| q[1]).collect();
                let mut bs: Vec<f32> = ring_px.iter().map(|q| q[2]).collect();
                rs.sort_by(f32::total_cmp);
                gs.sort_by(f32::total_cmp);
                bs.sort_by(f32::total_cmp);
                let mid = rs.len() / 2;
                let mut rep = [rs[mid], gs[mid], bs[mid], p[3]];
                if !is_f32 {
                    for v in rep.iter_mut().take(3) {
                        *v = v.clamp(0.0, 1.0);
                    }
                }
                out[idx] = rep;
            }
        }
    }
    surface_from_rgba(surf.format(), area, &out)
}

/// Live-preview & Smart Filter hook called by `filters::apply_filter_to_surface_in`.
pub fn apply_to_surface(id: &str, p: &Value, surf: &Surface, canvas: Rect) -> Option<Surface> {
    if id != DUST_CLEANER {
        return None;
    }
    let radius = i_range(id, p, "radius", 1, 6, 2).ok()? as usize;
    let threshold = f_range(id, p, "threshold", 5.0, 100.0, 28.0).ok()?;
    let mode = choice_param(id, p, "mode", &["both", "hotPixels", "darkDust"], "both").ok()?;
    Some(apply_dust_cleaner_surface(surf, canvas, radius, threshold, mode))
}

fn run_dust_cleaner(s: &mut Session, p: &Value) -> Result<Value> {
    ensure_object(DUST_CLEANER, p)?;
    let radius = i_range(DUST_CLEANER, p, "radius", 1, 6, 2)? as usize;
    let threshold = f_range(DUST_CLEANER, p, "threshold", 5.0, 100.0, 28.0)?;
    let mode = choice_param(DUST_CLEANER, p, "mode", &["both", "hotPixels", "darkDust"], "both")?;
    let id = crate::commands::layer_param(s, p)?;

    s.edit("Sensor Dust & Hot-Pixel Cleaner", |doc: &mut Document, _| {
        let canvas = doc.bounds();
        let selection = doc.selection.clone();
        let locks = doc.effective_locks(id);
        let l = doc.layer_mut(id).ok_or(EngineError::NoLayer(id))?;
        if locks.all || locks.pixels {
            return Err(EngineError::Other(format!("layer \"{}\" is locked", l.name)));
        }
        if let LayerContent::Smart(_) = l.content {
            let mut stored = p.clone();
            if let Value::Object(m) = &mut stored {
                m.remove("layer");
            }
            let sf = SmartFilter {
                command: DUST_CLEANER.to_string(),
                params: stored,
                blend: photocraft_color::BlendMode::Normal,
                opacity: 1.0,
                visible: true,
            };
            return crate::smart_cmds::add_smart_filter(doc, id, sf, selection.as_ref());
        }
        let LayerContent::Raster(surf) = &mut l.content else {
            return Err(EngineError::Other("Sensor Dust & Hot-Pixel Cleaner requires a pixel or smart layer".into()));
        };
        let out = apply_dust_cleaner_surface(surf, canvas, radius, threshold, mode);
        *surf = match &selection {
            Some(sel) => mix_by_selection(surf, &out, sel),
            None => out,
        };
        Ok(())
    })?;

    Ok(json!({ "layer": id.0, "radius": radius, "threshold": threshold, "mode": mode }))
}

// ---------- Feature 8: image.photokitty.photoGrid ----------

fn run_photo_grid(s: &mut Session, p: &Value) -> Result<Value> {
    ensure_object(PHOTO_GRID, p)?;
    let layout = choice_param(PHOTO_GRID, p, "layout", &["diptych2x1", "stacked1x2", "triptych3x1", "grid2x2", "grid3x3"], "diptych2x1")?;
    let gutter = i_range(PHOTO_GRID, p, "gutter", 0, 80, 16)? as usize;
    let corner_r = f_range(PHOTO_GRID, p, "cornerRadius", 0.0, 60.0, 12.0)?;
    let fit = choice_param(PHOTO_GRID, p, "fit", &["cover", "contain"], "cover")?;
    let bg = parse_color(PHOTO_GRID, p, "background", [0.08, 0.09, 0.11, 1.0])?;

    let (cols, rows) = match layout {
        "stacked1x2" => (1usize, 2usize),
        "triptych3x1" => (3, 1),
        "grid2x2" => (2, 2),
        "grid3x3" => (3, 3),
        _ => (2, 1),
    };

    let mut grid_layer_id = 0u64;
    s.edit("Photo Collage & Grid", |doc: &mut Document, active| {
        let cw = doc.size.width as usize;
        let ch = doc.size.height as usize;
        let n_px = u64::from(doc.size.width) * u64::from(doc.size.height);
        if n_px == 0 || n_px > MAX_PIXELS {
            return Err(EngineError::Other("canvas is too large for Photo Collage Grid".into()));
        }
        let mut sources: Vec<(usize, usize, Vec<[f32; 4]>)> = Vec::new();
        for l in doc.layers.iter().rev() {
            if !l.visible {
                continue;
            }
            if let LayerContent::Raster(surf) = &l.content {
                let mut b = photocraft_compose::bounds::content_bounds(surf);
                if b.is_empty() {
                    b = doc.bounds();
                }
                let bn = u64::from(b.width()) * u64::from(b.height());
                if bn > 0 && bn <= MAX_PIXELS {
                    let mut px = vec![[0.0f32; 4]; bn as usize];
                    surf.read_rgba_into(b, &mut px);
                    sources.push((b.width() as usize, b.height() as usize, px));
                }
            }
        }
        if sources.is_empty() {
            let comp = photocraft_compose::flatten_to_surface(doc, doc.pixel_format(), None);
            let mut px = vec![[0.0f32; 4]; n_px as usize];
            comp.read_rgba_into(doc.bounds(), &mut px);
            sources.push((cw, ch, px));
        }

        let total_gx = gutter * (cols + 1);
        let total_gy = gutter * (rows + 1);
        let cell_w = cw.saturating_sub(total_gx).max(cols) / cols;
        let cell_h = ch.saturating_sub(total_gy).max(rows) / rows;
        let mut out = vec![bg; cw * ch];

        for row in 0..rows {
            for col in 0..cols {
                let cell_idx = row * cols + col;
                let (sw, sh, ref src_px) = sources[cell_idx % sources.len()];
                let ox = gutter + col * (cell_w + gutter);
                let oy = gutter + row * (cell_h + gutter);
                let sx_ratio = sw as f32 / cell_w.max(1) as f32;
                let sy_ratio = sh as f32 / cell_h.max(1) as f32;
                let scale = if fit == "contain" { sx_ratio.max(sy_ratio) } else { sx_ratio.min(sy_ratio) };
                let rad = corner_r.min((cell_w.min(cell_h) as f32) * 0.45);
                for y in 0..cell_h {
                    let dy = oy + y;
                    if dy >= ch {
                        continue;
                    }
                    for x in 0..cell_w {
                        let dx = ox + x;
                        if dx >= cw {
                            continue;
                        }
                        // Rounded corner SDF inside cell
                        let cov = if rad > 0.5 {
                            let hx = cell_w as f32 * 0.5 - rad;
                            let hy = cell_h as f32 * 0.5 - rad;
                            let px = (x as f32 + 0.5 - cell_w as f32 * 0.5).abs() - hx;
                            let py = (y as f32 + 0.5 - cell_h as f32 * 0.5).abs() - hy;
                            let sdf = px.max(0.0).hypot(py.max(0.0)) + px.max(py).min(0.0) - rad;
                            (0.5 - sdf).clamp(0.0, 1.0)
                        } else {
                            1.0
                        };
                        if cov <= 1e-3 {
                            continue;
                        }
                        let fx = (x as f32 + 0.5 - cell_w as f32 * 0.5) * scale + sw as f32 * 0.5 - 0.5;
                        let fy = (y as f32 + 0.5 - cell_h as f32 * 0.5) * scale + sh as f32 * 0.5 - 0.5;
                        if fx >= 0.0 && fy >= 0.0 && fx <= (sw - 1) as f32 && fy <= (sh - 1) as f32 {
                            let sample = sample_bilinear(src_px, sw, sh, fx, fy);
                            let a = sample[3] * cov;
                            let dst_px = &mut out[dy * cw + dx];
                            for c in 0..3 {
                                dst_px[c] = dst_px[c] * (1.0 - a) + sample[c] * a;
                            }
                            dst_px[3] = 1.0;
                        }
                    }
                }
            }
        }

        let surf = surface_from_rgba(doc.pixel_format(), doc.bounds(), &out);
        let layer = Layer::new(format!("Photo Collage ({layout})"), LayerContent::Raster(surf));
        grid_layer_id = layer.id.0;
        let new_id = layer.id;
        doc.layers.push(layer);
        *active = Some(new_id);
        Ok(())
    })?;

    Ok(json!({ "layer": grid_layer_id, "layout": layout, "cells": cols * rows }))
}

// ---------- Feature 9: layer.photokitty.autoOrganize ----------

fn run_auto_organize(s: &mut Session, p: &Value) -> Result<Value> {
    ensure_object(AUTO_ORGANIZE, p)?;
    let delete_empty = bool_param(AUTO_ORGANIZE, p, "deleteEmpty", true)?;
    let auto_name = bool_param(AUTO_ORGANIZE, p, "autoName", true)?;
    let group_adj = bool_param(AUTO_ORGANIZE, p, "groupAdjustments", true)?;
    let fit_mode = choice_param(AUTO_ORGANIZE, p, "fitActiveToCanvas", &["none", "center", "fit", "fill"], "none")?;

    let mut removed = 0usize;
    let mut renamed = 0usize;
    let mut grouped = 0usize;

    s.edit("Cleanup & Auto-Organize Layers", |doc: &mut Document, active| {
        // 1. Delete completely empty transparent raster layers (keeping at least 1 layer)
        if delete_empty && doc.layers.len() > 1 {
            let before = doc.layers.len();
            let bg_id = doc.layers.first().filter(|l| doc.is_background(l.id)).map(|l| l.id);
            doc.layers.retain(|l| {
                let empty_raster = matches!(&l.content, LayerContent::Raster(s) if photocraft_compose::bounds::content_bounds(s).is_empty())
                    && Some(l.id) != bg_id;
                if empty_raster && (before - removed > 1) {
                    removed += 1;
                    false
                } else {
                    true
                }
            });
        }

        // 2. Auto-name generic "Layer N" layers by content kind
        if auto_name {
            let mut counters = [0usize; 5];
            for l in &mut doc.layers {
                let is_generic = l.name.starts_with("Layer ") || l.name.trim().is_empty();
                if !is_generic {
                    continue;
                }
                let (idx, prefix) = match &l.content {
                    LayerContent::Adjustment(a) => {
                        l.name = format!("{} Adjustment", a.label());
                        renamed += 1;
                        continue;
                    }
                    LayerContent::Text(_) => (0, "Text"),
                    LayerContent::Shape(_) => (1, "Shape"),
                    LayerContent::Smart(_) => (2, "Smart Object"),
                    LayerContent::Group(_) => (3, "Group"),
                    _ => (4, "Photo Layer"),
                };
                counters[idx] += 1;
                l.name = format!("{prefix} {}", counters[idx]);
                renamed += 1;
            }
        }

        // 3. Group top-level adjustment layers into "Color & Tone"
        if group_adj {
            let mut adjs = Vec::new();
            let mut rest = Vec::new();
            for l in std::mem::take(&mut doc.layers) {
                if matches!(l.content, LayerContent::Adjustment(_)) {
                    adjs.push(l);
                } else {
                    rest.push(l);
                }
            }
            grouped = adjs.len();
            doc.layers = rest;
            if !adjs.is_empty() {
                doc.layers.push(Layer::group("Color & Tone", adjs));
            }
        }

        // 4. Optional Fit / Fill / Center active layer to canvas
        if fit_mode != "none"
            && let Some(aid) = *active
            && doc.layer(aid).is_some()
        {
            unlock_if_background(doc, aid);
            let canvas = doc.bounds();
            if let Some(l) = doc.layer_mut(aid)
                && let LayerContent::Raster(surf) = &mut l.content
            {
                let b = photocraft_compose::bounds::content_bounds(surf);
                if !b.is_empty() {
                    if fit_mode == "center" {
                        let dx = (canvas.width() as i32 - b.width() as i32) / 2 - b.x0;
                        let dy = (canvas.height() as i32 - b.height() as i32) / 2 - b.y0;
                        *surf = translate_surface(surf, dx, dy);
                    } else {
                        let sx = f64::from(canvas.width()) / f64::from(b.width());
                        let sy = f64::from(canvas.height()) / f64::from(b.height());
                        let scale = if fit_mode == "fill" { sx.max(sy) } else { sx.min(sy) };
                        let dw = ((f64::from(b.width()) * scale).round() as u32).clamp(1, MAX_SIDE);
                        let dh = ((f64::from(b.height()) * scale).round() as u32).clamp(1, MAX_SIDE);
                        let n_src = u64::from(b.width()) * u64::from(b.height());
                        let n_dst = u64::from(dw) * u64::from(dh);
                        if n_src <= MAX_PIXELS && n_dst <= MAX_PIXELS {
                            let mut src_rgba = vec![[0.0f32; 4]; n_src as usize];
                            surf.read_rgba_into(b, &mut src_rgba);
                            let out_rgba = resample_rgba(&src_rgba, b.width() as usize, b.height() as usize, dw as usize, dh as usize, "bicubic");
                            let ox = (canvas.width() as i32 - dw as i32) / 2;
                            let oy = (canvas.height() as i32 - dh as i32) / 2;
                            *surf = surface_from_rgba(surf.format(), Rect::new(ox, oy, ox + dw as i32, oy + dh as i32), &out_rgba);
                        }
                    }
                }
            }
        }

        if active.is_some_and(|aid| doc.layer(aid).is_none()) {
            *active = doc.layers.last().map(|l| l.id);
        }
        Ok(())
    })?;

    Ok(json!({ "removedEmpty": removed, "renamed": renamed, "groupedAdjustments": grouped, "fitMode": fit_mode }))
}

// ---------- Feature 10: layer.photokitty.roundedShapeMask ----------

fn run_rounded_shape_mask(s: &mut Session, p: &Value) -> Result<Value> {
    ensure_object(ROUNDED_SHAPE_MASK, p)?;
    let shape = choice_param(ROUNDED_SHAPE_MASK, p, "shape", &["roundedRect", "circle", "squircle", "pill", "arch"], "roundedRect")?;
    let radius_pct = f_range(ROUNDED_SHAPE_MASK, p, "radius", 0.0, 50.0, 15.0)?;
    let padding_pct = f_range(ROUNDED_SHAPE_MASK, p, "padding", 0.0, 40.0, 0.0)?;
    let feather = f_range(ROUNDED_SHAPE_MASK, p, "feather", 0.0, 30.0, 1.0)?;

    let id = crate::commands::layer_param(s, p)?;

    s.edit("Rounded Corners & Shape Mask", |doc: &mut Document, _| {
        unlock_if_background(doc, id);
        let canvas = doc.bounds();
        let l = doc.layer_mut(id).ok_or(EngineError::NoLayer(id))?;
        let area = match &l.content {
            LayerContent::Raster(surf) => {
                let b = photocraft_compose::bounds::content_bounds(surf);
                if b.is_empty() { canvas } else { b }
            }
            _ => canvas,
        };
        let (w, h) = (area.width() as usize, area.height() as usize);
        let n_px = u64::from(area.width()) * u64::from(area.height());
        if n_px == 0 || n_px > MAX_PIXELS {
            return Err(EngineError::Other("layer area is too large for Shape Mask".into()));
        }
        let pad = (w.min(h) as f32) * (padding_pct / 100.0);
        let hw = (w as f32 * 0.5 - pad).max(1.0);
        let hh = (h as f32 * 0.5 - pad).max(1.0);
        let min_h = hw.min(hh);
        let r = (min_h * 2.0 * (radius_pct / 100.0)).clamp(0.0, min_h);
        let soft = feather.max(0.75);

        let mut mask = vec![0.0f32; w * h];
        for y in 0..h {
            let py = y as f32 + 0.5 - h as f32 * 0.5;
            for x in 0..w {
                let px = x as f32 + 0.5 - w as f32 * 0.5;
                let sdf = match shape {
                    "circle" => px.hypot(py) - min_h,
                    "squircle" => {
                        let nx = (px.abs() / hw).powi(4);
                        let ny = (py.abs() / hh).powi(4);
                        ((nx + ny).powf(0.25) - 1.0) * min_h
                    }
                    "pill" => {
                        let pr = min_h;
                        let qx = px.abs() - (hw - pr).max(0.0);
                        let qy = py.abs() - (hh - pr).max(0.0);
                        qx.max(0.0).hypot(qy.max(0.0)) + qx.max(qy).min(0.0) - pr
                    }
                    "arch" => {
                        // Top semicircle arch with flat square bottom
                        if py < -hh + hw {
                            let cy = -hh + hw;
                            px.hypot(py - cy) - hw
                        } else {
                            let qx = px.abs() - hw;
                            let qy = py - hh;
                            let top_q = -hh - py;
                            qx.max(qy).max(top_q)
                        }
                    }
                    _ => {
                        // roundedRect
                        let qx = px.abs() - (hw - r).max(0.0);
                        let qy = py.abs() - (hh - r).max(0.0);
                        qx.max(0.0).hypot(qy.max(0.0)) + qx.max(qy).min(0.0) - r
                    }
                };
                mask[y * w + x] = (0.5 - sdf / soft).clamp(0.0, 1.0);
            }
        }

        let mut layer_mask = LayerMask::hide_all();
        layer_mask.surface.write_region(area, &mask);
        layer_mask.surface.prune();
        l.mask = Some(layer_mask);
        Ok(())
    })?;

    Ok(json!({ "layer": id.0, "shape": shape, "radius": radius_pct, "feather": feather }))
}

// ---------- Command Registry Specs ----------

pub fn specs() -> Vec<CommandSpec> {
    vec![
        CommandSpec {
            id: RESIZE_RECT,
            label: "Resize Layer Bounds",
            menu: &[],
            shortcut: None,
            params: r##"{"x0":i32,"y0":i32,"x1":i32,"y1":i32,"resample":"bicubic|bilinear|nearest"="bicubic","unlockBackground":bool=true}"##,
            enabled: has_active_layer,
            run: run_resize_rect,
            journal: true,
        },
        CommandSpec {
            id: ASPECT_CROP_PAD,
            label: "Aspect-Ratio Crop & Pad…",
            menu: &["Image", "PhotoKitty Helpers"],
            shortcut: None,
            params: r##"{"ratio":"1:1|4:5|16:9|9:16|3:2|21:9"="1:1","mode":"crop|blurPad|solidPad|transparentPad"="crop","anchor":"center|focusWeighted|top|bottom|left|right"="focusWeighted","blurRadius":1..60=22,"padColor":color=#14161A}"##,
            enabled: has_doc,
            run: run_aspect_crop_pad,
            journal: true,
        },
        CommandSpec {
            id: QUICK_CUTOUT,
            label: "Quick Subject Cutout Mask…",
            menu: &["Layer", "PhotoKitty Helpers"],
            shortcut: None,
            params: r##"{"method":"cornerFlood|colorKey|lumaBright|lumaDark"="cornerFlood","tolerance":1..100=26,"feather":0..30=2,"decontaminate":0..100=35,"invert":bool=false}"##,
            enabled: has_active_layer,
            run: run_quick_cutout,
            journal: true,
        },
        CommandSpec {
            id: PHOTO_FRAME,
            label: "Photo Border & Frame…",
            menu: &["Layer", "PhotoKitty Helpers"],
            shortcut: None,
            params: r##"{"style":"minimal|gallery|polaroid|filmStrip|floatingCard"="polaroid","thickness":2..200=36,"color":color=#F6F5F0,"expandCanvas":bool=true,"shadow":0..100=45}"##,
            enabled: has_doc,
            run: run_photo_frame,
            journal: true,
        },
        CommandSpec {
            id: WATERMARK,
            label: "Watermark Studio…",
            menu: &["Layer", "PhotoKitty Helpers"],
            shortcut: None,
            params: r##"{"text":text,"placement":"bottomRight|bottomLeft|topRight|topLeft|center|tiledDiagonal"="bottomRight","scale":5..100=28,"opacity":5..100=45,"angle":-45..45=-25,"color":color=#FFFFFF,"shadow":bool=true}"##,
            enabled: has_doc,
            run: run_watermark,
            journal: true,
        },
        CommandSpec {
            id: AUTO_HORIZON,
            label: "Auto-Horizon Straighten…",
            menu: &["Image", "PhotoKitty Helpers"],
            shortcut: None,
            params: r##"{"autoDetect":bool=true,"angleOffset":-25..25=0,"autoCrop":bool=true}"##,
            enabled: has_doc,
            run: run_auto_horizon,
            journal: true,
        },
        CommandSpec {
            id: DUST_CLEANER,
            label: "Sensor Dust & Hot-Pixel Cleaner…",
            menu: &["Filter", "PhotoKitty Photo"],
            shortcut: None,
            params: r##"{"radius":1..6=2,"threshold":5..100=28,"mode":"both|hotPixels|darkDust"="both"}"##,
            enabled: filterable_rgb_or_gray,
            run: run_dust_cleaner,
            journal: true,
        },
        CommandSpec {
            id: PHOTO_GRID,
            label: "Photo Collage & Grid…",
            menu: &["Image", "PhotoKitty Helpers"],
            shortcut: None,
            params: r##"{"layout":"diptych2x1|stacked1x2|triptych3x1|grid2x2|grid3x3"="diptych2x1","gutter":0..80=16,"cornerRadius":0..60=12,"fit":"cover|contain"="cover","background":color=#14161A}"##,
            enabled: has_doc,
            run: run_photo_grid,
            journal: true,
        },
        CommandSpec {
            id: AUTO_ORGANIZE,
            label: "Cleanup & Auto-Organize…",
            menu: &["Layer", "PhotoKitty Helpers"],
            shortcut: None,
            params: r##"{"deleteEmpty":bool=true,"autoName":bool=true,"groupAdjustments":bool=true,"fitActiveToCanvas":"none|center|fit|fill"="none"}"##,
            enabled: has_doc,
            run: run_auto_organize,
            journal: true,
        },
        CommandSpec {
            id: ROUNDED_SHAPE_MASK,
            label: "Rounded Corners & Shape Mask…",
            menu: &["Layer", "PhotoKitty Helpers"],
            shortcut: None,
            params: r##"{"shape":"roundedRect|circle|squircle|pill|arch"="roundedRect","radius":0..50=15,"padding":0..40=0,"feather":0..30=1}"##,
            enabled: has_active_layer,
            run: run_rounded_shape_mask,
            journal: true,
        },
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_session() -> Session {
        let mut s = Session::new();
        s.execute("file.new", json!({"width": 48, "height": 32, "background": "white"})).unwrap();
        s.edit("paint test image", |doc, active| {
            let id = active.unwrap();
            unlock_if_background(doc, id);
            let bounds = doc.bounds();
            let l = doc.layer_mut(id).unwrap();
            let LayerContent::Raster(surf) = &mut l.content else { unreachable!() };
            let mut rgba = vec![[0.95f32, 0.95, 0.96, 1.0]; 48 * 32];
            for y in 8..24 {
                for x in 12..36 {
                    rgba[y * 48 + x] = [0.25, 0.55, 0.85, 1.0];
                }
            }
            // Add one hot pixel & one dark dust spot
            rgba[16 * 48 + 24] = [1.0, 1.0, 1.0, 1.0];
            rgba[14 * 48 + 20] = [0.0, 0.0, 0.0, 1.0];
            *surf = surface_from_rgba(surf.format(), bounds, &rgba);
            Ok(())
        })
        .unwrap();
        s
    }

    #[test]
    fn all_10_photokitty_helper_commands_execute_and_reject_bad_params() {
        let mut s = sample_session();

        // 1. layer.photokitty.resizeRect
        let r = s.execute(RESIZE_RECT, json!({"x0": 4, "y0": 4, "x1": 40, "y1": 28, "resample": "bicubic"})).unwrap();
        assert_eq!(r["width"], 36);
        assert!(s.execute(RESIZE_RECT, json!({"x0": 20, "y0": 20, "x1": 10, "y1": 10})).is_err());

        // 2. image.photokitty.aspectCropPad (crop + blurPad)
        let mut s2 = sample_session();
        let r = s2.execute(ASPECT_CROP_PAD, json!({"ratio": "1:1", "mode": "crop"})).unwrap();
        assert_eq!(r["width"], 32);
        assert_eq!(r["height"], 32);
        let r2 = s2.execute(ASPECT_CROP_PAD, json!({"ratio": "16:9", "mode": "blurPad"})).unwrap();
        assert!(r2["width"].as_u64().unwrap() > r2["height"].as_u64().unwrap());
        assert!(s2.execute(ASPECT_CROP_PAD, json!({"ratio": "invalid"})).is_err());

        // 3. layer.photokitty.quickCutout
        let mut s3 = sample_session();
        s3.execute(QUICK_CUTOUT, json!({"method": "cornerFlood", "tolerance": 25, "feather": 1})).unwrap();
        let active = s3.active().unwrap().active_layer.unwrap();
        assert!(s3.active().unwrap().doc.layer(active).unwrap().mask.is_some());
        assert!(s3.execute(QUICK_CUTOUT, json!({"tolerance": 500})).is_err());

        // 4. layer.photokitty.photoFrame
        let mut s4 = sample_session();
        for style in ["minimal", "gallery", "polaroid", "filmStrip", "floatingCard"] {
            s4.execute(PHOTO_FRAME, json!({"style": style, "thickness": 6, "expandCanvas": false})).unwrap();
        }
        assert!(s4.execute(PHOTO_FRAME, json!({"style": "bogus"})).is_err());

        // 5. layer.photokitty.watermark
        let mut s5 = sample_session();
        s5.execute(WATERMARK, json!({"text": "© PK", "placement": "tiledDiagonal", "scale": 25})).unwrap();
        assert!(s5.execute(WATERMARK, json!({"text": "   "})).is_err());

        // 6. image.photokitty.autoHorizon
        let mut s6 = sample_session();
        s6.execute(AUTO_HORIZON, json!({"autoDetect": true, "angleOffset": 2.5, "autoCrop": true})).unwrap();
        assert!(s6.execute(AUTO_HORIZON, json!({"angleOffset": 90.0})).is_err());

        // 7. filter.photokitty.dustCleaner
        let mut s7 = sample_session();
        s7.execute(DUST_CLEANER, json!({"radius": 2, "threshold": 20, "mode": "both"})).unwrap();
        assert!(s7.execute(DUST_CLEANER, json!({"radius": 99})).is_err());

        // 8. image.photokitty.photoGrid
        let mut s8 = sample_session();
        s8.execute(PHOTO_GRID, json!({"layout": "grid2x2", "gutter": 4, "cornerRadius": 4})).unwrap();
        assert!(s8.execute(PHOTO_GRID, json!({"layout": "nope"})).is_err());

        // 9. layer.photokitty.autoOrganize
        let mut s9 = sample_session();
        s9.execute("layer.new.layer", json!({"name": "Layer 1"})).unwrap();
        let res = s9.execute(AUTO_ORGANIZE, json!({"deleteEmpty": true, "autoName": true, "fitActiveToCanvas": "center"})).unwrap();
        assert_eq!(res["removedEmpty"], 1);
        assert!(s9.execute(AUTO_ORGANIZE, json!({"fitActiveToCanvas": "invalid"})).is_err());

        // 10. layer.photokitty.roundedShapeMask
        let mut s10 = sample_session();
        for shape in ["roundedRect", "circle", "squircle", "pill", "arch"] {
            s10.execute(ROUNDED_SHAPE_MASK, json!({"shape": shape, "radius": 20, "feather": 1})).unwrap();
        }
        let aid = s10.active().unwrap().active_layer.unwrap();
        assert!(s10.active().unwrap().doc.layer(aid).unwrap().mask.is_some());
        assert!(s10.execute(ROUNDED_SHAPE_MASK, json!({"shape": "triangle"})).is_err());
    }
}
