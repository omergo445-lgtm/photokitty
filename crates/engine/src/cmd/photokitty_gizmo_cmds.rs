//! PhotoKitty 30 Interactive Canvas Handle Tool Engine Commands (`tool.photokitty.*`):
//!
//! 1–5 (Transform & Geometry):
//! - `tool.photokitty.rotateRing` — Rotate active layer around arbitrary pivot point
//! - `tool.photokitty.skewShear` — Horizontal & vertical affine shear within target box
//! - `tool.photokitty.cornerPin` — 4-point inverse homography perspective mapping
//! - `tool.photokitty.mirrorAxis` — Flip or symmetry-reflect across an arbitrary 2-point axis
//! - `tool.photokitty.stepRepeat` — Stamp `count` spaced copies along a step vector
//!
//! 6–10 (Lighting, Focus & Depth):
//! - `tool.photokitty.spotlightCone` — Directional studio spotlight cone & ambient falloff
//! - `tool.photokitty.sunburstGlow` — Volumetric radial sunflare & warm highlight bloom
//! - `tool.photokitty.tiltShiftBand` — Parallel focus rails blurring outside the sharp band
//! - `tool.photokitty.radialBokeh` — Elliptical sharp subject ring with soft bokeh falloff
//! - `tool.photokitty.skyGradFilter` — Graduated neutral density / tint filter across horizon
//!
//! 11–15 (Privacy Redaction & Callouts):
//! - `tool.photokitty.pixelateBox` — Mosaic censor pixelation inside target box
//! - `tool.photokitty.blurRedactBox` — Frosted Gaussian redact blur with rounded corners
//! - `tool.photokitty.magnifierCallout` — Zoomed circular loupe callout with connector line
//! - `tool.photokitty.calloutArrow` — Anti-aliased curved/straight pointer arrow layer
//! - `tool.photokitty.stepBadge` — Numbered callout circle badge (`1`, `2`, `3`…) layer
//!
//! 16–20 (Framing, Shadow & Social):
//! - `tool.photokitty.cornerRounder` — Non-destructive rounded/squircle/chamfer mask
//! - `tool.photokitty.dropShadowPin` — Soft directional drop shadow layer behind active layer
//! - `tool.photokitty.polaroidMargin` — Interactive Polaroid / gallery border frame layer
//! - `tool.photokitty.splitCompareStamp` — Side-by-side layer comparison across divider line
//! - `tool.photokitty.socialAspectFrame` — Aspect-locked frame crop or blurred-backdrop pad
//!
//! 21–25 (Color, Tone & Retouch):
//! - `tool.photokitty.greyCardBalance` — White-balance layer from neutral sample circle
//! - `tool.photokitty.colorSplashPin` — Keep sampled subject hue vivid, desaturate outside
//! - `tool.photokitty.exposureZone` — Elliptical dodge/burn/vignette exposure zone
//! - `tool.photokitty.spotZapper` — Feather-blended luminance-matched patch heal from source
//! - `tool.photokitty.horizonLeveler` — Straighten along 2-point line with inscribed auto-crop
//!
//! 26–30 (Creative Studio & Graphic):
//! - `tool.photokitty.halftoneBox` — Retro comic halftone dot/line screen in target box
//! - `tool.photokitty.neonTubeFrame` — Glowing neon core & outer bloom tube frame layer
//! - `tool.photokitty.floorReflection` — Fading mirror reflection below a floor plane line
//! - `tool.photokitty.captionBanner` — Frosted lower-third / caption banner with accent stripe
//! - `tool.photokitty.seamlessOffset` — Toroidal wraparound pixel shift + seam cross-blend

mod callout_ops;
mod framing_ops;
mod lighting_ops;
mod retouch_ops;
mod studio_ops;
mod transform_ops;

use photocraft_color::PixelFormat;
use photocraft_doc::{Document, Layer, LayerContent, Locks};
use photocraft_geom::Rect;
use photocraft_raster::{Surface, from_rgba_into};
use serde_json::Value;

use crate::commands::CommandSpec;
use crate::{EngineError, Result, Session};

// 1–5: Transform & Geometry
pub const ROTATE_RING: &str = "tool.photokitty.rotateRing";
pub const SKEW_SHEAR: &str = "tool.photokitty.skewShear";
pub const CORNER_PIN: &str = "tool.photokitty.cornerPin";
pub const MIRROR_AXIS: &str = "tool.photokitty.mirrorAxis";
pub const STEP_REPEAT: &str = "tool.photokitty.stepRepeat";

// 6–10: Lighting, Focus & Depth
pub const SPOTLIGHT_CONE: &str = "tool.photokitty.spotlightCone";
pub const SUNBURST_GLOW: &str = "tool.photokitty.sunburstGlow";
pub const TILT_SHIFT_BAND: &str = "tool.photokitty.tiltShiftBand";
pub const RADIAL_BOKEH: &str = "tool.photokitty.radialBokeh";
pub const SKY_GRAD_FILTER: &str = "tool.photokitty.skyGradFilter";

// 11–15: Privacy Redaction & Callouts
pub const PIXELATE_BOX: &str = "tool.photokitty.pixelateBox";
pub const BLUR_REDACT_BOX: &str = "tool.photokitty.blurRedactBox";
pub const MAGNIFIER_CALLOUT: &str = "tool.photokitty.magnifierCallout";
pub const CALLOUT_ARROW: &str = "tool.photokitty.calloutArrow";
pub const STEP_BADGE: &str = "tool.photokitty.stepBadge";

// 16–20: Framing, Shadow & Social
pub const CORNER_ROUNDER: &str = "tool.photokitty.cornerRounder";
pub const DROP_SHADOW_PIN: &str = "tool.photokitty.dropShadowPin";
pub const POLAROID_MARGIN: &str = "tool.photokitty.polaroidMargin";
pub const SPLIT_COMPARE_STAMP: &str = "tool.photokitty.splitCompareStamp";
pub const SOCIAL_ASPECT_FRAME: &str = "tool.photokitty.socialAspectFrame";

// 21–25: Color, Tone & Retouch
pub const GREY_CARD_BALANCE: &str = "tool.photokitty.greyCardBalance";
pub const COLOR_SPLASH_PIN: &str = "tool.photokitty.colorSplashPin";
pub const EXPOSURE_ZONE: &str = "tool.photokitty.exposureZone";
pub const SPOT_ZAPPER: &str = "tool.photokitty.spotZapper";
pub const HORIZON_LEVELER: &str = "tool.photokitty.horizonLeveler";

// 26–30: Creative Studio & Graphic
pub const HALFTONE_BOX: &str = "tool.photokitty.halftoneBox";
pub const NEON_TUBE_FRAME: &str = "tool.photokitty.neonTubeFrame";
pub const FLOOR_REFLECTION: &str = "tool.photokitty.floorReflection";
pub const CAPTION_BANNER: &str = "tool.photokitty.captionBanner";
pub const SEAMLESS_OFFSET: &str = "tool.photokitty.seamlessOffset";

pub(super) const MAX_PIXELS: u64 = 32 * 1024 * 1024;
pub(super) const MAX_SIDE: u32 = 16_384;

pub(super) fn bad(cmd: &str, msg: impl Into<String>) -> EngineError {
    EngineError::BadParams { cmd: cmd.into(), msg: msg.into() }
}

pub(super) fn ensure_object(cmd: &str, p: &Value) -> Result<()> {
    if p.is_null() || p.is_object() {
        Ok(())
    } else {
        Err(bad(cmd, "params must be a JSON object"))
    }
}

pub(super) fn f_range(cmd: &str, p: &Value, key: &str, min: f32, max: f32, default: f32) -> Result<f32> {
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

pub(super) fn i_range(cmd: &str, p: &Value, key: &str, min: i32, max: i32, default: i32) -> Result<i32> {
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

pub(super) fn bool_param(cmd: &str, p: &Value, key: &str, default: bool) -> Result<bool> {
    match p.get(key) {
        None | Some(Value::Null) => Ok(default),
        Some(v) => v.as_bool().ok_or_else(|| bad(cmd, format!("{key} must be a boolean"))),
    }
}

pub(super) fn choice_param(cmd: &str, p: &Value, key: &str, allowed: &[&'static str], default: &'static str) -> Result<&'static str> {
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

pub(super) fn text_param(cmd: &str, p: &Value, key: &str, default: &str) -> Result<String> {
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

pub(super) fn parse_color(cmd: &str, p: &Value, key: &str, default: [f32; 4]) -> Result<[f32; 4]> {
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

pub(super) fn rect_params(cmd: &str, p: &Value, canvas: Rect) -> Result<Rect> {
    let x0 = i_range(cmd, p, "x0", -100_000, 100_000, canvas.x0)?;
    let y0 = i_range(cmd, p, "y0", -100_000, 100_000, canvas.y0)?;
    let x1 = i_range(cmd, p, "x1", -100_000, 100_000, canvas.x1)?;
    let y1 = i_range(cmd, p, "y1", -100_000, 100_000, canvas.y1)?;
    if x1 <= x0 || y1 <= y0 {
        return Err(bad(cmd, "box must have positive width and height"));
    }
    let r = Rect::new(x0, y0, x1, y1);
    if r.width() > MAX_SIDE || r.height() > MAX_SIDE || u64::from(r.width()) * u64::from(r.height()) > MAX_PIXELS {
        return Err(bad(cmd, "box dimensions exceed safety limit"));
    }
    Ok(r)
}

pub(super) fn has_doc(s: &Session) -> std::result::Result<(), String> {
    if s.active().is_some() { Ok(()) } else { Err("no document open".into()) }
}

pub(super) fn has_active_layer(s: &Session) -> std::result::Result<(), String> {
    let st = s.active().ok_or("no document open")?;
    if st.active_layer.is_some() { Ok(()) } else { Err("no active layer".into()) }
}

pub(super) fn unlock_if_background(doc: &mut Document, id: photocraft_doc::LayerId) {
    if doc.is_background(id)
        && let Some(l) = doc.layer_mut(id)
    {
        if l.name == "Background" {
            l.name = "Layer 0".into();
        }
        l.locks = Locks::default();
    }
}

pub(super) fn luma(c: [f32; 3]) -> f32 {
    0.2126 * c[0] + 0.7152 * c[1] + 0.0722 * c[2]
}

pub(super) fn surface_from_rgba(fmt: PixelFormat, rect: Rect, rgba: &[[f32; 4]]) -> Surface {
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

pub(super) fn sample_bilinear_rgba(src: &[[f32; 4]], w: usize, h: usize, fx: f32, fy: f32) -> [f32; 4] {
    if w == 0 || h == 0 || !fx.is_finite() || !fy.is_finite() {
        return [0.0; 4];
    }
    if fx < -0.5 || fy < -0.5 || fx > (w as f32) - 0.5 || fy > (h as f32) - 0.5 {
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

pub(super) fn box_blur_rgba(src: &[[f32; 4]], w: usize, h: usize, radius: usize) -> Vec<[f32; 4]> {
    if radius == 0 || w == 0 || h == 0 {
        return src.to_vec();
    }
    let r = radius.min(48);
    let mut tmp = vec![[0.0f32; 4]; w * h];
    let mut dst = vec![[0.0f32; 4]; w * h];
    let win = (2 * r + 1) as f32;
    for y in 0..h {
        let row = y * w;
        let mut sum = [0.0f32; 4];
        for k in -(r as isize)..=(r as isize) {
            let sx = k.clamp(0, (w - 1) as isize) as usize;
            let p = src[row + sx];
            for (s, &v) in sum.iter_mut().zip(p.iter()) {
                *s += v;
            }
        }
        for x in 0..w {
            tmp[row + x] = [sum[0] / win, sum[1] / win, sum[2] / win, sum[3] / win];
            let rem = (x as isize - r as isize).clamp(0, (w - 1) as isize) as usize;
            let add = (x as isize + r as isize + 1).clamp(0, (w - 1) as isize) as usize;
            for ((s, &pa), &pr) in sum.iter_mut().zip(src[row + add].iter()).zip(src[row + rem].iter()) {
                *s += pa - pr;
            }
        }
    }
    for x in 0..w {
        let mut sum = [0.0f32; 4];
        for k in -(r as isize)..=(r as isize) {
            let sy = k.clamp(0, (h - 1) as isize) as usize;
            let p = tmp[sy * w + x];
            for (s, &v) in sum.iter_mut().zip(p.iter()) {
                *s += v;
            }
        }
        for y in 0..h {
            dst[y * w + x] = [sum[0] / win, sum[1] / win, sum[2] / win, sum[3] / win];
            let rem = (y as isize - r as isize).clamp(0, (h - 1) as isize) as usize;
            let add = (y as isize + r as isize + 1).clamp(0, (h - 1) as isize) as usize;
            for ((s, &pa), &pr) in sum.iter_mut().zip(tmp[add * w + x].iter()).zip(tmp[rem * w + x].iter()) {
                *s += pa - pr;
            }
        }
    }
    dst
}

/// Alpha-over composite `fg` onto `dst`.
pub(super) fn blend_over(dst: &mut [f32; 4], fg: [f32; 4]) {
    let a = fg[3].clamp(0.0, 1.0);
    if a <= 1e-5 {
        return;
    }
    let prev_a = dst[3].clamp(0.0, 1.0);
    let out_a = a + prev_a * (1.0 - a);
    if out_a > 1e-5 {
        for c in 0..3 {
            dst[c] = ((fg[c] * a + dst[c] * prev_a * (1.0 - a)) / out_a).clamp(0.0, 1.0);
        }
        dst[3] = out_a.clamp(0.0, 1.0);
    }
}

/// Read the active raster layer's canvas-sized RGBA buffer (unlocking Background if needed).
pub(super) fn read_active_canvas_rgba(doc: &mut Document, id: photocraft_doc::LayerId) -> Result<(Rect, PixelFormat, Vec<[f32; 4]>)> {
    unlock_if_background(doc, id);
    let canvas = doc.bounds();
    let n_px = u64::from(canvas.width()) * u64::from(canvas.height());
    if n_px == 0 || n_px > MAX_PIXELS {
        return Err(EngineError::Other("canvas exceeds safety limit".into()));
    }
    let locks = doc.effective_locks(id);
    let l = doc.layer(id).ok_or(EngineError::NoLayer(id))?;
    if locks.all || locks.pixels {
        return Err(EngineError::Other(format!("layer \"{}\" is locked", l.name)));
    }
    let LayerContent::Raster(surf) = &l.content else {
        return Err(EngineError::Other("requires a pixel layer".into()));
    };
    let fmt = surf.format();
    let mut rgba = vec![[0.0f32; 4]; n_px as usize];
    surf.read_rgba_into(canvas, &mut rgba);
    Ok((canvas, fmt, rgba))
}

pub(super) fn write_layer_rgba(doc: &mut Document, id: photocraft_doc::LayerId, rect: Rect, fmt: PixelFormat, rgba: &[[f32; 4]]) -> Result<()> {
    let l = doc.layer_mut(id).ok_or(EngineError::NoLayer(id))?;
    let LayerContent::Raster(surf) = &mut l.content else {
        return Err(EngineError::Other("requires a pixel layer".into()));
    };
    *surf = surface_from_rgba(fmt, rect, rgba);
    Ok(())
}

pub(super) fn push_overlay_layer(doc: &mut Document, active: &mut Option<photocraft_doc::LayerId>, name: impl Into<String>, rgba: &[[f32; 4]]) -> u64 {
    let surf = surface_from_rgba(doc.pixel_format(), doc.bounds(), rgba);
    let layer = Layer::new(name.into(), LayerContent::Raster(surf));
    let id = layer.id;
    doc.layers.push(layer);
    *active = Some(id);
    id.0
}

pub fn specs() -> Vec<CommandSpec> {
    let mut v = Vec::with_capacity(30);
    v.extend(transform_ops::specs());
    v.extend(lighting_ops::specs());
    v.extend(callout_ops::specs());
    v.extend(framing_ops::specs());
    v.extend(retouch_ops::specs());
    v.extend(studio_ops::specs());
    v
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn test_session() -> Session {
        let mut s = Session::new();
        s.execute("file.new", json!({"width": 64, "height": 48, "background": "white"})).unwrap();
        s.edit("seed scene", |doc, active| {
            let id = active.unwrap();
            unlock_if_background(doc, id);
            let bounds = doc.bounds();
            let fmt = doc.pixel_format();
            let mut rgba = vec![[0.85f32, 0.88, 0.92, 1.0]; 64 * 48];
            for y in 12..36 {
                for x in 16..48 {
                    rgba[y * 64 + x] = [0.85, 0.25, 0.22, 1.0];
                }
            }
            write_layer_rgba(doc, id, bounds, fmt, &rgba)?;
            Ok(())
        })
        .unwrap();
        s
    }

    #[test]
    fn all_30_photokitty_gizmo_commands_execute_and_validate_params() {
        assert_eq!(specs().len(), 30);

        let valid_calls: &[(&str, Value)] = &[
            (ROTATE_RING, json!({"cx": 32.0, "cy": 24.0, "angle": 15.0})),
            (SKEW_SHEAR, json!({"x0": 8, "y0": 8, "x1": 56, "y1": 40, "shearX": 12.0, "shearY": 0.0})),
            (CORNER_PIN, json!({"tl": [10.0, 8.0], "tr": [54.0, 10.0], "br": [58.0, 40.0], "bl": [8.0, 38.0]})),
            (MIRROR_AXIS, json!({"x0": 32.0, "y0": 0.0, "x1": 32.0, "y1": 48.0, "mode": "symmetry"})),
            (STEP_REPEAT, json!({"dx": 8, "dy": 4, "count": 3, "fadeOpacity": true})),
            (SPOTLIGHT_CONE, json!({"sx": 8.0, "sy": 8.0, "tx": 40.0, "ty": 30.0, "spread": 32.0, "intensity": 65.0})),
            (SUNBURST_GLOW, json!({"cx": 20.0, "cy": 14.0, "radius": 28.0, "intensity": 60.0})),
            (TILT_SHIFT_BAND, json!({"x0": 0.0, "y0": 24.0, "x1": 64.0, "y1": 24.0, "bandWidth": 12.0, "blur": 6})),
            (RADIAL_BOKEH, json!({"x0": 14, "y0": 10, "x1": 50, "y1": 38, "blur": 6, "feather": 35.0})),
            (SKY_GRAD_FILTER, json!({"x0": 0.0, "y0": 20.0, "x1": 64.0, "y1": 20.0, "span": 14.0, "exposure": -45.0})),
            (PIXELATE_BOX, json!({"x0": 16, "y0": 12, "x1": 48, "y1": 36, "cellSize": 6})),
            (BLUR_REDACT_BOX, json!({"x0": 16, "y0": 12, "x1": 48, "y1": 36, "blur": 8, "cornerRadius": 6.0})),
            (MAGNIFIER_CALLOUT, json!({"sx": 24.0, "sy": 20.0, "lx": 44.0, "ly": 28.0, "radius": 12.0, "zoom": 2.5})),
            (CALLOUT_ARROW, json!({"x0": 10.0, "y0": 38.0, "x1": 36.0, "y1": 18.0, "bend": 6.0, "thickness": 3.0})),
            (STEP_BADGE, json!({"cx": 24.0, "cy": 20.0, "radius": 10.0, "number": 1})),
            (CORNER_ROUNDER, json!({"x0": 4, "y0": 4, "x1": 60, "y1": 44, "radius": 12.0, "shape": "rounded"})),
            (DROP_SHADOW_PIN, json!({"dx": 5, "dy": 6, "blur": 5, "opacity": 55.0})),
            (POLAROID_MARGIN, json!({"x0": 6, "y0": 5, "x1": 58, "y1": 36, "color": "#F6F5F0"})),
            (SPLIT_COMPARE_STAMP, json!({"x0": 32.0, "y0": 0.0, "x1": 32.0, "y1": 48.0, "lineWidth": 2.0})),
            (SOCIAL_ASPECT_FRAME, json!({"x0": 8, "y0": 0, "x1": 56, "y1": 48, "mode": "blurPad"})),
            (GREY_CARD_BALANCE, json!({"cx": 8.0, "cy": 8.0, "radius": 6.0, "strength": 80.0})),
            (COLOR_SPLASH_PIN, json!({"cx": 32.0, "cy": 24.0, "radius": 16.0, "tolerance": 35.0})),
            (EXPOSURE_ZONE, json!({"x0": 12, "y0": 10, "x1": 52, "y1": 38, "exposure": 35.0, "invert": false})),
            (SPOT_ZAPPER, json!({"tx": 24.0, "ty": 20.0, "sx": 8.0, "sy": 8.0, "radius": 6.0})),
            (HORIZON_LEVELER, json!({"x0": 4.0, "y0": 26.0, "x1": 60.0, "y1": 22.0, "autoCrop": true})),
            (HALFTONE_BOX, json!({"x0": 12, "y0": 8, "x1": 52, "y1": 40, "pitch": 5.0, "style": "dots"})),
            (NEON_TUBE_FRAME, json!({"x0": 10, "y0": 8, "x1": 54, "y1": 40, "thickness": 2.5, "glow": 8})),
            (FLOOR_REFLECTION, json!({"yFloor": 34.0, "depth": 12.0, "opacity": 55.0})),
            (CAPTION_BANNER, json!({"x0": 6, "y0": 32, "x1": 58, "y1": 44, "text": "PhotoKitty Studio"})),
            (SEAMLESS_OFFSET, json!({"dx": 16, "dy": 12, "blendWidth": 6})),
        ];

        assert_eq!(valid_calls.len(), 30);
        for &(cmd, ref params) in valid_calls {
            let mut s = test_session();
            if cmd == SPLIT_COMPARE_STAMP {
                s.execute("layer.new.layer", json!({"name": "Top"})).unwrap();
            }
            s.execute(cmd, params.clone()).unwrap_or_else(|e| panic!("{cmd} failed on valid params: {e}"));
            // Non-object params must fail gracefully without panicking
            assert!(s.execute(cmd, json!("bad")).is_err(), "{cmd} accepted string params");
        }
    }
}
