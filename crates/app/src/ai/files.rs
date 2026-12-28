//! Files on their way into a message.

use super::chats::Surface;
use crate::{pictures, Core};
use ajar_core::ai::attachments::{self, Kind};
use ajar_core::ai::live::{Attachment, Payload, Refusal};
use ajar_core::ai::{Document, Image, MAX_ATTACHED_BYTES, MAX_INLINED_TEXT_BYTES};
use ajar_core::clipboard::capture::ImageData;
use ajar_core::tr;
use ajar_platform::ChooseFiles;
use std::path::Path;

/// The longest edge a provider looks at anyway.
const MAX_EDGE: u32 = 1_568;
const PREVIEW: u32 = 40;

fn name_of(file: &str) -> String {
    Path::new(file).file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default()
}
fn unsupported(file: &str) -> Refusal {
    Refusal::Unsupported(Path::new(file).extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default())
}
fn image(bytes: &[u8], name: &str) -> Option<Attachment> {
    let (png, small) = (pictures::bounded(bytes, MAX_EDGE)?, pictures::bounded(bytes, PREVIEW)?);
    let payload = Payload::Image(Image { data: png, mime: "image/png".into() });
    let preview = ajar_core::ai::data_url("image/png", &small);
    Some(Attachment { preview: Some(preview), ..Attachment::new(payload, name) })
}
/// Measured before it is read, so an enormous table never fills the memory.
fn read(file: &str) -> Result<Attachment, Refusal> {
    let name = name_of(file);
    let kind = attachments::kind(&name).ok_or_else(|| unsupported(file))?;
    let size = std::fs::metadata(file).map_err(|_| Refusal::Unreadable)?.len() as usize;
    match kind {
        Kind::Text if size > MAX_INLINED_TEXT_BYTES => return Err(Refusal::TextTooLong),
        _ if size > MAX_ATTACHED_BYTES => return Err(Refusal::Size),
        _ => {}
    }
    let data = std::fs::read(file).map_err(|_| Refusal::Unreadable)?;
    if kind == Kind::Image {
        return image(&data, &name).ok_or(Refusal::Unreadable);
    }
    if kind == Kind::Text && std::str::from_utf8(&data).is_err() {
        return Err(Refusal::Undecodable);
    }
    let document = Document { data, mime: attachments::mime(&name).into(), name: name.clone() };
    Ok(Attachment::new(Payload::Document(document), &name))
}

impl Core {
    /// The first thing the chat's model can't take, so a paste explains itself.
    fn unattachable(&self, surface: Surface, files: &[String]) -> Option<Refusal> {
        let can = self.ai.capabilities(self.ai.model(self.ai.chat(surface)).as_ref());
        files.iter().find_map(|file| match attachments::kind(&name_of(file)) {
            None => Some(unsupported(file)),
            Some(Kind::Image) if !can.images => Some(Refusal::Images),
            Some(Kind::Pdf) if !can.documents => Some(Refusal::Documents),
            _ => None,
        })
    }
    fn refuse(&self, why: &Refusal) {
        self.hud("neutral", &why.to_string());
    }
    /// A drop, the picker or a paste of files.
    pub(crate) fn attach_files(&mut self, surface: Surface, files: Vec<String>) {
        if files.is_empty() {
            return;
        }
        if let Some(why) = self.unattachable(surface, &files) {
            return self.refuse(&why);
        }
        self.stage(surface, move || files.iter().map(|f| read(f)).collect());
    }
    fn stage(&mut self, surface: Surface, read: impl FnOnce() -> Vec<Result<Attachment, Refusal>> + Send + 'static) {
        let (key, turn) = (self.ai.key(surface), self.ai.chat(surface).staging);
        self.background(
            move |_| read(),
            move |c, all| {
                let Some(live) = c.ai.chats.get_mut(key).filter(|l| l.staging == turn) else {
                    return c.hud("neutral", &tr!("That file was still loading and did not make it into the chat."));
                };
                // Stops at the first refusal, so a mixed paste says which file it could not take.
                for one in all {
                    if let Err(why) = one.and_then(|a| live.attach(a)) {
                        return c.refuse(&why);
                    }
                }
            },
        );
    }
    /// Ctrl V with files or a picture. The text of a copy is the field's own to paste.
    pub(crate) fn paste_into_chat(&mut self, surface: Surface) {
        self.background(
            |p| p.read_clipboard(),
            move |c, copy| {
                let Some(copy) = copy else { return };
                if !copy.files.is_empty() {
                    c.attach_files(surface, copy.files);
                } else if let Some(picture) = copy.image.filter(|_| copy.text.is_none()) {
                    c.attach_picture(surface, picture);
                }
            },
        );
    }
    fn attach_picture(&mut self, surface: Surface, picture: ImageData) {
        if !self.ai.capabilities(self.ai.model(self.ai.chat(surface)).as_ref()).images {
            return self.refuse(&Refusal::Images);
        }
        self.stage(surface, move || {
            let staged = pictures::to_png(picture).and_then(|png| image(&png, &tr!("Image")));
            vec![staged.ok_or(Refusal::Size)]
        });
    }
    /// A file pasted at the launcher belongs in a chat, never in a search for its name.
    pub(crate) fn paste_files_from_launcher(&mut self) {
        if !self.ai_is_on() {
            return;
        }
        self.background(
            |p| p.read_clipboard().map(|c| c.files).unwrap_or_default(),
            |c, files| {
                if !files.is_empty() && c.ai_is_on() {
                    c.open_quick_ai(None);
                    c.attach_files(Surface::Quick, files);
                }
            },
        );
    }
    pub(crate) fn choose_attachments(&mut self, surface: Surface) {
        let how = ChooseFiles {
            title: tr!("Choose images, PDFs or text files to send with your next message."),
            button: tr!("Attach"),
            extensions: attachments::extensions(),
        };
        self.background(
            move |p| p.choose_files(&how),
            move |c, files| c.attach_files(surface, files),
        );
    }
    pub(crate) fn remove_attachment(&mut self, surface: Surface, id: uuid::Uuid) {
        self.ai.chat_mut(surface).staged.retain(|a| a.id != id);
    }
    /// True when there was one to take.
    pub(crate) fn remove_last_attachment(&mut self, surface: Surface) -> bool {
        self.ai.chat_mut(surface).staged.pop().is_some()
    }
}
