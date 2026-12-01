//! Tools 21–25: Color, Tone & Retouch Region Handle Commands
//! (`greyCardBalance`, `colorSplashPin`, `exposureZone`, `spotZapper`, `horizonLeveler`).

use photocraft_doc::{Document, Layer, LayerContent};
use photocraft_geom::{Rect, Size};
use serde_json::{Value, json};

use super::{
    COLOR_SPLASH_PIN, EXPOSURE_ZONE, GREY_CARD_BALANCE, HORIZON_LEVELER, MAX_PIXELS, SPOT_ZAPPER, bad, bool_param, ensure_object, f_range,
    has_active_layer, has_doc, luma, read_active_canvas_rgba, rect_params, sample_bilinear_rgba, surface_from_rgba, unlock_if_background,
    write_layer_rgba,
};
use crate::commands::CommandSpec;
use crate::{EngineError, Result, Session};

// 21. Grey-Card White Balance Loupe Tool
fn run_grey_card_balance(s: &mut Session, p: &Value) -> Result<Value> {
    ensure_object(GREY_CARD_BALANCE, p)?;
    let strength = f_range(GREY_CARD_BALANCE, p, "strength", 0.0, 100.0, 85.0)? / 100.0;
    let id = crate::commands::layer_param(s, p)?;
    let mut gains_out = [1.0f32; 3];

    s.edit("Grey-Card Balance", |doc: &mut Document, _| {
        let (canvas, fmt, mut rgba) = read_active_canvas_rgba(doc, id)?;
        let (w, h) = (canvas.width() as usize, canvas.height() as usize);
        let cx = f_range(GREY_CARD_BALANCE, p, "cx", -50_000.0, 50_000.0, w as f32 * 0.5)?;
        let cy = f_range(GREY_CARD_BALANCE, p, "cy", -50_000.0, 50_000.0, h as f32 * 0.5)?;
        let rad = f_range(GREY_CARD_BALANCE, p, "radius", 1.0, 5000.0, 16.0)?;

        let x0 = ((cx - rad).floor() as isize).clamp(0, w as isize - 1) as usize;
        let x1 = ((cx + rad).ceil() as isize).clamp(0, w as isize - 1) as usize;
        let y0 = ((cy - rad).floor() as isize).clamp(0, h as isize - 1) as usize;
        let y1 = ((cy + rad).ceil() as isize).clamp(0, h as isize - 1) as usize;

        let mut sum = [0.0f64; 3];
        let mut cnt = 0u64;
        for y in y0..=y1 {
            for x in x0..=x1 {
                if (x as f32 + 0.5 - cx).hypot(y as f32 + 0.5 - cy) <= rad + 0.75 {
                    let px = rgba[y * w + x];
                    if px[3] > 0.05 {
                        sum[0] += f64::from(px[0]);
                        sum[1] += f64::from(px[1]);
                        sum[2] += f64::from(px[2]);
                        cnt += 1;
                    }
                }
            }
        }
        if cnt > 0 {
            let avg = [
                (sum[0] / cnt as f64).max(1e-3) as f32,
                (sum[1] / cnt as f64).max(1e-3) as f32,
                (sum[2] / cnt as f64).max(1e-3) as f32,
            ];
            let tgt = luma(avg).max(1e-3);
            for (g, &a) in gains_out.iter_mut().zip(avg.iter()) {
                let raw = (tgt / a).clamp(0.55, 1.85);
                *g = 1.0 + (raw - 1.0) * strength;
            }
            for px in &mut rgba {
                for (ch, &g) in px.iter_mut().take(3).zip(gains_out.iter()) {
                    *ch = (*ch * g).clamp(0.0, 1.0);
                }
            }
        }
        write_layer_rgba(doc, id, canvas, fmt, &rgba)
    })?;
    Ok(json!({"layer": id.0, "gains": gains_out}))
}

// 22. Color Splash Pin Tool
fn run_color_splash_pin(s: &mut Session, p: &Value) -> Result<Value> {
    ensure_object(COLOR_SPLASH_PIN, p)?;
    let tolerance = f_range(COLOR_SPLASH_PIN, p, "tolerance", 5.0, 100.0, 35.0)? / 100.0;
    let id = crate::commands::layer_param(s, p)?;

    s.edit("Color Splash Pin", |doc: &mut Document, _| {
        let (canvas, fmt, mut rgba) = read_active_canvas_rgba(doc, id)?;
        let (w, h) = (canvas.width() as usize, canvas.height() as usize);
        let cx = f_range(COLOR_SPLASH_PIN, p, "cx", -50_000.0, 50_000.0, w as f32 * 0.5)?;
        let cy = f_range(COLOR_SPLASH_PIN, p, "cy", -50_000.0, 50_000.0, h as f32 * 0.5)?;
        let rad = f_range(COLOR_SPLASH_PIN, p, "radius", 2.0, 20_000.0, (w.min(h) as f32 * 0.35).max(8.0))?;
        let ref_px = sample_bilinear_rgba(&rgba, w, h, cx - 0.5, cy - 0.5);
        let ref_luma = luma([ref_px[0], ref_px[1], ref_px[2]]).max(1e-3);
        let ref_chroma = [ref_px[0] - ref_luma, ref_px[1] - ref_luma, ref_px[2] - ref_luma];

        for y in 0..h {
            let py = y as f32 + 0.5;
            for x in 0..w {
                let px_pos = x as f32 + 0.5;
                let spatial = 1.0 - (((px_pos - cx).hypot(py - cy) - rad) / (rad * 0.5).max(4.0)).clamp(0.0, 1.0);
                let px = &mut rgba[y * w + x];
                let lum = luma([px[0], px[1], px[2]]);
                let dc = ((px[0] - lum - ref_chroma[0]).powi(2)
                    + (px[1] - lum - ref_chroma[1]).powi(2)
                    + (px[2] - lum - ref_chroma[2]).powi(2))
                .sqrt();
                let color_match = (1.0 - (dc / (tolerance * 0.95).max(0.05))).clamp(0.0, 1.0);
                let keep = (color_match * (0.35 + 0.65 * spatial)).clamp(0.0, 1.0);
                let smooth = keep * keep * (3.0 - 2.0 * keep);
                for ch in px.iter_mut().take(3) {
                    *ch = lum + (*ch - lum) * smooth;
                }
            }
        }
        write_layer_rgba(doc, id, canvas, fmt, &rgba)
    })?;
    Ok(json!({"layer": id.0}))
}

// 23. Local Exposure & Vignette Zone Tool
fn run_exposure_zone(s: &mut Session, p: &Value) -> Result<Value> {
    ensure_object(EXPOSURE_ZONE, p)?;
    let exposure = f_range(EXPOSURE_ZONE, p, "exposure", -100.0, 100.0, 35.0)? / 100.0;
    let feather = f_range(EXPOSURE_ZONE, p, "feather", 5.0, 100.0, 55.0)? / 100.0;
    let invert = bool_param(EXPOSURE_ZONE, p, "invert", false)?;
    let id = crate::commands::layer_param(s, p)?;

    s.edit("Exposure Zone", |doc: &mut Document, _| {
        let (canvas, fmt, mut rgba) = read_active_canvas_rgba(doc, id)?;
        let r = rect_params(EXPOSURE_ZONE, p, canvas)?;
        let (w, h) = (canvas.width() as usize, canvas.height() as usize);
        let cx = (r.x0 + r.x1) as f32 * 0.5;
        let cy = (r.y0 + r.y1) as f32 * 0.5;
        let rx = (r.width() as f32 * 0.5).max(2.0);
        let ry = (r.height() as f32 * 0.5).max(2.0);
        let inner = (1.0 - feather * 0.75).clamp(0.05, 0.95);
        let gain = 2.0f32.powf(exposure * 1.5);

        for y in 0..h {
            let ny = ((y as f32 + 0.5) - cy) / ry;
            for x in 0..w {
                let nx = ((x as f32 + 0.5) - cx) / rx;
                let d = nx.hypot(ny);
                let mut t = 1.0 - ((d - inner) / (1.15 - inner).max(0.05)).clamp(0.0, 1.0);
                if invert {
                    t = 1.0 - t;
                }
                let k = t * t * (3.0 - 2.0 * t);
                let px = &mut rgba[y * w + x];
                for ch in px.iter_mut().take(3) {
                    *ch = (*ch * (1.0 + (gain - 1.0) * k)).clamp(0.0, 1.0);
                }
            }
        }
        write_layer_rgba(doc, id, canvas, fmt, &rgba)
    })?;
    Ok(json!({"layer": id.0, "exposure": exposure}))
}

// 24. Spot & Object Zapper Circle Tool
fn run_spot_zapper(s: &mut Session, p: &Value) -> Result<Value> {
    ensure_object(SPOT_ZAPPER, p)?;
    let feather = f_range(SPOT_ZAPPER, p, "feather", 10.0, 100.0, 50.0)? / 100.0;
    let id = crate::commands::layer_param(s, p)?;

    s.edit("Spot Zapper", |doc: &mut Document, _| {
        let (canvas, fmt, src) = read_active_canvas_rgba(doc, id)?;
        let (w, h) = (canvas.width() as usize, canvas.height() as usize);
        let tx = f_range(SPOT_ZAPPER, p, "tx", -50_000.0, 50_000.0, w as f32 * 0.5)?;
        let ty = f_range(SPOT_ZAPPER, p, "ty", -50_000.0, 50_000.0, h as f32 * 0.5)?;
        let sx = f_range(SPOT_ZAPPER, p, "sx", -50_000.0, 50_000.0, (tx + 32.0).min(w as f32 - 2.0))?;
        let sy = f_range(SPOT_ZAPPER, p, "sy", -50_000.0, 50_000.0, ty)?;
        let rad = f_range(SPOT_ZAPPER, p, "radius", 2.0, 2000.0, 16.0)?;

        // Match surround luminance on target perimeter vs source perimeter
        let mut t_lum_sum = 0.0f32;
        let mut s_lum_sum = 0.0f32;
        for i in 0..16 {
            let ang = (i as f32 / 16.0) * std::f32::consts::TAU;
            let tp = sample_bilinear_rgba(&src, w, h, tx + ang.cos() * rad - 0.5, ty + ang.sin() * rad - 0.5);
            let sp = sample_bilinear_rgba(&src, w, h, sx + ang.cos() * rad - 0.5, sy + ang.sin() * rad - 0.5);
            t_lum_sum += luma([tp[0], tp[1], tp[2]]);
            s_lum_sum += luma([sp[0], sp[1], sp[2]]);
        }
        let lum_ratio = if s_lum_sum > 0.02 { (t_lum_sum / s_lum_sum).clamp(0.65, 1.5) } else { 1.0 };

        let mut dst = src.clone();
        let x0 = ((tx - rad - 2.0).floor() as isize).clamp(0, w as isize - 1) as usize;
        let x1 = ((tx + rad + 2.0).ceil() as isize).clamp(0, w as isize - 1) as usize;
        let y0 = ((ty - rad - 2.0).floor() as isize).clamp(0, h as isize - 1) as usize;
        let y1 = ((ty + rad + 2.0).ceil() as isize).clamp(0, h as isize - 1) as usize;
        let inner = rad * (1.0 - feather * 0.75);

        for y in y0..=y1 {
            let py = y as f32 + 0.5;
            for x in x0..=x1 {
                let px = x as f32 + 0.5;
                let d = (px - tx).hypot(py - ty);
                if d <= rad {
                    let t = 1.0 - ((d - inner) / (rad - inner).max(1.0)).clamp(0.0, 1.0);
                    let k = t * t * (3.0 - 2.0 * t);
                    let mut patch = sample_bilinear_rgba(&src, w, h, sx + (px - tx) - 0.5, sy + (py - ty) - 0.5);
                    for c in patch.iter_mut().take(3) {
                        *c = (*c * lum_ratio).clamp(0.0, 1.0);
                    }
                    let slot = &mut dst[y * w + x];
                    for c in 0..4 {
                        slot[c] = slot[c] + (patch[c] - slot[c]) * k;
                    }
                }
            }
        }
        write_layer_rgba(doc, id, canvas, fmt, &dst)
    })?;
    Ok(json!({"layer": id.0}))
}

fn inscribed_crop_dims(w: u32, h: u32, angle_rad: f32) -> (u32, u32) {
    let sa = angle_rad.abs().sin();
    let ca = angle_rad.abs().cos();
    if sa < 1e-4 {
        return (w, h);
    }
    let wf = w as f32;
    let hf = h as f32;
    let scale = (wf / (wf * ca + hf * sa)).min(hf / (wf * sa + hf * ca)).clamp(0.25, 1.0);
    (((wf * scale).floor() as u32).max(4), ((hf * scale).floor() as u32).max(4))
}

// 25. Horizon Leveler Line Tool
fn run_horizon_leveler(s: &mut Session, p: &Value) -> Result<Value> {
    ensure_object(HORIZON_LEVELER, p)?;
    let auto_crop = bool_param(HORIZON_LEVELER, p, "autoCrop", true)?;
    let mut applied_deg = 0.0f32;

    s.edit("Horizon Leveler", |doc: &mut Document, active| {
        let canvas = doc.bounds();
        let (ow, oh) = (canvas.width() as usize, canvas.height() as usize);
        if u64::from(canvas.width()) * u64::from(canvas.height()) > MAX_PIXELS {
            return Err(EngineError::Other("canvas exceeds safety limit".into()));
        }
        let x0 = f_range(HORIZON_LEVELER, p, "x0", -50_000.0, 50_000.0, 0.0)?;
        let y0 = f_range(HORIZON_LEVELER, p, "y0", -50_000.0, 50_000.0, oh as f32 * 0.5)?;
        let x1 = f_range(HORIZON_LEVELER, p, "x1", -50_000.0, 50_000.0, ow as f32)?;
        let y1 = f_range(HORIZON_LEVELER, p, "y1", -50_000.0, 50_000.0, oh as f32 * 0.5)?;
        let dx = x1 - x0;
        let dy = y1 - y0;
        if dx.hypot(dy) < 2.0 {
            return Err(bad(HORIZON_LEVELER, "leveler line must have non-zero length"));
        }
        // Snap closer to horizontal or vertical reference
        let raw_deg = dy.atan2(dx).to_degrees();
        let corr_deg = if dx.abs() >= dy.abs() {
            let mut a = -raw_deg;
            if a > 90.0 {
                a -= 180.0;
            } else if a < -90.0 {
                a += 180.0;
            }
            a.clamp(-45.0, 45.0)
        } else {
            let target = if dy >= 0.0 { 90.0 } else { -90.0 };
            (target - raw_deg).clamp(-45.0, 45.0)
        };
        applied_deg = corr_deg;
        let rad = (-corr_deg).to_radians();
        let (cos_a, sin_a) = (rad.cos(), rad.sin());

        let (nw, nh) = if auto_crop {
            inscribed_crop_dims(doc.size.width, doc.size.height, corr_deg.to_radians())
        } else {
            (doc.size.width, doc.size.height)
        };
        let (dw, dh) = (nw as usize, nh as usize);
        let ocx = ow as f32 * 0.5;
        let ocy = oh as f32 * 0.5;
        let dcx = dw as f32 * 0.5;
        let dcy = dh as f32 * 0.5;

        let flat = photocraft_compose::flatten_to_surface(doc, doc.pixel_format(), None);
        let mut src = vec![[0.0f32; 4]; ow * oh];
        flat.read_rgba_into(canvas, &mut src);

        let mut dst = vec![[0.0f32; 4]; dw * dh];
        for y in 0..dh {
            let py = (y as f32 + 0.5) - dcy;
            for x in 0..dw {
                let px = (x as f32 + 0.5) - dcx;
                let sx = ocx + px * cos_a - py * sin_a - 0.5;
                let sy = ocy + px * sin_a + py * cos_a - 0.5;
                dst[y * dw + x] = sample_bilinear_rgba(&src, ow, oh, sx, sy);
            }
        }
        doc.size = Size::new(nw, nh);
        doc.selection = None;
        let new_bounds = Rect::new(0, 0, nw as i32, nh as i32);
        if let Some(bg_id) = doc.layers.first().map(|l| l.id) {
            unlock_if_background(doc, bg_id);
        }
        let surf = surface_from_rgba(doc.pixel_format(), new_bounds, &dst);
        let layer = Layer::new("Straightened Image", LayerContent::Raster(surf));
        let lid = layer.id;
        doc.layers = vec![layer];
        *active = Some(lid);
        Ok(())
    })?;
    Ok(json!({"angle": applied_deg}))
}

pub(super) fn specs() -> Vec<CommandSpec> {
    vec![
        CommandSpec {
            id: GREY_CARD_BALANCE,
            label: "Grey-Card Balance",
            menu: &[],
            shortcut: None,
            params: r##"{"cx":f32,"cy":f32,"radius":1..5000=16,"strength":0..100=85}"##,
            enabled: has_active_layer,
            run: run_grey_card_balance,
            journal: true,
        },
        CommandSpec {
            id: COLOR_SPLASH_PIN,
            label: "Color Splash Pin",
            menu: &[],
            shortcut: None,
            params: r##"{"cx":f32,"cy":f32,"radius":2..20000=120,"tolerance":5..100=35}"##,
            enabled: has_active_layer,
            run: run_color_splash_pin,
            journal: true,
        },
        CommandSpec {
            id: EXPOSURE_ZONE,
            label: "Exposure Zone",
            menu: &[],
            shortcut: None,
            params: r##"{"x0":i32,"y0":i32,"x1":i32,"y1":i32,"exposure":-100..100=35,"feather":5..100=55,"invert":bool=false}"##,
            enabled: has_active_layer,
            run: run_exposure_zone,
            journal: true,
        },
        CommandSpec {
            id: SPOT_ZAPPER,
            label: "Spot Zapper",
            menu: &[],
            shortcut: None,
            params: r##"{"tx":f32,"ty":f32,"sx":f32,"sy":f32,"radius":2..2000=16,"feather":10..100=50}"##,
            enabled: has_active_layer,
            run: run_spot_zapper,
            journal: true,
        },
        CommandSpec {
            id: HORIZON_LEVELER,
            label: "Horizon Leveler",
            menu: &[],
            shortcut: None,
            params: r##"{"x0":f32,"y0":f32,"x1":f32,"y1":f32,"autoCrop":bool=true}"##,
            enabled: has_doc,
            run: run_horizon_leveler,
            journal: true,
        },
    ]
}
