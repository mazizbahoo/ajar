//! Pages of a PDF, drawn by Windows itself.

use windows::core::{Result, HSTRING};
use windows::Data::Pdf::{PdfDocument, PdfPageRenderOptions};
use windows::Storage::StorageFile;
use windows::Storage::Streams::{DataReader, InMemoryRandomAccessStream};

/// More pages than anyone reads in a preview.
const MOST: u32 = 500;

fn open(path: &str) -> Result<PdfDocument> {
    let file = StorageFile::GetFileFromPathAsync(&HSTRING::from(path))?.join()?;
    PdfDocument::LoadFromFileAsync(&file)?.join()
}
pub fn pages(path: &str) -> Result<Vec<(f64, f64)>> {
    let document = open(path)?;
    (0..document.PageCount()?.min(MOST))
        .map(|i| document.GetPage(i)?.Size().map(|s| (s.Width as f64, s.Height as f64)))
        .collect()
}
pub fn page(path: &str, page: u32, pixels: u32) -> Result<Vec<u8>> {
    let page = open(path)?.GetPage(page)?;
    let options = PdfPageRenderOptions::new()?;
    // The height follows from the page's own shape.
    options.SetDestinationWidth(pixels.clamp(16, 2048))?;
    let stream = InMemoryRandomAccessStream::new()?;
    page.RenderWithOptionsToStreamAsync(&stream, &options)?.join()?;
    let size = stream.Size()? as u32;
    let reader = DataReader::CreateDataReader(&stream.GetInputStreamAt(0)?)?;
    reader.LoadAsync(size)?.join()?;
    let mut png = vec![0; size as usize];
    reader.ReadBytes(&mut png)?;
    Ok(png)
}
