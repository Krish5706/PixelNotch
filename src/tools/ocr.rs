//! Local-only OCR using `Windows.Media.Ocr` on a captured area, deleting any
//! temporary capture afterwards.

use std::path::Path;

use windows::Graphics::Imaging::{BitmapDecoder, BitmapPixelFormat};
use windows::Media::Ocr::OcrEngine;
use windows::Storage::Streams::{DataWriter, InMemoryRandomAccessStream};

use super::News;
use crate::events::{AppEvent, EventSender};

/// Runs local Windows OCR on PNG bytes (`png`), returning recognized text or an
/// explanation if no OCR language is installed.
pub fn recognize_png(png: &[u8]) -> Result<String, String> {
    let engine = OcrEngine::TryCreateFromUserProfileLanguages().map_err(|_| {
        "No Windows OCR language pack is installed. Add a language in Windows Settings → Time & language → Language & region.".to_string()
    })?;
    let stream = InMemoryRandomAccessStream::new().map_err(|e| e.to_string())?;
    let writer = DataWriter::CreateDataWriter(&stream).map_err(|e| e.to_string())?;
    writer.WriteBytes(png).map_err(|e| e.to_string())?;
    writer.StoreAsync().map_err(|e| e.to_string())?.join().map_err(|e| e.to_string())?;
    writer.FlushAsync().map_err(|e| e.to_string())?.join().map_err(|e| e.to_string())?;
    stream.Seek(0).map_err(|e| e.to_string())?;

    let decoder = BitmapDecoder::CreateAsync(&stream).map_err(|e| e.to_string())?.join().map_err(|e| e.to_string())?;
    let bmp = decoder
        .GetSoftwareBitmapTransformedAsync(
            BitmapPixelFormat::Bgra8,
            windows::Graphics::Imaging::BitmapAlphaMode::Premultiplied,
            &windows::Graphics::Imaging::BitmapTransform::new().map_err(|e| e.to_string())?,
            windows::Graphics::Imaging::ExifOrientationMode::IgnoreExifOrientation,
            windows::Graphics::Imaging::ColorManagementMode::DoNotColorManage,
        )
        .map_err(|e| e.to_string())?
        .join()
        .map_err(|e| e.to_string())?;

    let res = engine.RecognizeAsync(&bmp).map_err(|e| e.to_string())?.join().map_err(|e| e.to_string())?;
    let text = res.Text().map_err(|e| e.to_string())?.to_string_lossy();
    let trimmed = text.trim().to_string();
    if trimmed.is_empty() {
        Err("No text detected in the selected area.".into())
    } else {
        Ok(trimmed)
    }
}

/// Runs OCR on a temporary capture file on a background thread, then deletes the file.
pub fn recognize_file_and_delete(path: std::path::PathBuf, tx: EventSender) {
    let _ = std::thread::Builder::new().name("ocr".into()).spawn(move || {
        let result = std::fs::read(&path)
            .map_err(|e| e.to_string())
            .and_then(|bytes| recognize_png(&bytes));
        let _ = std::fs::remove_file(&path);
        tx.send(AppEvent::Tool(News::Ocr(result)));
    });
}

/// Helper used by tests to ensure temporary files are deleted.
pub fn cleanup_temp(path: &Path) {
    let _ = std::fs::remove_file(path);
}
