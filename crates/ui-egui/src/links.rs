//! External URL helper used when opening user-triggered links in the system browser.

use serde_json::{Value, json};

use crate::PhotocraftApp;

/// Help-menu link commands: empty so no third-party ArtCraft/PhotoCraft links appear in Help.
pub const COMMANDS: &[(&str, &str)] = &[];

pub fn url_for(id: &str) -> Option<&'static str> {
    COMMANDS.iter().find(|c| c.0 == id).map(|c| c.1)
}

/// Open `url` in the system browser (a new tab on the web) and note it in the status bar. Prefers
/// the platform `open_url` service (reliable on Windows/macOS/Linux); falls back to `ctx.open_url`.
pub fn open(app: &mut PhotocraftApp, ctx: &egui::Context, url: &str) -> Value {
    let opened = app.services.open_url.as_ref().map(|f| f(url).is_ok()).unwrap_or(false);
    if !opened {
        ctx.open_url(egui::OpenUrl::new_tab(url));
    }
    let template = "Opened {url}";
    app.ui.status = crate::i18n::fmt(tl!(template), &[("url", url)]);
    json!({"url": url})
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn links_open_through_the_platform_service() {
        use std::sync::{Arc, Mutex};
        let opened: Arc<Mutex<Vec<String>>> = Arc::new(Mutex::new(Vec::new()));
        let rec = opened.clone();
        let services = crate::Services {
            open_url: Some(Box::new(move |u: &str| {
                rec.lock().unwrap().push(u.to_string());
                Ok(())
            })),
            ..Default::default()
        };
        let mut app = PhotocraftApp::new(photocraft_engine::Session::new(), services);
        let ctx = egui::Context::default();
        open(&mut app, &ctx, "https://example.com");
        assert_eq!(opened.lock().unwrap().last().map(String::as_str), Some("https://example.com"));
        assert_eq!(app.ui.status, "Opened https://example.com");
    }

    #[test]
    fn help_menu_lists_only_system_info_and_about_photokitty() {
        let app = PhotocraftApp::new(photocraft_engine::Session::new(), Default::default());
        let help: Vec<(String, String)> = crate::menus::menu_items(&app)
            .into_iter()
            .filter(|i| i.path == ["Help"])
            .map(|i| (i.id, i.label))
            .collect();
        assert_eq!(
            help,
            [
                ("help.systemInfo".to_string(), "System Info…".to_string()),
                ("help.about".to_string(), "About PhotoKitty".to_string()),
            ]
        );
        assert!(COMMANDS.is_empty());
    }
}
