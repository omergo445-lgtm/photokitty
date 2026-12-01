//! Options Bar controls for all 30 interactive PhotoKitty canvas handle tools.

use egui::{DragValue, RichText};

use super::{commit_current, ensure_seeded};
use crate::PhotocraftApp;
use crate::state::Tool;
use crate::theme::Tokens;

fn mode_choices(tool: Tool) -> Option<&'static [&'static str]> {
    match tool {
        Tool::MirrorAxis => Some(&["Symmetry", "Flip"]),
        Tool::StepRepeat => Some(&["On Layer", "New Layer"]),
        Tool::CornerRounder => Some(&["Rounded", "Squircle", "Chamfer"]),
        Tool::SocialAspectFrame => Some(&["Blur Pad", "Hard Crop"]),
        Tool::HalftoneBox => Some(&["Dots", "Lines"]),
        _ => None,
    }
}

fn draw_strength_and_radius(app: &mut PhotocraftApp, ui: &mut egui::Ui, tool: Tool, t: &Tokens) {
    let pk = &mut app.ui.pk_tools;
    match tool {
        Tool::SkewShear => {
            ui.label(RichText::new("Shear X:").size(11.5).color(t.text_faint));
            ui.add(DragValue::new(&mut pk.strength).range(-70.0..=70.0).speed(0.5).suffix("°"));
            ui.checkbox(&mut pk.invert, "Shear Y:");
            if pk.invert {
                ui.add(DragValue::new(&mut pk.radius_or_blur).range(-70.0..=70.0).speed(0.5).suffix("°"));
            }
        }
        Tool::StepRepeat => {
            ui.label(RichText::new("Copies:").size(11.5).color(t.text_faint));
            ui.add(DragValue::new(&mut pk.count).range(1..=24));
            ui.checkbox(&mut pk.invert, "Fade");
        }
        Tool::SunburstGlow => {
            ui.label(RichText::new("Intensity:").size(11.5).color(t.text_faint));
            ui.add(DragValue::new(&mut pk.strength).range(0.0..=100.0).suffix("%"));
            ui.label(RichText::new("Rays:").size(11.5).color(t.text_faint));
            ui.add(DragValue::new(&mut pk.count).range(0..=32));
        }
        Tool::SkyGradFilter | Tool::ExposureZone => {
            ui.label(RichText::new("Exposure:").size(11.5).color(t.text_faint));
            ui.add(DragValue::new(&mut pk.strength).range(-100.0..=100.0));
            if tool == Tool::ExposureZone {
                ui.checkbox(&mut pk.invert, "Invert");
            }
        }
        Tool::MagnifierCallout => {
            ui.label(RichText::new("Zoom:").size(11.5).color(t.text_faint));
            ui.add(DragValue::new(&mut pk.strength).range(1.2..=8.0).speed(0.05).suffix("×"));
        }
        Tool::CalloutArrow => {
            ui.label(RichText::new("Thickness:").size(11.5).color(t.text_faint));
            ui.add(DragValue::new(&mut pk.radius_or_blur).range(1.5..=32.0).suffix("px"));
        }
        Tool::StepBadge => {
            ui.label(RichText::new("#").size(11.5).color(t.text_faint));
            ui.add(DragValue::new(&mut pk.step_number).range(1..=99));
            ui.checkbox(&mut pk.auto_increment, "Auto +1");
        }
        Tool::CaptionBanner => {
            ui.label(RichText::new("Text:").size(11.5).color(t.text_faint));
            ui.add(egui::TextEdit::singleline(&mut pk.caption_text).desired_width(150.0));
        }
        Tool::HorizonLeveler => {
            let mut auto_crop = !pk.invert;
            if ui.checkbox(&mut auto_crop, "Auto Crop").changed() {
                pk.invert = !auto_crop;
            }
        }
        _ => {
            ui.label(RichText::new("Strength:").size(11.5).color(t.text_faint));
            ui.add(DragValue::new(&mut pk.strength).range(0.0..=100.0));
            ui.label(RichText::new("Size / Blur:").size(11.5).color(t.text_faint));
            ui.add(DragValue::new(&mut pk.radius_or_blur).range(0.0..=128.0));
        }
    }
}

pub fn options_bar(app: &mut PhotocraftApp, ui: &mut egui::Ui, tool: Tool) -> bool {
    if !tool.is_photokitty_gizmo() {
        return false;
    }
    ensure_seeded(app, tool);
    let t = Tokens::get(ui.ctx());
    ui.spacing_mut().item_spacing.x = 6.0;

    let name = tool.label().trim_end_matches(" Tool");
    ui.label(RichText::new(name).strong().size(11.5).color(crate::photokitty_hud::ACCENT_BLUE));
    crate::widgets::vline(ui, 18.0);

    draw_strength_and_radius(app, ui, tool, &t);

    if let Some(modes) = mode_choices(tool) {
        crate::widgets::vline(ui, 18.0);
        let cur_idx = (app.ui.pk_tools.alt_mode as usize).min(modes.len().saturating_sub(1));
        craft_ui::ComboBox::from_id_salt(("pk-tool-mode", tool.label()))
            .selected_text(modes[cur_idx])
            .width(90.0)
            .show_ui(ui, |ui| {
                for (i, label) in modes.iter().enumerate() {
                    ui.selectable_value(&mut app.ui.pk_tools.alt_mode, i as u8, *label);
                }
            });
    }

    crate::widgets::vline(ui, 18.0);

    if ui.button("Apply Now").on_hover_text("Commit the current handles onto the canvas as 1 undo step").clicked() {
        commit_current(app);
    }
    if ui.button("Reset Handles").on_hover_text("Reset the #31a1f3 gizmo handles to defaults").clicked() {
        app.ui.pk_tools.reset_for(tool);
    }
    true
}
