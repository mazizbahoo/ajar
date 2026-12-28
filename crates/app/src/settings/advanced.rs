//! Settings › Permissions and About.

use super::{Line, Page};
use crate::Core;
use ajar_core::brand;
use ajar_core::launcher::entry::Icon;
use ajar_core::launcher::tint::IconTint;
use ajar_core::settings::SettingsTab;
use ajar_core::tr;
use serde_json::json;

/// What Windows allows, as it was when last looked at.
#[derive(Debug, Clone, Default, PartialEq)]
pub(crate) struct Access {
    pub administrator: bool,
    pub microphone: bool,
    pub camera: bool,
}

impl Page<'_> {
    pub(super) fn permissions(&mut self) {
        let a = self.c.settings.access.clone().unwrap_or_default();
        let limited = tr!("%@ can’t type into or move apps that run as administrator.", brand::NAME);
        let full = tr!("Allows pasting and window management in every app.");
        let access = Line::new("App Control").icon(Icon::tile("accessibility.fill", SettingsTab::Permissions.tint())).with("lead", true);
        let access = if a.administrator {
            access.sub(full).with("wrap", true).status(tr!("Granted"), "success")
        } else {
            access.sub(limited).with("wrap", true).status(tr!("Limited"), "warning")
        };
        self.group("App Control").line(access);
        let devices = [
            ("Microphone", "mic.fill", SettingsTab::Dictation.tint(), tr!("Allows dictating text."), a.microphone, "microphone"),
            ("Camera", "camera.fill", IconTint::Gray, tr!("Allows the camera command to show your camera."), a.camera, "webcam"),
        ];
        for (name, symbol, tint, detail, granted, page) in devices {
            let (status, tone) = if granted { (tr!("Granted"), "success") } else { (tr!("Not granted"), "warning") };
            let line = Line::new(name).icon(Icon::tile(symbol, tint)).with("lead", true).sub(detail).status(status, tone);
            self.group(name).line(line.button(tr!("Open…"), move |c| c.open_target(format!("ms-settings:privacy-{page}"))));
        }
    }

    pub(super) fn about(&mut self) {
        let hero = json!({
            "name": brand::NAME, "version": tr!("Version %@", self.c.version),
            "text": tr!("A native Windows launcher built for productivity. Fast, lightweight, and open source."),
        });
        self.untitled("About").line(Line::item("hero", "").with("kind", "hero").with("hero", hero));
        let update = Line::new("Check for Updates")
            .icon(Icon::tile("arrow.down.circle.fill", IconTint::Blue))
            .with("lead", true)
            .sub(self.c.update_status());
        let update = if self.c.is_checking_for_updates() { update.button_off(tr!("Check Now")) } else { update.button(tr!("Check Now"), Core::check_for_updates) };
        self.untitled("About").line(update);
        let short = |url: &str| url.trim_start_matches("https://").to_owned();
        let original = format!("{}/blob/main/NOTICE.md", brand::REPOSITORY);
        let licence = format!("{}/blob/main/LICENSE", brand::REPOSITORY);
        self.group("Links")
            .line(Line::item("source", tr!("Source Code")).icon(Icon::symbol("chevron.left.forwardslash.chevron.right")).link(short(brand::REPOSITORY), brand::REPOSITORY))
            .line(Line::item("issues", tr!("Report a Problem")).icon(Icon::symbol("ladybug")).link(short(&format!("{}/issues", brand::REPOSITORY)), &format!("{}/issues", brand::REPOSITORY)))
            .line(Line::item("licence", tr!("Licence")).icon(Icon::symbol("doc.text")).link("AGPL-3.0-or-later".into(), &licence))
            .line(Line::item("original", tr!("Based on Tinycast")).icon(Icon::symbol("heart")).link("NOTICE.md".into(), &original))
            .footer(tr!("%@ is an unofficial port of Tinycast to Windows, changed in 2026. It is not made or endorsed by the people behind Tinycast.", brand::NAME));
        self.untitled("credit").line(Line::note(format!("{} · {}", brand::COPYRIGHT.replace("Copyright (C)", "©"), tr!("Released under AGPL-3.0"))).with("middle", true));
    }
}

impl Core {
    pub(super) fn look_at_access(&mut self) {
        self.background(
            |p| Access { administrator: p.is_administrator(), microphone: p.allows_device("microphone"), camera: p.allows_device("webcam") },
            |c, now| c.settings.access = Some(now),
        );
    }
    pub(super) fn open_target(&mut self, target: String) {
        self.act(move |p| p.open(&target));
    }
}
impl Line {
    /// Opens an address, which stands at the end of the line.
    fn link(self, text: String, to: &str) -> Self {
        let to = to.to_owned();
        self.control(json!({ "k": "link", "text": text }), move |c, _| c.open_target(to.clone()))
    }
}
