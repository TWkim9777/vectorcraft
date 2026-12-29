//! 한국어판, Windows: 윈도우에 들어 있는 글자 인식(Windows.Media.Ocr, 한국어)으로 그림 속 글자를 읽는다. 라벨 검수 › 글자
//! 고치기의 '윤곽선 글자 바꾸기'가 고른 윤곽선만 흰 바탕에 검게 그려 넘긴다. 그림도 결과도 이 PC 밖으로 나가지 않는다.
//!
//! 부르는 쪽이 따로 만든 스레드에서 돈다(`vectorcraft_ui_egui::ReadTextFn`): 끝날 때까지 기다린다.

use vectorcraft_ui_egui::{InkPicture, ReadLine, ReadTextError};
use windows::Globalization::Language;
use windows::Graphics::Imaging::{BitmapPixelFormat, SoftwareBitmap};
use windows::Media::Ocr::{OcrEngine, OcrLine};
use windows::Storage::Streams::DataWriter;
use windows::core::{HSTRING, Result};

/// `draw`가 그린 그림(받는 것: 한 변의 최대 픽셀)에서 읽은 줄들.
pub(crate) fn read_text(draw: &dyn Fn(u32) -> Option<InkPicture>) -> std::result::Result<Vec<ReadLine>, ReadTextError> {
    let fail = |e: windows::core::Error| ReadTextError::Failed(e.message());
    let korean = Language::CreateLanguage(&HSTRING::from("ko")).map_err(fail)?;
    if !OcrEngine::IsLanguageSupported(&korean).map_err(fail)? {
        return Err(ReadTextError::NoKorean);
    }
    let engine = OcrEngine::TryCreateFromLanguage(&korean).map_err(|_| ReadTextError::NoKorean)?;
    let max = OcrEngine::MaxImageDimension().map_err(fail)?;
    let Some(picture) = draw(max) else { return Ok(Vec::new()) };
    read(&engine, &picture).map_err(fail)
}

fn read(engine: &OcrEngine, picture: &InkPicture) -> Result<Vec<ReadLine>> {
    let bgra: Vec<u8> = picture.gray.iter().flat_map(|g| [*g, *g, *g, 255]).collect();
    let writer = DataWriter::new()?;
    writer.WriteBytes(&bgra)?;
    let (w, h) = (i32::try_from(picture.width).unwrap_or(i32::MAX), i32::try_from(picture.height).unwrap_or(i32::MAX));
    let bitmap = SoftwareBitmap::CreateCopyFromBuffer(&writer.DetachBuffer()?, BitmapPixelFormat::Bgra8, w, h)?;
    let found = engine.RecognizeAsync(&bitmap)?.join()?;
    found.Lines()?.into_iter().map(|l| line(&l)).collect()
}

/// 한 줄의 글과, 그 낱말들을 둘러싼 상자(픽셀: 왼쪽, 위, 오른쪽, 아래).
fn line(l: &OcrLine) -> Result<ReadLine> {
    let mut rect = [f32::MAX, f32::MAX, f32::MIN, f32::MIN];
    for word in l.Words()? {
        let b = word.BoundingRect()?;
        rect = [rect[0].min(b.X), rect[1].min(b.Y), rect[2].max(b.X + b.Width), rect[3].max(b.Y + b.Height)];
    }
    Ok(ReadLine { text: l.Text()?.to_string_lossy(), rect })
}
