//! Text recognition with the recognizer built into Windows. Works offline.

use std::path::Path;

use crate::reports::Word;

#[cfg(not(windows))]
pub fn available() -> bool {
    false
}

/// Whether Windows has a recognizer for any of the user's languages.
#[cfg(windows)]
pub fn available() -> bool {
    windows::Media::Ocr::OcrEngine::TryCreateFromUserProfileLanguages().is_ok()
}

#[cfg(not(windows))]
pub fn words(_: &Path) -> Option<Vec<Word>> {
    None
}

/// None if the picture cannot be read (yet).
#[cfg(windows)]
pub fn words(file: &Path) -> Option<Vec<Word>> {
    read(file).ok()
}

#[cfg(windows)]
fn read(file: &Path) -> windows::core::Result<Vec<Word>> {
    use windows::Graphics::Imaging::{
        BitmapAlphaMode, BitmapDecoder, BitmapPixelFormat, BitmapTransform, ColorManagementMode, ExifOrientationMode,
    };
    use windows::Media::Ocr::OcrEngine;
    use windows::Storage::{FileAccessMode, StorageFile};
    use windows::core::HSTRING;

    let file = StorageFile::GetFileFromPathAsync(&HSTRING::from(file))?.join()?;
    let stream = file.OpenAsync(FileAccessMode::Read)?.join()?;
    let decoder = BitmapDecoder::CreateAsync(&stream)?.join()?;
    let (width, height) = (decoder.PixelWidth()?, decoder.PixelHeight()?);
    // Small print is read much better at twice the size.
    let scale = (OcrEngine::MaxImageDimension()? / width.max(height).max(1)).clamp(1, 2);
    let transform = BitmapTransform::new()?;
    transform.SetScaledWidth(width * scale)?;
    transform.SetScaledHeight(height * scale)?;
    let bitmap = decoder
        .GetSoftwareBitmapTransformedAsync(
            BitmapPixelFormat::Bgra8,
            BitmapAlphaMode::Premultiplied,
            &transform,
            ExifOrientationMode::RespectExifOrientation,
            ColorManagementMode::DoNotColorManage,
        )?
        .join()?;
    let result = OcrEngine::TryCreateFromUserProfileLanguages()?.RecognizeAsync(&bitmap)?.join()?;
    let mut words = Vec::new();
    for line in result.Lines()? {
        for word in line.Words()? {
            let r = word.BoundingRect()?;
            words.push(Word {
                text: word.Text()?.to_string(),
                x: r.X.into(),
                y: r.Y.into(),
                w: r.Width.into(),
                h: r.Height.into(),
            });
        }
    }
    Ok(words)
}
