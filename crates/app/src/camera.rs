//! One camera, two surfaces: Open Camera, and the look at oneself before a meeting.
//!
//! The window's page holds the camera, and only while it is up. Nothing here runs before someone asks for it.

use crate::{calculator, Core};
use ajar_core::calendar::{self, Event};
use ajar_core::tr;
use ajar_platform::Clip;
use serde_json::{json, Value};

/// Past this it is no photo of ours: a camera's largest frame stays far below it.
const MOST: usize = 96 << 20;

pub(crate) struct Camera {
    open: Option<Surface>,
    /// Kept until the app quits, as the camera last switched to is.
    mirrored: bool,
    device: Option<String>,
    told: Value,
}
impl Default for Camera {
    fn default() -> Self {
        Self { open: None, mirrored: true, device: None, told: Value::Null }
    }
}
struct Surface {
    /// None for Open Camera itself.
    meeting: Option<Event>,
    /// Whether Windows lets apps see the camera; unknown until it answered.
    is_allowed: Option<bool>,
    /// A second press of the hotkey brings the window back to the front.
    raised: u64,
}

impl Core {
    pub(crate) fn open_camera(&mut self) {
        self.hide_palette(false);
        self.raise_camera(None);
    }
    /// The look at oneself doubles as the question whether to join.
    pub(crate) fn preview_camera(&mut self, meeting: Event) {
        self.raise_camera(Some(meeting));
    }
    fn raise_camera(&mut self, meeting: Option<Event>) {
        // A meeting takes the place of Open Camera; anything else brings what is up to the front.
        if let Some(open) = self.camera.open.as_mut().filter(|s| s.meeting.is_some() || meeting.is_none()) {
            open.raised += 1;
            return;
        }
        self.camera.open = Some(Surface { meeting, is_allowed: None, raised: 0 });
        self.background(
            |p| p.allows_device("webcam"),
            |c, allowed| {
                if let Some(open) = &mut c.camera.open {
                    open.is_allowed = Some(allowed);
                }
            },
        );
    }
    pub(crate) fn sync_camera(&mut self) {
        let view = self.camera.open.as_ref().filter(|s| s.is_allowed.is_some()).map_or(Value::Null, |s| {
            let meeting = s.meeting.as_ref().map(|e| json!({ "title": e.title, "countdown": calendar::countdown(e.start, calculator::instant(self.now())) }));
            // The countdown is the one it opened with.
            let meeting = meeting.map(|m| if self.camera.told["meeting"].is_null() { m } else { self.camera.told["meeting"].clone() });
            json!({ "meeting": meeting, "isAllowed": s.is_allowed, "raised": s.raised, "mirrored": self.camera.mirrored, "device": self.camera.device })
        });
        if view != self.camera.told {
            self.cx.host.emit("camera", "camera", view.clone());
            self.camera.told = view;
        }
    }
    pub(crate) fn camera_intent(&mut self, command: &str, args: &Value) -> Option<Value> {
        match command {
            "close" => drop(self.camera.open.take()),
            "mirror" => self.camera.mirrored = args["on"].as_bool()?,
            "device" => self.camera.device = Some(args["id"].as_str()?.into()),
            "join" => {
                if let Some(e) = self.camera.open.take_if(|s| s.meeting.is_some()).and_then(|s| s.meeting) {
                    self.open_meeting(e);
                }
            }
            // The window goes with the shot, and with it the camera's light.
            "photo" => {
                self.camera.open.take_if(|s| s.meeting.is_none())?;
                let photo = args["png"].as_str().filter(|p| p.len() < MOST).map(str::to_owned);
                self.background(
                    move |p| {
                        let png = ajar_core::ai::from_base64(&photo?)?;
                        let dib = crate::pictures::to_dib(&png)?;
                        p.write_clipboard(&Clip::Image { png, dib }, false).ok()
                    },
                    |c, done| match done {
                        Some(_) => c.hud("success", &tr!("Photo copied")),
                        None => c.hud("danger", &tr!("Couldn't take the photo")),
                    },
                );
            }
            _ => return None,
        }
        Some(Value::Null)
    }
}
