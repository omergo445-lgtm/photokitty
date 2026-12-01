//! PhotoKitty Photography & Retouching Suite (15 engine-backed photography features):
//!
//! 11 live-preview filters under `Filter › PhotoKitty Photo`:
//! 1. `filter.photokitty.vignette` — Vignette & Lens Falloff…
//! 2. `filter.photokitty.splitToning` — Split Toning & Color Grade…
//! 3. `filter.photokitty.filmGrain` — Analog Film Grain…
//! 4. `filter.photokitty.bloom` — Halation & Highlight Bloom…
//! 5. `filter.photokitty.orton` — Orton Dreamy Glow…
//! 6. `filter.photokitty.chromaticAberration` — Chromatic Aberration & Defringe…
//! 7. `filter.photokitty.clarity` — Clarity & Micro-Contrast…
//! 8. `filter.photokitty.dehaze` — Dehaze & Atmospheric Depth…
//! 9. `filter.photokitty.skinSmooth` — Skin Smoothing & Portrait Polish…
//! 10. `filter.photokitty.dodgeBurnBalance` — Dodge & Burn Tone Rescue…
//! 11. `filter.photokitty.filmEmulation` — Film Stock Emulation…
//!
//! 4 retouching & workflow tools in `Layer`, `Select`, and `Image`:
//! 12. `layer.photokitty.frequencySeparation` — Layer › Frequency Separation…
//! 13. `select.photokitty.luminosityMask` — Select › Luminosity Mask…
//! 14. `image.photokitty.autoWhiteBalance` — Image › Auto White Balance & Tint…
//! 15. `image.photokitty.extractPaletteCard` — Image › Extract Photo Palette Swatch Card…

use photocraft_color::{BlendMode, ColorMode, PixelFormat, SampleType};
use photocraft_doc::{Document, Layer, LayerContent, SmartFilter};
use photocraft_geom::Rect;
use photocraft_raster::{Surface, from_rgba_into};
use serde_json::{Value, json};

use crate::commands::CommandSpec;
use crate::presets::Group;
use crate::presets::swatches::{Swatch, SwatchColor, SwatchKind};
use crate::{EngineError, Result, Session};

pub const VIGNETTE: &str = "filter.photokitty.vignette";
pub const SPLIT_TONING: &str = "filter.photokitty.splitToning";
pub const FILM_GRAIN: &str = "filter.photokitty.filmGrain";
pub const BLOOM: &str = "filter.photokitty.bloom";
pub const ORTON: &str = "filter.photokitty.orton";
pub const CHROMATIC_ABERRATION: &str = "filter.photokitty.chromaticAberration";
pub const CLARITY: &str = "filter.photokitty.clarity";
pub const DEHAZE: &str = "filter.photokitty.dehaze";
pub const SKIN_SMOOTH: &str = "filter.photokitty.skinSmooth";
pub const DODGE_BURN: &str = "filter.photokitty.dodgeBurnBalance";
pub const FILM_EMULATION: &str = "filter.photokitty.filmEmulation";

pub const FREQ_SEP: &str = "layer.photokitty.frequencySeparation";
pub const LUM_MASK: &str = "select.photokitty.luminosityMask";
pub const AUTO_WB: &str = "image.photokitty.autoWhiteBalance";
pub const PALETTE_CARD: &str = "image.photokitty.extractPaletteCard";

const MAX_PIXELS: u64 = 100_000_000;

fn bad(cmd: &str, msg: impl Into<String>) -> EngineError {
    EngineError::BadParams { cmd: cmd.into(), msg: msg.into() }
}

fn ensure_object(cmd: &str, p: &Value) -> Result<()> {
    if p.is_null() || p.is_object() {
        Ok(())
    } else {
        Err(bad(cmd, "parameters must be a JSON object"))
    }
}

fn f_range(cmd: &str, p: &Value, key: &str, min: f32, max: f32, default: f32) -> Result<f32> {
    match p.get(key) {
        None | Some(Value::Null) => Ok(default),
        Some(v) => match v.as_f64() {
            Some(n) if n.is_finite() && (n as f32) >= min && (n as f32) <= max => Ok(n as f32),
            Some(_) => Err(bad(cmd, format!("`{key}` must be in {min}..={max}"))),
            None => Err(bad(cmd, format!("`{key}` must be a number in {min}..={max}"))),
        },
    }
}

fn i_range(cmd: &str, p: &Value, key: &str, min: i64, max: i64, default: i64) -> Result<i64> {
    match p.get(key) {
        None | Some(Value::Null) => Ok(default),
        Some(v) => match v.as_i64().or_else(|| v.as_f64().filter(|f| f.is_finite() && f.fract() == 0.0).map(|f| f as i64)) {
            Some(n) if n >= min && n <= max => Ok(n),
            Some(_) => Err(bad(cmd, format!("`{key}` must be an integer in {min}..={max}"))),
            None => Err(bad(cmd, format!("`{key}` must be an integer in {min}..={max}"))),
        },
    }
}

fn bool_param(cmd: &str, p: &Value, key: &str, default: bool) -> Result<bool> {
    match p.get(key) {
        None | Some(Value::Null) => Ok(default),
        Some(Value::Bool(b)) => Ok(*b),
        Some(_) => Err(bad(cmd, format!("`{key}` must be a boolean"))),
    }
}

fn choice_param(cmd: &str, p: &Value, key: &str, allowed: &[&'static str], default: &'static str) -> Result<&'static str> {
    match p.get(key) {
        None | Some(Value::Null) => Ok(default),
        Some(Value::String(s)) => allowed
            .iter()
            .copied()
            .find(|c| c.eq_ignore_ascii_case(s))
            .ok_or_else(|| bad(cmd, format!("`{key}` must be one of {}", allowed.join("|")))),
        Some(_) => Err(bad(cmd, format!("`{key}` must be a string ({})", allowed.join("|")))),
    }
}

fn filterable_rgb_or_gray(s: &Session) -> std::result::Result<(), String> {
    crate::filters::has_filterable_layer(s)?;
    let d = s.active().ok_or("no document open")?;
    match d.doc.mode {
        ColorMode::Rgb | ColorMode::Grayscale => Ok(()),
        m => Err(format!("PhotoKitty photography filters require an RGB or Grayscale document (current mode: {m:?})")),
    }
}

fn has_raster_layer_rgb(s: &Session) -> std::result::Result<(), String> {
    let d = s.active().ok_or("no document open")?;
    match d.doc.mode {
        ColorMode::Rgb | ColorMode::Grayscale => {}
        m => return Err(format!("requires an RGB or Grayscale document (current mode: {m:?})")),
    }
    let id = d.active_layer.ok_or("no active layer")?;
    let l = d.doc.layer(id).ok_or("no active layer")?;
    let locks = d.doc.effective_locks(id);
    if locks.all || locks.pixels {
        return Err(format!("layer \"{}\" is locked", l.name));
    }
    match &l.content {
        LayerContent::Raster(_) => Ok(()),
        other => Err(format!("needs a pixel layer (active layer is {} {} layer)", other.article(), other.kind_name())),
    }
}

fn has_doc_rgb_or_gray(s: &Session) -> std::result::Result<(), String> {
    let d = s.active().ok_or("no document open")?;
    match d.doc.mode {
        ColorMode::Rgb | ColorMode::Grayscale => Ok(()),
        m => Err(format!("requires an RGB or Grayscale document (current mode: {m:?})")),
    }
}

#[inline]
fn luma(rgb: [f32; 3]) -> f32 {
    0.2126 * rgb[0] + 0.7152 * rgb[1] + 0.0722 * rgb[2]
}

#[inline]
fn clamp_rgb(rgb: [f32; 3], is_f32: bool) -> [f32; 3] {
    if is_f32 {
        [rgb[0].max(0.0), rgb[1].max(0.0), rgb[2].max(0.0)]
    } else {
        [rgb[0].clamp(0.0, 1.0), rgb[1].clamp(0.0, 1.0), rgb[2].clamp(0.0, 1.0)]
    }
}

/// Convert Hue (0..360), Saturation (0..1), Value (0..1) to RGB (0..1).
fn hsv_to_rgb(h: f32, s: f32, v: f32) -> [f32; 3] {
    let s = s.clamp(0.0, 1.0);
    let v = v.clamp(0.0, 1.0);
    if s <= 1e-5 {
        return [v, v, v];
    }
    let h = h.rem_euclid(360.0) / 60.0;
    let i = h.floor() as i32;
    let f = h - h.floor();
    let p = v * (1.0 - s);
    let q = v * (1.0 - s * f);
    let t = v * (1.0 - s * (1.0 - f));
    match i {
        0 => [v, t, p],
        1 => [q, v, p],
        2 => [p, v, t],
        3 => [p, q, v],
        4 => [t, p, v],
        _ => [v, p, q],
    }
}

/// Fast separable box blur (2 passes = tent/Gaussian approximation) on an RGBA buffer (`w × h`).
fn box_blur_rgba(src: &[[f32; 4]], w: usize, h: usize, radius: usize) -> Vec<[f32; 4]> {
    let r = radius.clamp(1, 128);
    if w == 0 || h == 0 {
        return Vec::new();
    }
    let mut tmp = vec![[0.0f32; 4]; w * h];
    let mut out = src.to_vec();
    let inv = 1.0 / (2 * r + 1) as f32;
    for _ in 0..2 {
        // Horizontal pass: out -> tmp
        for y in 0..h {
            let row = y * w;
            for x in 0..w {
                let mut acc = [0.0f32; 3];
                for dx in -(r as isize)..=(r as isize) {
                    let sx = (x as isize + dx).clamp(0, (w as isize) - 1) as usize;
                    if let Some(px) = out.get(row + sx) {
                        acc[0] += px[0];
                        acc[1] += px[1];
                        acc[2] += px[2];
                    }
                }
                let a = out.get(row + x).map_or(1.0, |p| p[3]);
                if let Some(dst) = tmp.get_mut(row + x) {
                    *dst = [acc[0] * inv, acc[1] * inv, acc[2] * inv, a];
                }
            }
        }
        // Vertical pass: tmp -> out
        for y in 0..h {
            for x in 0..w {
                let mut acc = [0.0f32; 3];
                for dy in -(r as isize)..=(r as isize) {
                    let sy = (y as isize + dy).clamp(0, (h as isize) - 1) as usize;
                    if let Some(px) = tmp.get(sy * w + x) {
                        acc[0] += px[0];
                        acc[1] += px[1];
                        acc[2] += px[2];
                    }
                }
                let a = tmp.get(y * w + x).map_or(1.0, |p| p[3]);
                if let Some(dst) = out.get_mut(y * w + x) {
                    *dst = [acc[0] * inv, acc[1] * inv, acc[2] * inv, a];
                }
            }
        }
    }
    out
}

/// Apply an in-place RGBA transformation over `area` of `surf`, preserving native format and alpha.
fn transform_surface_rgba(surf: &Surface, canvas: Rect, transform: impl FnOnce(&mut [[f32; 4]], usize, usize, bool)) -> Surface {
    let area = canvas.intersect(&surf.content_bounds().union(&canvas));
    if area.is_empty() {
        return surf.clone();
    }
    let n_px = u64::from(area.width()) * u64::from(area.height());
    if n_px == 0 || n_px > MAX_PIXELS {
        return surf.clone();
    }
    let Some(len) = usize::try_from(n_px).ok() else {
        return surf.clone();
    };
    let (w, h) = (area.width() as usize, area.height() as usize);
    let fmt = surf.format();
    let mut px = vec![[0.0f32; 4]; len];
    surf.read_rgba_into(area, &mut px);
    transform(&mut px, w, h, fmt.sample == SampleType::F32);
    let n = fmt.channels();
    let orig = surf.read_region(area);
    let mut data = vec![0.0f32; w * h * n];
    for ((q, o), orig_px) in px.iter().zip(data.chunks_exact_mut(n)).zip(orig.chunks_exact(n)) {
        from_rgba_into(&fmt, *q, o);
        if fmt.alpha
            && let (Some(dst_a), Some(src_a)) = (o.last_mut(), orig_px.last())
        {
            *dst_a = *src_a;
        }
    }
    let mut out = surf.clone();
    out.write_region(area, &data);
    out.prune();
    out
}

/// Mixes `new` over `old` by the selection's coverage.
fn mix_by_selection(old: &Surface, new: &Surface, sel: &Surface) -> Surface {
    let area = old.content_bounds().union(&new.content_bounds());
    let fmt = new.format();
    let old = if old.format() == fmt { old.clone() } else { old.convert(fmt) };
    let mut out = new.clone();
    if area.is_empty() {
        return out;
    }
    let n = fmt.channels();
    let (o, w) = (old.read_region(area), new.read_region(area));
    let aw = area.width() as usize;
    if aw == 0 {
        return out;
    }
    let mut r = vec![0.0f32; o.len()];
    for (i, ((op, np), rp)) in o.chunks_exact(n).zip(w.chunks_exact(n)).zip(r.chunks_exact_mut(n)).enumerate() {
        let k = sel.sample_channel(area.x0 + (i % aw) as i32, area.y0 + (i / aw) as i32, 0).clamp(0.0, 1.0);
        for ((dst, &ov), &nv) in rp.iter_mut().zip(op.iter()).zip(np.iter()) {
            *dst = ov + (nv - ov) * k;
        }
    }
    out.write_region(area, &r);
    out.prune();
    out
}

/// Runs a PhotoKitty photography filter on the active layer (or records a Smart Filter on a Smart Object).
fn run_photo_filter(s: &mut Session, cmd: &str, label: &str, p: &Value) -> Result<Value> {
    let state = s.active().ok_or(EngineError::NoDocument)?;
    let _working = photocraft_raster::memory::try_reserve_operation(state.doc.size.area().saturating_mul(32)).map_err(EngineError::Other)?;
    let id = crate::commands::layer_param(s, p)?;
    let mut stored = p.clone();
    if let Value::Object(m) = &mut stored {
        m.remove("layer");
    }
    let cmd_owned = cmd.to_string();
    let label_owned = label.to_string();
    s.edit(label, |doc: &mut Document, _| {
        let canvas = doc.bounds();
        let selection = doc.selection.clone();
        let locks = doc.effective_locks(id);
        let l = doc.layer_mut(id).ok_or(EngineError::NoLayer(id))?;
        if locks.all || locks.pixels {
            return Err(EngineError::Other(format!("layer \"{}\" is locked", l.name)));
        }
        if let LayerContent::Smart(_) = l.content {
            let sf = SmartFilter { command: cmd_owned.clone(), params: stored.clone(), blend: BlendMode::Normal, opacity: 1.0, visible: true };
            return crate::smart_cmds::add_smart_filter(doc, id, sf, selection.as_ref());
        }
        let LayerContent::Raster(surf) = &mut l.content else {
            return Err(EngineError::Other(format!("{label_owned} needs a pixel layer")));
        };
        let Some(out) = apply_to_surface(&cmd_owned, &stored, surf, canvas) else {
            return Err(EngineError::Other(format!("could not apply {label_owned}")));
        };
        *surf = match &selection {
            Some(sel) => mix_by_selection(surf, &out, sel),
            None => out,
        };
        Ok(())
    })?;
    Ok(json!({"layer": id.0, "filter": cmd, "params": stored}))
}

// ---------- 11 Filter Algorithms ----------

fn apply_vignette(surf: &Surface, canvas: Rect, amount: f32, midpoint: f32, roundness: f32, feather: f32, highlight_recovery: f32) -> Surface {
    let amt = (amount / 100.0).clamp(-1.0, 1.0);
    if amt.abs() < 1e-4 {
        return surf.clone();
    }
    let mid = (midpoint / 100.0).clamp(0.05, 0.95);
    let fth = (feather / 100.0).clamp(0.02, 1.0);
    let hl_rec = (highlight_recovery / 100.0).clamp(0.0, 1.0);
    let exp = 2.0f32.powf((roundness / 100.0).clamp(-1.0, 1.0) * 1.25).clamp(0.6, 4.0);
    transform_surface_rgba(surf, canvas, |px, w, h, is_f32| {
        let wf = (w.max(1)) as f32;
        let hf = (h.max(1)) as f32;
        let aspect = (wf / hf).clamp(0.25, 4.0);
        for (i, p) in px.iter_mut().enumerate() {
            let x = ((i % w) as f32 + 0.5) / wf * 2.0 - 1.0;
            let y = ((i / w) as f32 + 0.5) / hf * 2.0 - 1.0;
            let ax = if roundness > 0.0 { x * aspect.powf(roundness / 100.0) } else { x };
            let dist = ((ax.abs().powf(exp) + y.abs().powf(exp)).powf(1.0 / exp)) / std::f32::consts::SQRT_2;
            let t = ((dist - mid * 0.85) / fth).clamp(0.0, 1.0);
            let smooth = t * t * (3.0 - 2.0 * t);
            let lum = luma([p[0], p[1], p[2]]).clamp(0.0, 1.0);
            let protect = if amt < 0.0 { 1.0 - hl_rec * lum * lum } else { 1.0 };
            let delta = amt * smooth * protect;
            let rgb = if delta < 0.0 {
                let factor = (1.0 + delta).max(0.0);
                [p[0] * factor, p[1] * factor, p[2] * factor]
            } else {
                [p[0] + (1.0 - p[0]) * delta, p[1] + (1.0 - p[1]) * delta, p[2] + (1.0 - p[2]) * delta]
            };
            let c = clamp_rgb(rgb, is_f32);
            p[0] = c[0];
            p[1] = c[1];
            p[2] = c[2];
        }
    })
}

fn apply_split_toning(surf: &Surface, canvas: Rect, sh_hue: f32, sh_sat: f32, hi_hue: f32, hi_sat: f32, balance: f32) -> Surface {
    let ss = (sh_sat / 100.0).clamp(0.0, 1.0);
    let hs = (hi_sat / 100.0).clamp(0.0, 1.0);
    if ss < 1e-4 && hs < 1e-4 {
        return surf.clone();
    }
    let sh_rgb = hsv_to_rgb(sh_hue, 1.0, 1.0);
    let hi_rgb = hsv_to_rgb(hi_hue, 1.0, 1.0);
    let pivot = (0.5 - (balance / 100.0) * 0.35).clamp(0.1, 0.9);
    transform_surface_rgba(surf, canvas, |px, _w, _h, is_f32| {
        for p in px.iter_mut() {
            let orig_l = luma([p[0], p[1], p[2]]);
            let t = ((orig_l - pivot) / 0.5 + 0.5).clamp(0.0, 1.0);
            let hi_w = t * t * (3.0 - 2.0 * t);
            let sh_w = 1.0 - hi_w;
            let mut r = p[0] + (sh_rgb[0] - 0.5) * ss * sh_w * 0.55 + (hi_rgb[0] - 0.5) * hs * hi_w * 0.55;
            let mut g = p[1] + (sh_rgb[1] - 0.5) * ss * sh_w * 0.55 + (hi_rgb[1] - 0.5) * hs * hi_w * 0.55;
            let mut b = p[2] + (sh_rgb[2] - 0.5) * ss * sh_w * 0.55 + (hi_rgb[2] - 0.5) * hs * hi_w * 0.55;
            let new_l = luma([r, g, b]);
            let diff = orig_l - new_l;
            r += diff;
            g += diff;
            b += diff;
            let c = clamp_rgb([r, g, b], is_f32);
            p[0] = c[0];
            p[1] = c[1];
            p[2] = c[2];
        }
    })
}

fn hash_u32(mut x: u32) -> f32 {
    x ^= x >> 16;
    x = x.wrapping_mul(0x7feb_352d);
    x ^= x >> 15;
    x = x.wrapping_mul(0x846c_a68b);
    x ^= x >> 16;
    (x as f32) / (u32::MAX as f32) * 2.0 - 1.0
}

#[allow(clippy::too_many_arguments)]
fn apply_film_grain(surf: &Surface, canvas: Rect, amount: f32, size: f32, roughness: f32, shadow_resp: f32, mono: bool, seed: u32) -> Surface {
    let amt = (amount / 100.0).clamp(0.0, 1.0) * 0.28;
    if amt < 1e-4 {
        return surf.clone();
    }
    let scale = size.clamp(1.0, 10.0);
    let rough = (roughness / 100.0).clamp(0.0, 1.0);
    let sh_w = (shadow_resp / 100.0).clamp(0.0, 1.0);
    transform_surface_rgba(surf, canvas, |px, w, _h, is_f32| {
        for (i, p) in px.iter_mut().enumerate() {
            let x = (i % w) as f32;
            let y = (i / w) as f32;
            let gx = (x / scale) as u32;
            let gy = (y / scale) as u32;
            let base_id = gx.wrapping_mul(73856093) ^ gy.wrapping_mul(19349663) ^ seed.wrapping_mul(83492791);
            let fine_id = (x as u32).wrapping_mul(374761393) ^ (y as u32).wrapping_mul(668265263) ^ seed;
            let lum = luma([p[0], p[1], p[2]]).clamp(0.0, 1.0);
            // Organic film grain peaks in midtones/shadows and tapers in pure highlights
            let emulsion = ((1.0 - lum) * sh_w + 4.0 * lum * (1.0 - lum) * (1.0 - sh_w * 0.5)).clamp(0.05, 1.0);
            let g_strength = amt * emulsion;
            let rgb = if mono {
                let n = hash_u32(base_id) * (1.0 - rough * 0.45) + hash_u32(fine_id) * (rough * 0.45);
                [p[0] + n * g_strength, p[1] + n * g_strength, p[2] + n * g_strength]
            } else {
                let nr = hash_u32(base_id) * (1.0 - rough * 0.4) + hash_u32(fine_id) * (rough * 0.4);
                let ng = hash_u32(base_id ^ 0x1357_9bdf) * (1.0 - rough * 0.4) + hash_u32(fine_id ^ 0x1357_9bdf) * (rough * 0.4);
                let nb = hash_u32(base_id ^ 0x2468_ace0) * (1.0 - rough * 0.4) + hash_u32(fine_id ^ 0x2468_ace0) * (rough * 0.4);
                [p[0] + nr * g_strength, p[1] + ng * g_strength, p[2] + nb * g_strength]
            };
            let c = clamp_rgb(rgb, is_f32);
            p[0] = c[0];
            p[1] = c[1];
            p[2] = c[2];
        }
    })
}

fn apply_bloom(surf: &Surface, canvas: Rect, threshold: f32, radius: f32, intensity: f32, warmth: f32) -> Surface {
    let inten = (intensity / 100.0).clamp(0.0, 1.0);
    if inten < 1e-4 {
        return surf.clone();
    }
    let thresh = (threshold / 100.0).clamp(0.0, 0.98);
    let rad = (radius.round() as usize).clamp(1, 64);
    let halation = (warmth / 100.0).clamp(0.0, 1.0);
    transform_surface_rgba(surf, canvas, |px, w, h, is_f32| {
        let mut hi = vec![[0.0f32; 4]; px.len()];
        let span = (1.0 - thresh).max(0.02);
        for (src, dst) in px.iter().zip(hi.iter_mut()) {
            let l = luma([src[0], src[1], src[2]]);
            if l > thresh {
                let k = ((l - thresh) / span).clamp(0.0, 1.0);
                // Halation shifts bright energy toward warm red-orange film scatter
                let r = src[0] * (1.0 + halation * 0.45);
                let g = src[1] * (1.0 - halation * 0.10);
                let b = src[2] * (1.0 - halation * 0.35);
                *dst = [r * k, g * k, b * k, 1.0];
            }
        }
        let blurred = box_blur_rgba(&hi, w, h, rad);
        for (p, b) in px.iter_mut().zip(blurred.iter()) {
            // Soft screen blend
            let br = (b[0] * inten).clamp(0.0, 1.0);
            let bg = (b[1] * inten).clamp(0.0, 1.0);
            let bb = (b[2] * inten).clamp(0.0, 1.0);
            let r = 1.0 - (1.0 - p[0].clamp(0.0, 1.0)) * (1.0 - br);
            let g = 1.0 - (1.0 - p[1].clamp(0.0, 1.0)) * (1.0 - bg);
            let bl = 1.0 - (1.0 - p[2].clamp(0.0, 1.0)) * (1.0 - bb);
            let c = clamp_rgb([r, g, bl], is_f32);
            p[0] = c[0];
            p[1] = c[1];
            p[2] = c[2];
        }
    })
}

fn apply_orton(surf: &Surface, canvas: Rect, radius: f32, glow: f32, contrast: f32, warmth: f32) -> Surface {
    let g_amt = (glow / 100.0).clamp(0.0, 1.0);
    if g_amt < 1e-4 {
        return surf.clone();
    }
    let rad = (radius.round() as usize).clamp(1, 64);
    let c_amt = (contrast / 100.0).clamp(0.0, 1.0);
    let w_amt = (warmth / 100.0).clamp(-0.5, 0.5) * 0.25;
    transform_surface_rgba(surf, canvas, |px, w, h, is_f32| {
        let blurred = box_blur_rgba(px, w, h, rad);
        for (p, b) in px.iter_mut().zip(blurred.iter()) {
            // Orton pass: screen the blurred image with itself, then apply S-curve contrast and multiply-blend
            let mut or_rgb = [0.0f32; 3];
            for ch in 0..3 {
                let bc = b[ch].clamp(0.0, 1.0);
                let screened = 1.0 - (1.0 - bc) * (1.0 - bc);
                let mult = screened * bc;
                let mixed = bc + (mult - bc) * 0.5;
                let s_curve = mixed + c_amt * (mixed * mixed * (3.0 - 2.0 * mixed) - mixed);
                or_rgb[ch] = s_curve;
            }
            or_rgb[0] += w_amt;
            or_rgb[2] -= w_amt;
            let r = p[0] * (1.0 - g_amt) + or_rgb[0] * g_amt;
            let g = p[1] * (1.0 - g_amt) + or_rgb[1] * g_amt;
            let bl = p[2] * (1.0 - g_amt) + or_rgb[2] * g_amt;
            let c = clamp_rgb([r, g, bl], is_f32);
            p[0] = c[0];
            p[1] = c[1];
            p[2] = c[2];
        }
    })
}

fn sample_channel_clamped(src: &[[f32; 4]], w: usize, h: usize, fx: f32, fy: f32, ch: usize) -> f32 {
    let x = fx.clamp(0.0, (w.saturating_sub(1)) as f32);
    let y = fy.clamp(0.0, (h.saturating_sub(1)) as f32);
    let x0 = x.floor() as usize;
    let y0 = y.floor() as usize;
    let x1 = (x0 + 1).min(w.saturating_sub(1));
    let y1 = (y0 + 1).min(h.saturating_sub(1));
    let tx = x - x0 as f32;
    let ty = y - y0 as f32;
    let c00 = src.get(y0 * w + x0).and_then(|p| p.get(ch)).copied().unwrap_or(0.0);
    let c10 = src.get(y0 * w + x1).and_then(|p| p.get(ch)).copied().unwrap_or(0.0);
    let c01 = src.get(y1 * w + x0).and_then(|p| p.get(ch)).copied().unwrap_or(0.0);
    let c11 = src.get(y1 * w + x1).and_then(|p| p.get(ch)).copied().unwrap_or(0.0);
    let top = c00 + (c10 - c00) * tx;
    let bot = c01 + (c11 - c01) * tx;
    top + (bot - top) * ty
}

fn apply_chromatic_aberration(surf: &Surface, canvas: Rect, red_cyan: f32, blue_yellow: f32, defringe: f32) -> Surface {
    let rc = (red_cyan / 100.0).clamp(-1.0, 1.0) * 0.035;
    let by = (blue_yellow / 100.0).clamp(-1.0, 1.0) * 0.035;
    let def = (defringe / 100.0).clamp(0.0, 1.0);
    if rc.abs() < 1e-5 && by.abs() < 1e-5 && def < 1e-4 {
        return surf.clone();
    }
    transform_surface_rgba(surf, canvas, |px, w, h, is_f32| {
        let src = px.to_vec();
        let cx = (w as f32) * 0.5;
        let cy = (h as f32) * 0.5;
        for (i, p) in px.iter_mut().enumerate() {
            let x = (i % w) as f32;
            let y = (i / w) as f32;
            let dx = x - cx;
            let dy = y - cy;
            let mut r = sample_channel_clamped(&src, w, h, cx + dx * (1.0 + rc), cy + dy * (1.0 + rc), 0);
            let g = p[1];
            let mut b = sample_channel_clamped(&src, w, h, cx + dx * (1.0 - by), cy + dy * (1.0 - by), 2);
            // Purple/magenta fringe suppression where R & B both significantly exceed G
            if def > 0.0 {
                let fringe = (r.min(b) - g).max(0.0);
                if fringe > 0.04 {
                    let pull = fringe * def * 0.65;
                    r -= pull;
                    b -= pull;
                }
            }
            let c = clamp_rgb([r, g, b], is_f32);
            p[0] = c[0];
            p[1] = c[1];
            p[2] = c[2];
        }
    })
}

fn apply_clarity(surf: &Surface, canvas: Rect, amount: f32, radius: f32, midtone_prot: f32) -> Surface {
    let amt = (amount / 100.0).clamp(-1.0, 1.0);
    if amt.abs() < 1e-4 {
        return surf.clone();
    }
    let rad = (radius.round() as usize).clamp(1, 64);
    let mid_p = (midtone_prot / 100.0).clamp(0.0, 1.0);
    transform_surface_rgba(surf, canvas, |px, w, h, is_f32| {
        let blurred = box_blur_rgba(px, w, h, rad);
        for (p, b) in px.iter_mut().zip(blurred.iter()) {
            let lum = luma([p[0], p[1], p[2]]).clamp(0.0, 1.0);
            let blum = luma([b[0], b[1], b[2]]).clamp(0.0, 1.0);
            let detail = lum - blum;
            // Midtone bell envelope prevents harsh haloing in deep shadows or specular highlights
            let bell = 4.0 * lum * (1.0 - lum);
            let weight = (1.0 - mid_p) + mid_p * bell;
            let boost = detail * amt * weight * 1.4;
            let c = clamp_rgb([p[0] + boost, p[1] + boost, p[2] + boost], is_f32);
            p[0] = c[0];
            p[1] = c[1];
            p[2] = c[2];
        }
    })
}

fn apply_dehaze(surf: &Surface, canvas: Rect, amount: f32, sky_prot: f32, sat_boost: f32) -> Surface {
    let amt = (amount / 100.0).clamp(-1.0, 1.0);
    let sat = (sat_boost / 100.0).clamp(-0.5, 0.5);
    if amt.abs() < 1e-4 && sat.abs() < 1e-4 {
        return surf.clone();
    }
    let sky = (sky_prot / 100.0).clamp(0.0, 1.0);
    transform_surface_rgba(surf, canvas, |px, _w, _h, is_f32| {
        // Estimate atmospheric light from brightest dark-channel pixels
        let mut air = [0.88f32, 0.90, 0.94];
        let mut best_dc = 0.0f32;
        for p in px.iter().step_by(7) {
            let dc = p[0].min(p[1]).min(p[2]);
            if dc > best_dc {
                best_dc = dc;
                air = [p[0].clamp(0.5, 1.0), p[1].clamp(0.5, 1.0), p[2].clamp(0.5, 1.0)];
            }
        }
        for p in px.iter_mut() {
            let dc = (p[0] / air[0]).min(p[1] / air[1]).min(p[2] / air[2]).clamp(0.0, 1.0);
            let mut rgb = if amt >= 0.0 {
                let omega = (amt * (1.0 - sky * 0.35)).clamp(0.0, 0.92);
                let t = (1.0 - omega * dc).clamp(0.15, 1.0);
                [(p[0] - air[0] * (1.0 - t)) / t, (p[1] - air[1] * (1.0 - t)) / t, (p[2] - air[2] * (1.0 - t)) / t]
            } else {
                let fog = (-amt * 0.65).clamp(0.0, 0.85);
                [p[0] + (air[0] - p[0]) * fog, p[1] + (air[1] - p[1]) * fog, p[2] + (air[2] - p[2]) * fog]
            };
            let lum = luma(rgb);
            let s_factor = 1.0 + sat;
            rgb[0] = lum + (rgb[0] - lum) * s_factor;
            rgb[1] = lum + (rgb[1] - lum) * s_factor;
            rgb[2] = lum + (rgb[2] - lum) * s_factor;
            let c = clamp_rgb(rgb, is_f32);
            p[0] = c[0];
            p[1] = c[1];
            p[2] = c[2];
        }
    })
}

fn skin_tone_weight(rgb: [f32; 3]) -> f32 {
    let (r, g, b) = (rgb[0], rgb[1], rgb[2]);
    if r <= g || g < b * 0.85 {
        return 0.0;
    }
    let warmth = (r - b).clamp(0.0, 1.0);
    let balance = (1.0 - ((r - g) - (g - b)).abs() * 2.0).clamp(0.0, 1.0);
    (warmth * 2.2 * balance).clamp(0.0, 1.0)
}

fn apply_skin_smooth(surf: &Surface, canvas: Rect, smoothing: f32, radius: f32, detail_pres: f32, skin_only: bool) -> Surface {
    let sm = (smoothing / 100.0).clamp(0.0, 1.0);
    if sm < 1e-4 {
        return surf.clone();
    }
    let rad = (radius.round() as usize).clamp(1, 32);
    let edge_guard = (detail_pres / 100.0).clamp(0.05, 0.98);
    let sigma_range = (0.28 * (1.05 - edge_guard)).max(0.02);
    transform_surface_rgba(surf, canvas, |px, w, h, is_f32| {
        let low = box_blur_rgba(px, w, h, rad);
        let fine = box_blur_rgba(px, w, h, 1);
        for ((p, l), f) in px.iter_mut().zip(low.iter()).zip(fine.iter()) {
            let orig = [p[0], p[1], p[2]];
            let diff = ((orig[0] - l[0]).powi(2) + (orig[1] - l[1]).powi(2) + (orig[2] - l[2]).powi(2)).sqrt();
            let edge_w = (-diff / sigma_range).exp();
            let skin_w = if skin_only { skin_tone_weight(orig) } else { 1.0 };
            let blend = (sm * edge_w * skin_w).clamp(0.0, 0.92);
            // Retain subtle micro-pore texture (orig - fine)
            let pore_keep = edge_guard * 0.45;
            let r = orig[0] * (1.0 - blend) + l[0] * blend + (orig[0] - f[0]) * blend * pore_keep;
            let g = orig[1] * (1.0 - blend) + l[1] * blend + (orig[1] - f[1]) * blend * pore_keep;
            let b = orig[2] * (1.0 - blend) + l[2] * blend + (orig[2] - f[2]) * blend * pore_keep;
            let c = clamp_rgb([r, g, b], is_f32);
            p[0] = c[0];
            p[1] = c[1];
            p[2] = c[2];
        }
    })
}

fn apply_dodge_burn(surf: &Surface, canvas: Rect, lift_sh: f32, rec_hi: f32, local_c: f32, warmth: f32) -> Surface {
    let sh = (lift_sh / 100.0).clamp(0.0, 1.0);
    let hi = (rec_hi / 100.0).clamp(0.0, 1.0);
    let lc = (local_c / 100.0).clamp(0.0, 1.0);
    let wm = (warmth / 100.0).clamp(-0.5, 0.5) * 0.18;
    if sh < 1e-4 && hi < 1e-4 && lc < 1e-4 && wm.abs() < 1e-4 {
        return surf.clone();
    }
    transform_surface_rgba(surf, canvas, |px, w, h, is_f32| {
        let env = box_blur_rgba(px, w, h, 16);
        for (p, e) in px.iter_mut().zip(env.iter()) {
            let el = luma([e[0], e[1], e[2]]).clamp(0.001, 1.0);
            let pl = luma([p[0], p[1], p[2]]).clamp(0.001, 1.0);
            let sh_gain = 1.0 + sh * (1.0 - el).powi(2) * 1.15;
            let hi_comp = 1.0 - hi * el.powi(2) * 0.45;
            let gain = sh_gain * hi_comp;
            let detail = (pl - el) * lc * 0.85;
            let r = p[0] * gain + detail + wm;
            let g = p[1] * gain + detail;
            let b = p[2] * gain + detail - wm;
            let c = clamp_rgb([r, g, b], is_f32);
            p[0] = c[0];
            p[1] = c[1];
            p[2] = c[2];
        }
    })
}

fn apply_film_emulation(surf: &Surface, canvas: Rect, stock: &str, strength: f32, fade: f32, grain: f32) -> Surface {
    let str_k = (strength / 100.0).clamp(0.0, 1.0);
    let fade_k = (fade / 100.0).clamp(0.0, 1.0) * 0.14;
    if str_k < 1e-4 && fade_k < 1e-4 && grain < 1e-4 {
        return surf.clone();
    }
    let out = transform_surface_rgba(surf, canvas, |px, _w, _h, is_f32| {
        for p in px.iter_mut() {
            let (r, g, b) = (p[0].clamp(0.0, 1.0), p[1].clamp(0.0, 1.0), p[2].clamp(0.0, 1.0));
            let lum = luma([r, g, b]);
            let graded = match stock {
                "fujiVelvia50" => {
                    // Punchy landscape contrast, rich emerald greens and deep cobalt skies
                    let s = 1.32;
                    let cr = lum + (r - lum) * s + 0.02 * r;
                    let cg = lum + (g - lum) * (s * 1.05);
                    let cb = lum + (b - lum) * (s * 1.08);
                    [cr.powf(0.95), cg.powf(0.98), cb.powf(0.96)]
                }
                "kodakTriX400" => {
                    // Classic silver-rich high-contrast panchromatic black & white
                    let bw = (0.28 * r + 0.58 * g + 0.14 * b).clamp(0.0, 1.0);
                    let s_curve = bw * bw * (3.0 - 2.0 * bw);
                    let v = bw * 0.35 + s_curve * 0.65;
                    [v, v, v]
                }
                "cinestill800T" => {
                    // Tungsten cinema stock: cool cyan/teal shadows, warm amber highlights
                    let hi = lum * lum;
                    let sh = (1.0 - lum) * (1.0 - lum);
                    [r + 0.08 * hi - 0.04 * sh, g + 0.02 * hi + 0.02 * sh, b - 0.05 * hi + 0.09 * sh]
                }
                "polaroid600" => {
                    // Creamy instant-film nostalgia: warm lifted shadows, soft magenta-gold highlights
                    [r * 0.94 + 0.06, g * 0.92 + 0.04, b * 0.84 + 0.03]
                }
                _ => {
                    // kodakPortra400: warm golden skin tones, soft highlight roll-off, natural shadows
                    let hi = lum.sqrt();
                    [r * 0.96 + 0.045 * hi, g * 0.96 + 0.025 * hi, b * 0.93]
                }
            };
            let mut rgb = [
                r + (graded[0] - r) * str_k,
                g + (graded[1] - g) * str_k,
                b + (graded[2] - b) * str_k,
            ];
            // Matte shadow fade lift
            for ch in &mut rgb {
                *ch = fade_k + *ch * (1.0 - fade_k * 0.65);
            }
            let c = clamp_rgb(rgb, is_f32);
            p[0] = c[0];
            p[1] = c[1];
            p[2] = c[2];
        }
    });
    if grain > 0.5 {
        apply_film_grain(&out, canvas, grain * str_k.max(0.35), 2.0, 45.0, 65.0, stock == "kodakTriX400", 77)
    } else {
        out
    }
}

/// Smart-filter & live-preview surface hook for all 11 `filter.photokitty.*` filters.
pub fn apply_to_surface(id: &str, p: &Value, surf: &Surface, canvas: Rect) -> Option<Surface> {
    match id {
        VIGNETTE => {
            let amount = f_range(id, p, "amount", -100.0, 100.0, -40.0).ok()?;
            let midpoint = f_range(id, p, "midpoint", 0.0, 100.0, 50.0).ok()?;
            let roundness = f_range(id, p, "roundness", -100.0, 100.0, 0.0).ok()?;
            let feather = f_range(id, p, "feather", 0.0, 100.0, 65.0).ok()?;
            let highlight_recovery = f_range(id, p, "highlightRecovery", 0.0, 100.0, 35.0).ok()?;
            Some(apply_vignette(surf, canvas, amount, midpoint, roundness, feather, highlight_recovery))
        }
        SPLIT_TONING => {
            let sh_h = f_range(id, p, "shadowHue", 0.0, 360.0, 215.0).ok()?;
            let sh_s = f_range(id, p, "shadowSaturation", 0.0, 100.0, 25.0).ok()?;
            let hi_h = f_range(id, p, "highlightHue", 0.0, 360.0, 42.0).ok()?;
            let hi_s = f_range(id, p, "highlightSaturation", 0.0, 100.0, 25.0).ok()?;
            let bal = f_range(id, p, "balance", -100.0, 100.0, 0.0).ok()?;
            Some(apply_split_toning(surf, canvas, sh_h, sh_s, hi_h, hi_s, bal))
        }
        FILM_GRAIN => {
            let amount = f_range(id, p, "amount", 0.0, 100.0, 28.0).ok()?;
            let size = f_range(id, p, "size", 1.0, 10.0, 2.0).ok()?;
            let roughness = f_range(id, p, "roughness", 0.0, 100.0, 50.0).ok()?;
            let shadow_resp = f_range(id, p, "shadowResponse", 0.0, 100.0, 65.0).ok()?;
            let mono = bool_param(id, p, "monochromatic", true).ok()?;
            let seed = i_range(id, p, "seed", 0, 100_000, 42).ok()? as u32;
            Some(apply_film_grain(surf, canvas, amount, size, roughness, shadow_resp, mono, seed))
        }
        BLOOM => {
            let threshold = f_range(id, p, "threshold", 0.0, 100.0, 70.0).ok()?;
            let radius = f_range(id, p, "radius", 1.0, 100.0, 18.0).ok()?;
            let intensity = f_range(id, p, "intensity", 0.0, 100.0, 45.0).ok()?;
            let warmth = f_range(id, p, "halationWarmth", 0.0, 100.0, 40.0).ok()?;
            Some(apply_bloom(surf, canvas, threshold, radius, intensity, warmth))
        }
        ORTON => {
            let radius = f_range(id, p, "radius", 1.0, 100.0, 22.0).ok()?;
            let glow = f_range(id, p, "glow", 0.0, 100.0, 45.0).ok()?;
            let contrast = f_range(id, p, "contrast", 0.0, 100.0, 30.0).ok()?;
            let warmth = f_range(id, p, "warmth", -50.0, 50.0, 8.0).ok()?;
            Some(apply_orton(surf, canvas, radius, glow, contrast, warmth))
        }
        CHROMATIC_ABERRATION => {
            let rc = f_range(id, p, "redCyan", -100.0, 100.0, 0.0).ok()?;
            let by = f_range(id, p, "blueYellow", -100.0, 100.0, 0.0).ok()?;
            let def = f_range(id, p, "defringe", 0.0, 100.0, 50.0).ok()?;
            Some(apply_chromatic_aberration(surf, canvas, rc, by, def))
        }
        CLARITY => {
            let amount = f_range(id, p, "amount", -100.0, 100.0, 35.0).ok()?;
            let radius = f_range(id, p, "radius", 1.0, 100.0, 20.0).ok()?;
            let prot = f_range(id, p, "midtoneProtection", 0.0, 100.0, 60.0).ok()?;
            Some(apply_clarity(surf, canvas, amount, radius, prot))
        }
        DEHAZE => {
            let amount = f_range(id, p, "amount", -100.0, 100.0, 40.0).ok()?;
            let sky = f_range(id, p, "skyProtection", 0.0, 100.0, 50.0).ok()?;
            let sat = f_range(id, p, "saturationBoost", -50.0, 50.0, 15.0).ok()?;
            Some(apply_dehaze(surf, canvas, amount, sky, sat))
        }
        SKIN_SMOOTH => {
            let smoothing = f_range(id, p, "smoothing", 0.0, 100.0, 50.0).ok()?;
            let radius = f_range(id, p, "radius", 1.0, 50.0, 8.0).ok()?;
            let detail = f_range(id, p, "detailPreservation", 0.0, 100.0, 65.0).ok()?;
            let skin_only = bool_param(id, p, "skinTonesOnly", true).ok()?;
            Some(apply_skin_smooth(surf, canvas, smoothing, radius, detail, skin_only))
        }
        DODGE_BURN => {
            let sh = f_range(id, p, "liftShadows", 0.0, 100.0, 35.0).ok()?;
            let hi = f_range(id, p, "recoverHighlights", 0.0, 100.0, 35.0).ok()?;
            let lc = f_range(id, p, "localContrast", 0.0, 100.0, 25.0).ok()?;
            let wm = f_range(id, p, "warmth", -50.0, 50.0, 0.0).ok()?;
            Some(apply_dodge_burn(surf, canvas, sh, hi, lc, wm))
        }
        FILM_EMULATION => {
            let stock = choice_param(
                id,
                p,
                "stock",
                &["kodakPortra400", "fujiVelvia50", "kodakTriX400", "cinestill800T", "polaroid600"],
                "kodakPortra400",
            )
            .ok()?;
            let strength = f_range(id, p, "strength", 0.0, 100.0, 80.0).ok()?;
            let fade = f_range(id, p, "fade", 0.0, 100.0, 15.0).ok()?;
            let grain = f_range(id, p, "grain", 0.0, 100.0, 20.0).ok()?;
            Some(apply_film_emulation(surf, canvas, stock, strength, fade, grain))
        }
        _ => None,
    }
}

fn run_vignette(s: &mut Session, p: &Value) -> Result<Value> {
    ensure_object(VIGNETTE, p)?;
    f_range(VIGNETTE, p, "amount", -100.0, 100.0, -40.0)?;
    f_range(VIGNETTE, p, "midpoint", 0.0, 100.0, 50.0)?;
    f_range(VIGNETTE, p, "roundness", -100.0, 100.0, 0.0)?;
    f_range(VIGNETTE, p, "feather", 0.0, 100.0, 65.0)?;
    f_range(VIGNETTE, p, "highlightRecovery", 0.0, 100.0, 35.0)?;
    run_photo_filter(s, VIGNETTE, "Vignette & Lens Falloff", p)
}

fn run_split_toning(s: &mut Session, p: &Value) -> Result<Value> {
    ensure_object(SPLIT_TONING, p)?;
    f_range(SPLIT_TONING, p, "shadowHue", 0.0, 360.0, 215.0)?;
    f_range(SPLIT_TONING, p, "shadowSaturation", 0.0, 100.0, 25.0)?;
    f_range(SPLIT_TONING, p, "highlightHue", 0.0, 360.0, 42.0)?;
    f_range(SPLIT_TONING, p, "highlightSaturation", 0.0, 100.0, 25.0)?;
    f_range(SPLIT_TONING, p, "balance", -100.0, 100.0, 0.0)?;
    run_photo_filter(s, SPLIT_TONING, "Split Toning & Color Grade", p)
}

fn run_film_grain(s: &mut Session, p: &Value) -> Result<Value> {
    ensure_object(FILM_GRAIN, p)?;
    f_range(FILM_GRAIN, p, "amount", 0.0, 100.0, 28.0)?;
    f_range(FILM_GRAIN, p, "size", 1.0, 10.0, 2.0)?;
    f_range(FILM_GRAIN, p, "roughness", 0.0, 100.0, 50.0)?;
    f_range(FILM_GRAIN, p, "shadowResponse", 0.0, 100.0, 65.0)?;
    bool_param(FILM_GRAIN, p, "monochromatic", true)?;
    i_range(FILM_GRAIN, p, "seed", 0, 100_000, 42)?;
    run_photo_filter(s, FILM_GRAIN, "Analog Film Grain", p)
}

fn run_bloom(s: &mut Session, p: &Value) -> Result<Value> {
    ensure_object(BLOOM, p)?;
    f_range(BLOOM, p, "threshold", 0.0, 100.0, 70.0)?;
    f_range(BLOOM, p, "radius", 1.0, 100.0, 18.0)?;
    f_range(BLOOM, p, "intensity", 0.0, 100.0, 45.0)?;
    f_range(BLOOM, p, "halationWarmth", 0.0, 100.0, 40.0)?;
    run_photo_filter(s, BLOOM, "Halation & Highlight Bloom", p)
}

fn run_orton(s: &mut Session, p: &Value) -> Result<Value> {
    ensure_object(ORTON, p)?;
    f_range(ORTON, p, "radius", 1.0, 100.0, 22.0)?;
    f_range(ORTON, p, "glow", 0.0, 100.0, 45.0)?;
    f_range(ORTON, p, "contrast", 0.0, 100.0, 30.0)?;
    f_range(ORTON, p, "warmth", -50.0, 50.0, 8.0)?;
    run_photo_filter(s, ORTON, "Orton Dreamy Glow", p)
}

fn run_chromatic_aberration(s: &mut Session, p: &Value) -> Result<Value> {
    ensure_object(CHROMATIC_ABERRATION, p)?;
    f_range(CHROMATIC_ABERRATION, p, "redCyan", -100.0, 100.0, 0.0)?;
    f_range(CHROMATIC_ABERRATION, p, "blueYellow", -100.0, 100.0, 0.0)?;
    f_range(CHROMATIC_ABERRATION, p, "defringe", 0.0, 100.0, 50.0)?;
    run_photo_filter(s, CHROMATIC_ABERRATION, "Chromatic Aberration & Defringe", p)
}

fn run_clarity(s: &mut Session, p: &Value) -> Result<Value> {
    ensure_object(CLARITY, p)?;
    f_range(CLARITY, p, "amount", -100.0, 100.0, 35.0)?;
    f_range(CLARITY, p, "radius", 1.0, 100.0, 20.0)?;
    f_range(CLARITY, p, "midtoneProtection", 0.0, 100.0, 60.0)?;
    run_photo_filter(s, CLARITY, "Clarity & Micro-Contrast", p)
}

fn run_dehaze(s: &mut Session, p: &Value) -> Result<Value> {
    ensure_object(DEHAZE, p)?;
    f_range(DEHAZE, p, "amount", -100.0, 100.0, 40.0)?;
    f_range(DEHAZE, p, "skyProtection", 0.0, 100.0, 50.0)?;
    f_range(DEHAZE, p, "saturationBoost", -50.0, 50.0, 15.0)?;
    run_photo_filter(s, DEHAZE, "Dehaze & Atmospheric Depth", p)
}

fn run_skin_smooth(s: &mut Session, p: &Value) -> Result<Value> {
    ensure_object(SKIN_SMOOTH, p)?;
    f_range(SKIN_SMOOTH, p, "smoothing", 0.0, 100.0, 50.0)?;
    f_range(SKIN_SMOOTH, p, "radius", 1.0, 50.0, 8.0)?;
    f_range(SKIN_SMOOTH, p, "detailPreservation", 0.0, 100.0, 65.0)?;
    bool_param(SKIN_SMOOTH, p, "skinTonesOnly", true)?;
    run_photo_filter(s, SKIN_SMOOTH, "Skin Smoothing & Portrait Polish", p)
}

fn run_dodge_burn(s: &mut Session, p: &Value) -> Result<Value> {
    ensure_object(DODGE_BURN, p)?;
    f_range(DODGE_BURN, p, "liftShadows", 0.0, 100.0, 35.0)?;
    f_range(DODGE_BURN, p, "recoverHighlights", 0.0, 100.0, 35.0)?;
    f_range(DODGE_BURN, p, "localContrast", 0.0, 100.0, 25.0)?;
    f_range(DODGE_BURN, p, "warmth", -50.0, 50.0, 0.0)?;
    run_photo_filter(s, DODGE_BURN, "Dodge & Burn Tone Rescue", p)
}

fn run_film_emulation(s: &mut Session, p: &Value) -> Result<Value> {
    ensure_object(FILM_EMULATION, p)?;
    choice_param(
        FILM_EMULATION,
        p,
        "stock",
        &["kodakPortra400", "fujiVelvia50", "kodakTriX400", "cinestill800T", "polaroid600"],
        "kodakPortra400",
    )?;
    f_range(FILM_EMULATION, p, "strength", 0.0, 100.0, 80.0)?;
    f_range(FILM_EMULATION, p, "fade", 0.0, 100.0, 15.0)?;
    f_range(FILM_EMULATION, p, "grain", 0.0, 100.0, 20.0)?;
    run_photo_filter(s, FILM_EMULATION, "Film Stock Emulation", p)
}

// ---------- Feature 12: Layer › Frequency Separation… ----------

fn run_frequency_separation(s: &mut Session, p: &Value) -> Result<Value> {
    ensure_object(FREQ_SEP, p)?;
    let radius = f_range(FREQ_SEP, p, "radius", 1.0, 50.0, 8.0)?;
    let create_group = bool_param(FREQ_SEP, p, "createGroup", true)?;
    let rad = (radius.round() as usize).clamp(1, 50);
    let layer_id = crate::commands::layer_param(s, p)?;

    let mut low_id_out = 0u64;
    let mut high_id_out = 0u64;
    s.edit("Frequency Separation", |doc: &mut Document, active| {
        let canvas = doc.bounds();
        let locks = doc.effective_locks(layer_id);
        let base_layer = doc.layer(layer_id).ok_or(EngineError::NoLayer(layer_id))?.clone();
        if locks.all || locks.pixels {
            return Err(EngineError::Other(format!("layer \"{}\" is locked", base_layer.name)));
        }
        let LayerContent::Raster(orig_surf) = &base_layer.content else {
            return Err(EngineError::Other("Frequency Separation requires a pixel layer".into()));
        };
        let area = canvas.intersect(&orig_surf.content_bounds().union(&canvas));
        let n_px = u64::from(area.width()) * u64::from(area.height());
        let Some(len) = (n_px > 0 && n_px <= MAX_PIXELS).then(|| usize::try_from(n_px).ok()).flatten() else {
            return Err(EngineError::Other("layer area cannot be processed".into()));
        };
        let (w, h) = (area.width() as usize, area.height() as usize);
        let mut orig_rgba = vec![[0.0f32; 4]; len];
        orig_surf.read_rgba_into(area, &mut orig_rgba);
        let low_rgba = box_blur_rgba(&orig_rgba, w, h, rad);

        let low_surf = transform_surface_rgba(orig_surf, canvas, |px, _, _, _| {
            for (dst, src) in px.iter_mut().zip(low_rgba.iter()) {
                dst[0] = src[0];
                dst[1] = src[1];
                dst[2] = src[2];
            }
        });
        let high_surf = transform_surface_rgba(orig_surf, canvas, |px, _, _, is_f32| {
            for ((dst, orig), low) in px.iter_mut().zip(orig_rgba.iter()).zip(low_rgba.iter()) {
                // Linear Light high-pass encoding: 0.5 + (orig - low) * 0.5
                let r = 0.5 + (orig[0] - low[0]) * 0.5;
                let g = 0.5 + (orig[1] - low[1]) * 0.5;
                let b = 0.5 + (orig[2] - low[2]) * 0.5;
                let c = clamp_rgb([r, g, b], is_f32);
                dst[0] = c[0];
                dst[1] = c[1];
                dst[2] = c[2];
            }
        });

        let mut low_layer = Layer::new(format!("{} — Low (Color & Tone)", base_layer.name), LayerContent::Raster(low_surf));
        low_layer.opacity = base_layer.opacity;
        low_layer.blend = base_layer.blend;
        let low_id = low_layer.id;

        let mut high_layer = Layer::new(format!("{} — High (Texture & Detail)", base_layer.name), LayerContent::Raster(high_surf));
        high_layer.blend = BlendMode::LinearLight;
        high_layer.opacity = 1.0;
        let high_id = high_layer.id;
        low_id_out = low_id.0;
        high_id_out = high_id.0;

        // Hide the original source layer so the separated pair takes its visual place non-destructively
        if let Some(orig_mut) = doc.layer_mut(layer_id) {
            orig_mut.visible = false;
        }

        if create_group {
            let group = Layer::group(format!("{} (Frequency Separation)", base_layer.name), vec![low_layer, high_layer]);
            doc.insert_above(Some(layer_id), group);
        } else {
            doc.insert_above(Some(layer_id), low_layer);
            doc.insert_above(Some(low_id), high_layer);
        }
        *active = Some(high_id);
        Ok(())
    })?;

    Ok(json!({
        "lowLayer": low_id_out,
        "highLayer": high_id_out,
        "radius": radius,
        "grouped": create_group,
    }))
}

// ---------- Feature 13: Select › Luminosity Mask… ----------

fn run_luminosity_mask(s: &mut Session, p: &Value) -> Result<Value> {
    ensure_object(LUM_MASK, p)?;
    let zone = choice_param(
        LUM_MASK,
        p,
        "zone",
        &["highlights", "brightHighlights", "midtones", "shadows", "deepShadows"],
        "highlights",
    )?;
    let feather = f_range(LUM_MASK, p, "feather", 0.0, 100.0, 20.0)?;
    let invert = bool_param(LUM_MASK, p, "invert", false)?;

    s.edit("Luminosity Mask", |doc: &mut Document, _| {
        let comp = photocraft_compose::flatten_to_surface(doc, doc.pixel_format(), None);
        let bounds = doc.bounds();
        let (w, h) = (bounds.width() as usize, bounds.height() as usize);
        let n_px = u64::from(bounds.width()) * u64::from(bounds.height());
        let Some(len) = (n_px > 0 && n_px <= MAX_PIXELS).then(|| usize::try_from(n_px).ok()).flatten() else {
            return Err(EngineError::Other("canvas is too large for luminosity mask".into()));
        };
        let mut rgba = vec![[0.0f32; 4]; len];
        comp.read_rgba_into(bounds, &mut rgba);
        if feather >= 1.0 {
            let rad = ((feather * 0.25).round() as usize).clamp(1, 32);
            rgba = box_blur_rgba(&rgba, w, h, rad);
        }
        let mut mask_data = vec![0.0f32; len];
        let mut any_selected = false;
        for (px, dst) in rgba.iter().zip(mask_data.iter_mut()) {
            let l = luma([px[0], px[1], px[2]]).clamp(0.0, 1.0);
            let mut v = match zone {
                "highlights" => l * l,
                "brightHighlights" => l.powi(4),
                "midtones" => (4.0 * l * (1.0 - l)).powf(1.2),
                "shadows" => (1.0 - l).powi(2),
                "deepShadows" => (1.0 - l).powi(4),
                _ => l,
            };
            v *= px[3].clamp(0.0, 1.0);
            if invert {
                v = 1.0 - v;
            }
            let clamped = v.clamp(0.0, 1.0);
            if clamped > 1.0 / 255.0 {
                any_selected = true;
            }
            *dst = clamped;
        }
        if any_selected {
            let mut sel = Surface::new(PixelFormat::GRAY8);
            sel.write_region(bounds, &mask_data);
            sel.prune();
            doc.selection = Some(sel);
        } else {
            doc.selection = None;
        }
        Ok(())
    })?;

    Ok(json!({"zone": zone, "feather": feather, "invert": invert}))
}

// ---------- Feature 14: Image › Auto White Balance & Tint… ----------

fn run_auto_white_balance(s: &mut Session, p: &Value) -> Result<Value> {
    ensure_object(AUTO_WB, p)?;
    let strength = f_range(AUTO_WB, p, "strength", 0.0, 100.0, 85.0)?;
    let method = choice_param(AUTO_WB, p, "method", &["hybrid", "grayWorld", "highlightNeutral"], "hybrid")?;
    let protect_hi = bool_param(AUTO_WB, p, "protectHighlights", true)?;
    let str_k = (strength / 100.0).clamp(0.0, 1.0);

    let id = crate::commands::layer_param(s, p)?;
    let mut gains_out = [1.0f32, 1.0, 1.0];

    s.edit("Auto White Balance", |doc: &mut Document, _| {
        let canvas = doc.bounds();
        let selection = doc.selection.clone();
        let locks = doc.effective_locks(id);
        let l = doc.layer_mut(id).ok_or(EngineError::NoLayer(id))?;
        if locks.all || locks.pixels {
            return Err(EngineError::Other(format!("layer \"{}\" is locked", l.name)));
        }
        let LayerContent::Raster(surf) = &mut l.content else {
            return Err(EngineError::Other("Auto White Balance requires a pixel layer".into()));
        };
        let out = transform_surface_rgba(surf, canvas, |px, _w, _h, is_f32| {
            let mut sum = [0.0f64; 3];
            let mut count = 0u64;
            let mut hi_sum = [0.0f64; 3];
            let mut hi_count = 0u64;
            for p in px.iter() {
                if p[3] < 0.05 {
                    continue;
                }
                let lum = luma([p[0], p[1], p[2]]);
                if (0.05..=0.95).contains(&lum) {
                    sum[0] += f64::from(p[0]);
                    sum[1] += f64::from(p[1]);
                    sum[2] += f64::from(p[2]);
                    count += 1;
                }
                if (0.70..=0.96).contains(&lum) {
                    hi_sum[0] += f64::from(p[0]);
                    hi_sum[1] += f64::from(p[1]);
                    hi_sum[2] += f64::from(p[2]);
                    hi_count += 1;
                }
            }
            if count == 0 {
                return;
            }
            let gw = [
                (sum[0] / count as f64).max(1e-3) as f32,
                (sum[1] / count as f64).max(1e-3) as f32,
                (sum[2] / count as f64).max(1e-3) as f32,
            ];
            let hn = if hi_count > 0 {
                [
                    (hi_sum[0] / hi_count as f64).max(1e-3) as f32,
                    (hi_sum[1] / hi_count as f64).max(1e-3) as f32,
                    (hi_sum[2] / hi_count as f64).max(1e-3) as f32,
                ]
            } else {
                gw
            };
            let illum = match method {
                "grayWorld" => gw,
                "highlightNeutral" => hn,
                _ => [gw[0] * 0.65 + hn[0] * 0.35, gw[1] * 0.65 + hn[1] * 0.35, gw[2] * 0.65 + hn[2] * 0.35],
            };
            let target_l = luma(illum).max(1e-3);
            let raw_gains = [
                (target_l / illum[0]).clamp(0.6, 1.65),
                (target_l / illum[1]).clamp(0.6, 1.65),
                (target_l / illum[2]).clamp(0.6, 1.65),
            ];
            let gains = [
                1.0 + (raw_gains[0] - 1.0) * str_k,
                1.0 + (raw_gains[1] - 1.0) * str_k,
                1.0 + (raw_gains[2] - 1.0) * str_k,
            ];
            gains_out = gains;
            for p in px.iter_mut() {
                let lum = luma([p[0], p[1], p[2]]).clamp(0.0, 1.0);
                let g_weight = if protect_hi && lum > 0.82 {
                    1.0 - ((lum - 0.82) / 0.18).clamp(0.0, 1.0) * 0.75
                } else {
                    1.0
                };
                let eff = [
                    1.0 + (gains[0] - 1.0) * g_weight,
                    1.0 + (gains[1] - 1.0) * g_weight,
                    1.0 + (gains[2] - 1.0) * g_weight,
                ];
                let c = clamp_rgb([p[0] * eff[0], p[1] * eff[1], p[2] * eff[2]], is_f32);
                p[0] = c[0];
                p[1] = c[1];
                p[2] = c[2];
            }
        });
        *surf = match &selection {
            Some(sel) => mix_by_selection(surf, &out, sel),
            None => out,
        };
        Ok(())
    })?;

    Ok(json!({"layer": id.0, "gains": gains_out, "method": method}))
}

// ---------- Feature 15: Image › Extract Photo Palette Swatch Card… ----------

fn extract_dominant_colors(doc: &Document, k: usize) -> Vec<[f32; 3]> {
    let thumb = photocraft_compose::render_reduced(doc, 96, 96);
    let mut samples: Vec<[f32; 3]> = Vec::new();
    for px in &thumb.px {
        if px[3] > 0.12 {
            samples.push([px[0].clamp(0.0, 1.0), px[1].clamp(0.0, 1.0), px[2].clamp(0.0, 1.0)]);
        }
    }
    if samples.is_empty() {
        return vec![[0.19, 0.63, 0.95]; k.max(1)];
    }
    let k = k.clamp(2, 12);
    // Deterministic farthest-point k-means++ seeding sorted by luminance
    let mut centers: Vec<[f32; 3]> = Vec::with_capacity(k);
    centers.push(samples[samples.len() / 2]);
    while centers.len() < k {
        let mut best_sample = samples[0];
        let mut best_dist = -1.0f32;
        for &s in samples.iter().step_by(3) {
            let min_d = centers
                .iter()
                .map(|c| (s[0] - c[0]).powi(2) + (s[1] - c[1]).powi(2) + (s[2] - c[2]).powi(2))
                .fold(f32::MAX, f32::min);
            if min_d > best_dist {
                best_dist = min_d;
                best_sample = s;
            }
        }
        centers.push(best_sample);
    }
    for _ in 0..8 {
        let mut sums = vec![[0.0f32; 3]; k];
        let mut counts = vec![0usize; k];
        for &s in &samples {
            let mut best_i = 0usize;
            let mut best_d = f32::MAX;
            for (ci, c) in centers.iter().enumerate() {
                let d = (s[0] - c[0]).powi(2) + (s[1] - c[1]).powi(2) + (s[2] - c[2]).powi(2);
                if d < best_d {
                    best_d = d;
                    best_i = ci;
                }
            }
            if let (Some(sum), Some(cnt)) = (sums.get_mut(best_i), counts.get_mut(best_i)) {
                sum[0] += s[0];
                sum[1] += s[1];
                sum[2] += s[2];
                *cnt += 1;
            }
        }
        for ((c, sum), &cnt) in centers.iter_mut().zip(sums.iter()).zip(counts.iter()) {
            if cnt > 0 {
                *c = [sum[0] / cnt as f32, sum[1] / cnt as f32, sum[2] / cnt as f32];
            }
        }
    }
    centers.sort_by(|a, b| luma(*a).total_cmp(&luma(*b)));
    centers
}

fn rgb_hex(c: [f32; 3]) -> String {
    let r = (c[0].clamp(0.0, 1.0) * 255.0).round() as u8;
    let g = (c[1].clamp(0.0, 1.0) * 255.0).round() as u8;
    let b = (c[2].clamp(0.0, 1.0) * 255.0).round() as u8;
    format!("#{r:02X}{g:02X}{b:02X}")
}

fn run_extract_palette_card(s: &mut Session, p: &Value) -> Result<Value> {
    ensure_object(PALETTE_CARD, p)?;
    let count = i_range(PALETTE_CARD, p, "count", 3, 10, 5)? as usize;
    let add_layer = bool_param(PALETTE_CARD, p, "addLayer", true)?;
    let position = choice_param(PALETTE_CARD, p, "position", &["bottom", "top", "left", "right"], "bottom")?;
    let add_swatches = bool_param(PALETTE_CARD, p, "addToSwatches", true)?;

    let doc_snapshot = s.active().ok_or(EngineError::NoDocument)?.doc.clone();
    let colors = extract_dominant_colors(&doc_snapshot, count);
    let hex_list: Vec<String> = colors.iter().copied().map(rgb_hex).collect();

    if add_swatches {
        let items: Vec<Swatch> = colors
            .iter()
            .zip(hex_list.iter())
            .map(|(&c, hex)| Swatch { name: format!("Photo {hex}"), color: SwatchColor::Rgb(c), kind: SwatchKind::Process })
            .collect();
        s.presets.swatches.retain(|g| g.name != "Photo Palette");
        s.presets.swatches.push(Group::new("Photo Palette", items));
        s.presets_changed();
    }

    let mut card_layer_id = None;
    if add_layer {
        s.edit("Extract Photo Palette Card", |doc: &mut Document, active| {
            let (cw, ch) = (doc.size.width as i32, doc.size.height as i32);
            let horizontal = matches!(position, "bottom" | "top");
            let strip_thick = if horizontal { (ch / 10).clamp(20, 120) } else { (cw / 10).clamp(20, 120) };
            let pad = (strip_thick / 7).clamp(2, 16);
            let rect = match position {
                "top" => Rect::new(0, 0, cw, strip_thick),
                "left" => Rect::new(0, 0, strip_thick, ch),
                "right" => Rect::new((cw - strip_thick).max(0), 0, cw, ch),
                _ => Rect::new(0, (ch - strip_thick).max(0), cw, ch),
            };
            let (rw, rh) = (rect.width() as usize, rect.height() as usize);
            let fmt = doc.pixel_format();
            let n = fmt.channels();
            let mut data = vec![0.0f32; rw * rh * n];
            let n_col = colors.len().max(1);
            for y in 0..rh {
                for x in 0..rw {
                    let in_pad = (x as i32) < pad || (x as i32) >= (rw as i32 - pad) || (y as i32) < pad || (y as i32) >= (rh as i32 - pad);
                    let rgba = if in_pad {
                        [0.09, 0.10, 0.12, 0.94]
                    } else {
                        let idx = if horizontal {
                            ((x as i32 - pad).max(0) as usize * n_col) / (rw.saturating_sub(2 * pad as usize)).max(1)
                        } else {
                            ((y as i32 - pad).max(0) as usize * n_col) / (rh.saturating_sub(2 * pad as usize)).max(1)
                        };
                        let c = colors.get(idx.min(n_col - 1)).copied().unwrap_or([0.5, 0.5, 0.5]);
                        [c[0], c[1], c[2], 1.0]
                    };
                    if let Some(dst) = data.get_mut((y * rw + x) * n..(y * rw + x + 1) * n) {
                        from_rgba_into(&fmt, rgba, dst);
                    }
                }
            }
            let mut surf = Surface::new(fmt);
            surf.write_region(rect, &data);
            surf.prune();
            let layer = Layer::new("Photo Palette Card", LayerContent::Raster(surf));
            let id = layer.id;
            card_layer_id = Some(id.0);
            doc.layers.push(layer);
            *active = Some(id);
            Ok(())
        })?;
    }

    Ok(json!({
        "colors": hex_list,
        "layer": card_layer_id,
        "addedToSwatches": add_swatches,
    }))
}

pub fn specs() -> Vec<CommandSpec> {
    vec![
        CommandSpec {
            id: VIGNETTE,
            label: "Vignette & Lens Falloff…",
            menu: &["Filter", "PhotoKitty Photo"],
            shortcut: None,
            params: r#"{"amount":-100..100=-40,"midpoint":0..100=50,"roundness":-100..100=0,"feather":0..100=65,"highlightRecovery":0..100=35}"#,
            enabled: filterable_rgb_or_gray,
            run: run_vignette,
            journal: true,
        },
        CommandSpec {
            id: SPLIT_TONING,
            label: "Split Toning & Color Grade…",
            menu: &["Filter", "PhotoKitty Photo"],
            shortcut: None,
            params: r#"{"shadowHue":0..360=215,"shadowSaturation":0..100=25,"highlightHue":0..360=42,"highlightSaturation":0..100=25,"balance":-100..100=0}"#,
            enabled: filterable_rgb_or_gray,
            run: run_split_toning,
            journal: true,
        },
        CommandSpec {
            id: FILM_GRAIN,
            label: "Analog Film Grain…",
            menu: &["Filter", "PhotoKitty Photo"],
            shortcut: None,
            params: r#"{"amount":0..100=28,"size":1..10=2,"roughness":0..100=50,"shadowResponse":0..100=65,"monochromatic":bool=true,"seed":0..10000=42}"#,
            enabled: filterable_rgb_or_gray,
            run: run_film_grain,
            journal: true,
        },
        CommandSpec {
            id: BLOOM,
            label: "Halation & Highlight Bloom…",
            menu: &["Filter", "PhotoKitty Photo"],
            shortcut: None,
            params: r#"{"threshold":0..100=70,"radius":1..100=18,"intensity":0..100=45,"halationWarmth":0..100=40}"#,
            enabled: filterable_rgb_or_gray,
            run: run_bloom,
            journal: true,
        },
        CommandSpec {
            id: ORTON,
            label: "Orton Dreamy Glow…",
            menu: &["Filter", "PhotoKitty Photo"],
            shortcut: None,
            params: r#"{"radius":1..100=22,"glow":0..100=45,"contrast":0..100=30,"warmth":-50..50=8}"#,
            enabled: filterable_rgb_or_gray,
            run: run_orton,
            journal: true,
        },
        CommandSpec {
            id: CHROMATIC_ABERRATION,
            label: "Chromatic Aberration & Defringe…",
            menu: &["Filter", "PhotoKitty Photo"],
            shortcut: None,
            params: r#"{"redCyan":-100..100=0,"blueYellow":-100..100=0,"defringe":0..100=50}"#,
            enabled: filterable_rgb_or_gray,
            run: run_chromatic_aberration,
            journal: true,
        },
        CommandSpec {
            id: CLARITY,
            label: "Clarity & Micro-Contrast…",
            menu: &["Filter", "PhotoKitty Photo"],
            shortcut: None,
            params: r#"{"amount":-100..100=35,"radius":1..100=20,"midtoneProtection":0..100=60}"#,
            enabled: filterable_rgb_or_gray,
            run: run_clarity,
            journal: true,
        },
        CommandSpec {
            id: DEHAZE,
            label: "Dehaze & Atmospheric Depth…",
            menu: &["Filter", "PhotoKitty Photo"],
            shortcut: None,
            params: r#"{"amount":-100..100=40,"skyProtection":0..100=50,"saturationBoost":-50..50=15}"#,
            enabled: filterable_rgb_or_gray,
            run: run_dehaze,
            journal: true,
        },
        CommandSpec {
            id: SKIN_SMOOTH,
            label: "Skin Smoothing & Portrait Polish…",
            menu: &["Filter", "PhotoKitty Photo"],
            shortcut: None,
            params: r#"{"smoothing":0..100=50,"radius":1..50=8,"detailPreservation":0..100=65,"skinTonesOnly":bool=true}"#,
            enabled: filterable_rgb_or_gray,
            run: run_skin_smooth,
            journal: true,
        },
        CommandSpec {
            id: DODGE_BURN,
            label: "Dodge & Burn Tone Rescue…",
            menu: &["Filter", "PhotoKitty Photo"],
            shortcut: None,
            params: r#"{"liftShadows":0..100=35,"recoverHighlights":0..100=35,"localContrast":0..100=25,"warmth":-50..50=0}"#,
            enabled: filterable_rgb_or_gray,
            run: run_dodge_burn,
            journal: true,
        },
        CommandSpec {
            id: FILM_EMULATION,
            label: "Film Stock Emulation…",
            menu: &["Filter", "PhotoKitty Photo"],
            shortcut: None,
            params: r#"{"stock":"kodakPortra400|fujiVelvia50|kodakTriX400|cinestill800T|polaroid600"="kodakPortra400","strength":0..100=80,"fade":0..100=15,"grain":0..100=20}"#,
            enabled: filterable_rgb_or_gray,
            run: run_film_emulation,
            journal: true,
        },
        CommandSpec {
            id: FREQ_SEP,
            label: "Frequency Separation…",
            menu: &["Layer"],
            shortcut: None,
            params: r#"{"radius":1..50=8,"createGroup":bool=true}"#,
            enabled: has_raster_layer_rgb,
            run: run_frequency_separation,
            journal: true,
        },
        CommandSpec {
            id: LUM_MASK,
            label: "Luminosity Mask…",
            menu: &["Select"],
            shortcut: None,
            params: r#"{"zone":"highlights|brightHighlights|midtones|shadows|deepShadows"="highlights","feather":0..100=20,"invert":bool=false}"#,
            enabled: has_doc_rgb_or_gray,
            run: run_luminosity_mask,
            journal: true,
        },
        CommandSpec {
            id: AUTO_WB,
            label: "Auto White Balance & Tint…",
            menu: &["Image"],
            shortcut: None,
            params: r#"{"strength":0..100=85,"method":"hybrid|grayWorld|highlightNeutral"="hybrid","protectHighlights":bool=true}"#,
            enabled: has_raster_layer_rgb,
            run: run_auto_white_balance,
            journal: true,
        },
        CommandSpec {
            id: PALETTE_CARD,
            label: "Extract Photo Palette Swatch Card…",
            menu: &["Image"],
            shortcut: None,
            params: r#"{"count":3..10=5,"addLayer":bool=true,"position":"bottom|top|left|right"="bottom","addToSwatches":bool=true}"#,
            enabled: has_doc_rgb_or_gray,
            run: run_extract_palette_card,
            journal: true,
        },
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    fn session_with_gradient_photo() -> Session {
        let mut s = Session::new();
        s.execute("file.new", json!({"width": 32, "height": 24})).unwrap();
        let st = s.active_mut().unwrap();
        let id = st.active_layer.unwrap();
        let doc = std::sync::Arc::make_mut(&mut st.doc);
        let LayerContent::Raster(surf) = &mut doc.layer_mut(id).unwrap().content else { panic!("raster") };
        let mut data = Vec::with_capacity(32 * 24 * 4);
        for y in 0..24 {
            for x in 0..32 {
                data.push((x as f32) / 31.0);
                data.push((y as f32) / 23.0);
                data.push(0.45);
                data.push(1.0);
            }
        }
        surf.write_region(Rect::new(0, 0, 32, 24), &data);
        s
    }

    #[test]
    fn all_15_photography_and_retouching_commands_execute_and_reject_bad_params() {
        let mut s = session_with_gradient_photo();
        for cmd in [
            VIGNETTE,
            SPLIT_TONING,
            FILM_GRAIN,
            BLOOM,
            ORTON,
            CHROMATIC_ABERRATION,
            CLARITY,
            DEHAZE,
            SKIN_SMOOTH,
            DODGE_BURN,
            FILM_EMULATION,
            AUTO_WB,
            LUM_MASK,
            PALETTE_CARD,
            FREQ_SEP,
        ] {
            let res = s.execute(cmd, json!({}));
            assert!(res.is_ok(), "{cmd} failed with default params: {res:?}");
            // Out-of-range or wrong-type params return Err without panicking (Rule 9)
            assert!(s.execute(cmd, json!("not-an-object")).is_err(), "{cmd} must reject non-object params");
        }
        assert!(s.presets.swatches.iter().any(|g| g.name == "Photo Palette"), "palette swatches added");
        assert!(s.active().unwrap().doc.selection.is_some(), "luminosity mask created a selection");
    }
}
