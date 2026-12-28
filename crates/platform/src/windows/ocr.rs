//! Words in pictures and PDFs, read by Windows itself on this computer.

use ajar_core::tr;
use crate::{Error, Result};
use windows::core::HSTRING;
use windows::Data::Pdf::{PdfDocument, PdfPageRenderOptions};
use windows::Graphics::Imaging::*;
use windows::Media::Ocr::OcrEngine;
use windows::Storage::Streams::{IRandomAccessStream, InMemoryRandomAccessStream};
use windows::Storage::{FileAccessMode, StorageFile};

const MAX_FILE: u64 = 32_000_000;
const MAX_TEXT: usize = 32_000;
const MAX_PAGES: u32 = 64;
const MAX_SIDE: f64 = 4096.0;
const MAX_PIXELS: f64 = 2048.0 * 2048.0;

pub fn read(path: &str, is_pdf: bool) -> Result<String> {
    // A deleted file is final, while an unreadable one may be allowed later.
    let Ok(meta) = std::fs::metadata(path) else {
        return Ok(String::new());
    };
    if !meta.is_file() || meta.len() > MAX_FILE {
        return Ok(String::new());
    }
    let text = if is_pdf { pdf(path) } else { picture(path) };
    text.map_err(|e| Error(tr!("The text could not be read (%@).", format!("{:#010x}", e.code().0))))
}

fn picture(path: &str) -> windows::core::Result<String> {
    let file = StorageFile::GetFileFromPathAsync(&HSTRING::from(path))?.join()?;
    let mut text = String::new();
    add(&mut text, &words(&file.OpenAsync(FileAccessMode::Read)?.join()?)?);
    Ok(text)
}
/// Every page is drawn and read: Windows offers no way to a PDF's own text.
fn pdf(path: &str) -> windows::core::Result<String> {
    let file = StorageFile::GetFileFromPathAsync(&HSTRING::from(path))?.join()?;
    let document = PdfDocument::LoadFromFileAsync(&file)?.join()?;
    let mut text = String::new();
    for i in 0..document.PageCount()?.min(MAX_PAGES) {
        let page = document.GetPage(i)?;
        let size = page.Size()?;
        let scale = fit(size.Width as f64, size.Height as f64, 2.0);
        let options = PdfPageRenderOptions::new()?;
        options.SetDestinationWidth((size.Width as f64 * scale).max(1.0) as u32)?;
        options.SetDestinationHeight((size.Height as f64 * scale).max(1.0) as u32)?;
        let stream = InMemoryRandomAccessStream::new()?;
        page.RenderWithOptionsToStreamAsync(&stream, &options)?.join()?;
        add(&mut text, &words(&windows::core::Interface::cast(&stream)?)?);
        if text.len() >= MAX_TEXT - 4 {
            break;
        }
    }
    Ok(text)
}

fn fit(w: f64, h: f64, most: f64) -> f64 {
    most.min(MAX_SIDE / w.max(h).max(1.0)).min((MAX_PIXELS / (w * h).max(1.0)).sqrt())
}
fn add(text: &mut String, more: &str) {
    if !text.is_empty() && !more.is_empty() {
        text.push('\n');
    }
    for c in more.chars() {
        if text.len() + c.len_utf8() > MAX_TEXT {
            break;
        }
        text.push(c);
    }
}

fn words(stream: &IRandomAccessStream) -> windows::core::Result<String> {
    let decoder = BitmapDecoder::CreateAsync(stream)?.join()?;
    let (w, h) = (decoder.PixelWidth()?, decoder.PixelHeight()?);
    let scale = fit(w as f64, h as f64, 1.0);
    let transform = BitmapTransform::new()?;
    transform.SetScaledWidth(((w as f64 * scale) as u32).max(1))?;
    transform.SetScaledHeight(((h as f64 * scale) as u32).max(1))?;
    transform.SetInterpolationMode(BitmapInterpolationMode::Fant)?;
    let bitmap = decoder
        .GetSoftwareBitmapTransformedAsync(
            BitmapPixelFormat::Bgra8,
            BitmapAlphaMode::Premultiplied,
            &transform,
            ExifOrientationMode::RespectExifOrientation,
            ColorManagementMode::DoNotColorManage,
        )?
        .join()?;
    let engine = OcrEngine::TryCreateFromUserProfileLanguages()?;
    let language = engine.RecognizerLanguage()?.LanguageTag()?.to_string();
    // The engine calls every character of these a word.
    let joined = language.starts_with("zh") || language.starts_with("ja");
    let mut lines = vec![];
    for line in engine.RecognizeAsync(&bitmap)?.join()?.Lines()? {
        let mut words = vec![];
        for word in line.Words()? {
            words.push(word.Text()?.to_string());
        }
        lines.push(words.join(if joined { "" } else { " " }));
    }
    Ok(lines.join("\n"))
}
