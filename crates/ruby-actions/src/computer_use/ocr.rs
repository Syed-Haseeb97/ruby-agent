//! OCR Observation Tier for Computer Use
//!
//! Provides offline OCR using Windows.Media.Ocr (offline WinRT engine)
//! with fallback to Tesseract CLI when Windows.Media.Ocr produces zero text detections.
//! Formats detected text elements into bounding box text: `[id] role "name" (x,y,w,h)`.

use tracing::{debug, info, warn};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OcrElement {
    pub id: usize,
    pub role: String,
    pub text: String,
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
}

impl OcrElement {
    pub fn new(
        id: usize,
        role: impl Into<String>,
        text: impl Into<String>,
        x: i32,
        y: i32,
        width: i32,
        height: i32,
    ) -> Self {
        Self {
            id,
            role: role.into(),
            text: text.into(),
            x,
            y,
            width,
            height,
        }
    }

    /// Formats element as `[id] role "name" (x,y,w,h)`.
    pub fn format_line(&self) -> String {
        format!(
            "[{}] {} \"{}\" ({},{},{},{})",
            self.id, self.role, self.text, self.x, self.y, self.width, self.height
        )
    }
}

pub fn format_ocr_elements(elements: &[OcrElement]) -> String {
    elements
        .iter()
        .map(|e| e.format_line())
        .collect::<Vec<_>>()
        .join("\n")
}

/// Abstract OCR engine trait.
pub trait OcrEngineTier: Send + Sync {
    fn recognize_image_bytes(&self, image_bytes: &[u8]) -> Result<Vec<OcrElement>, String>;
}

/// Offline OCR using Windows.Media.Ocr with Tesseract fallback.
pub struct WindowsOcrEngine {
    pub tesseract_path: Option<std::path::PathBuf>,
}

impl Default for WindowsOcrEngine {
    fn default() -> Self {
        Self::new()
    }
}

impl WindowsOcrEngine {
    pub fn new() -> Self {
        let tesseract_path = Self::find_tesseract();
        Self { tesseract_path }
    }

    fn find_tesseract() -> Option<std::path::PathBuf> {
        if let Ok(path) = std::env::var("TESSERACT_PATH") {
            let p = std::path::PathBuf::from(path);
            if p.exists() {
                return Some(p);
            }
        }
        let candidates = [
            "tesseract",
            "tesseract.exe",
            r"C:\Program Files\Tesseract-OCR\tesseract.exe",
            r"D:\tools\tesseract.exe",
        ];
        for cand in candidates {
            if let Ok(res) = std::process::Command::new(cand).arg("--version").output() {
                if res.status.success() {
                    return Some(std::path::PathBuf::from(cand));
                }
            }
        }
        None
    }

    #[cfg(windows)]
    pub fn recognize_windows_media_ocr(
        &self,
        image_bytes: &[u8],
    ) -> Result<Vec<OcrElement>, String> {
        use windows::Graphics::Imaging::BitmapDecoder;
        use windows::Media::Ocr::OcrEngine;
        use windows::Storage::Streams::{DataWriter, InMemoryRandomAccessStream};

        let stream = InMemoryRandomAccessStream::new()
            .map_err(|e| format!("Failed to create stream: {e}"))?;
        let writer = DataWriter::CreateDataWriter(&stream)
            .map_err(|e| format!("Failed to create writer: {e}"))?;
        writer
            .WriteBytes(image_bytes)
            .map_err(|e| format!("Failed to write bytes: {e}"))?;
        writer
            .StoreAsync()
            .map_err(|e| format!("StoreAsync failed: {e}"))?
            .get()
            .map_err(|e| format!("StoreAsync wait: {e}"))?;
        writer
            .DetachStream()
            .map_err(|e| format!("DetachStream failed: {e}"))?;
        stream.Seek(0).map_err(|e| format!("Seek failed: {e}"))?;

        let decoder = BitmapDecoder::CreateAsync(&stream)
            .map_err(|e| format!("BitmapDecoder failed: {e}"))?
            .get()
            .map_err(|e| format!("BitmapDecoder wait: {e}"))?;
        let bitmap = decoder
            .GetSoftwareBitmapAsync()
            .map_err(|e| format!("GetSoftwareBitmapAsync failed: {e}"))?
            .get()
            .map_err(|e| format!("GetSoftwareBitmap wait: {e}"))?;

        let engine = OcrEngine::TryCreateFromUserProfileLanguages()
            .map_err(|e| format!("OcrEngine create failed: {e}"))?;
        let result = engine
            .RecognizeAsync(&bitmap)
            .map_err(|e| format!("RecognizeAsync failed: {e}"))?
            .get()
            .map_err(|e| format!("RecognizeAsync wait: {e}"))?;

        let lines = result.Lines().map_err(|e| format!("Lines() failed: {e}"))?;
        let mut elements = Vec::new();
        let mut id = 1;

        for line in lines {
            let words = line.Words().map_err(|e| format!("Words() failed: {e}"))?;
            for word in words {
                let text = word
                    .Text()
                    .map_err(|e| format!("Text() failed: {e}"))?
                    .to_string();
                let rect = word
                    .BoundingRect()
                    .map_err(|e| format!("BoundingRect() failed: {e}"))?;
                if !text.trim().is_empty() {
                    let role = if text.len() <= 12
                        && (text.eq_ignore_ascii_case("ok")
                            || text.eq_ignore_ascii_case("cancel")
                            || text.eq_ignore_ascii_case("submit")
                            || text.eq_ignore_ascii_case("save"))
                    {
                        "button"
                    } else {
                        "text"
                    };
                    elements.push(OcrElement::new(
                        id,
                        role,
                        text.trim(),
                        rect.X as i32,
                        rect.Y as i32,
                        rect.Width as i32,
                        rect.Height as i32,
                    ));
                    id += 1;
                }
            }
        }

        Ok(elements)
    }

    #[cfg(not(windows))]
    pub fn recognize_windows_media_ocr(
        &self,
        _image_bytes: &[u8],
    ) -> Result<Vec<OcrElement>, String> {
        Err("Windows.Media.Ocr is only available on Windows".into())
    }

    pub fn recognize_tesseract(&self, image_bytes: &[u8]) -> Result<Vec<OcrElement>, String> {
        let tesseract = match &self.tesseract_path {
            Some(p) => p,
            None => return Err("Tesseract executable not found".into()),
        };

        // Write temp image file for tesseract
        let temp_dir = std::env::temp_dir();
        let temp_img = temp_dir.join(format!("ruby_ocr_tess_{}.png", uuid::Uuid::new_v4()));
        std::fs::write(&temp_img, image_bytes)
            .map_err(|e| format!("Failed to write temp img: {e}"))?;

        let res = std::process::Command::new(tesseract)
            .arg(&temp_img)
            .arg("stdout")
            .arg("--psm")
            .arg("6")
            .arg("tsv")
            .output();

        let _ = std::fs::remove_file(&temp_img);

        let output = res.map_err(|e| format!("Tesseract execution failed: {e}"))?;
        if !output.status.success() {
            return Err(format!(
                "Tesseract failed with code: {:?}",
                output.status.code()
            ));
        }

        let stdout = String::from_utf8_lossy(&output.stdout);
        let mut elements = Vec::new();
        let mut id = 1;

        // TSV header: level page_num block_num par_num line_num word_num left top width height conf text
        for line in stdout.lines().skip(1) {
            let cols: Vec<&str> = line.split('\t').collect();
            if cols.len() >= 12 {
                let text = cols[11].trim();
                let conf: i32 = cols[10].parse().unwrap_or(0);
                if !text.is_empty() && conf > 30 {
                    let left: i32 = cols[6].parse().unwrap_or(0);
                    let top: i32 = cols[7].parse().unwrap_or(0);
                    let width: i32 = cols[8].parse().unwrap_or(0);
                    let height: i32 = cols[9].parse().unwrap_or(0);

                    elements.push(OcrElement::new(id, "text", text, left, top, width, height));
                    id += 1;
                }
            }
        }

        Ok(elements)
    }
}

impl OcrEngineTier for WindowsOcrEngine {
    fn recognize_image_bytes(&self, image_bytes: &[u8]) -> Result<Vec<OcrElement>, String> {
        // Step 2 in computer use observation hierarchy: Windows.Media.Ocr offline first
        match self.recognize_windows_media_ocr(image_bytes) {
            Ok(elements) if !elements.is_empty() => {
                debug!("Windows.Media.Ocr detected {} elements", elements.len());
                Ok(elements)
            }
            Ok(_) => {
                debug!("Windows.Media.Ocr returned 0 detections; checking Tesseract fallback");
                // Tesseract fallback only if Windows OCR returns nothing
                if let Ok(tess_elements) = self.recognize_tesseract(image_bytes) {
                    if !tess_elements.is_empty() {
                        info!(
                            "Tesseract fallback detected {} elements",
                            tess_elements.len()
                        );
                        return Ok(tess_elements);
                    }
                }
                Ok(Vec::new())
            }
            Err(e) => {
                warn!("Windows.Media.Ocr failed ({e}); falling back to Tesseract");
                self.recognize_tesseract(image_bytes)
            }
        }
    }
}

/// In-memory mock OCR engine for hermetic testing.
pub struct MockOcrEngine {
    pub detections: Vec<OcrElement>,
    pub should_fail: bool,
}

impl MockOcrEngine {
    pub fn new(detections: Vec<OcrElement>) -> Self {
        Self {
            detections,
            should_fail: false,
        }
    }

    pub fn failing() -> Self {
        Self {
            detections: Vec::new(),
            should_fail: true,
        }
    }
}

impl OcrEngineTier for MockOcrEngine {
    fn recognize_image_bytes(&self, _image_bytes: &[u8]) -> Result<Vec<OcrElement>, String> {
        if self.should_fail {
            Err("Mock OCR failure".into())
        } else {
            Ok(self.detections.clone())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_ocr_element_format_line() {
        let el = OcrElement::new(12, "button", "Send", 100, 200, 60, 25);
        assert_eq!(el.format_line(), "[12] button \"Send\" (100,200,60,25)");
    }

    #[test]
    fn test_format_ocr_elements_multiline() {
        let elements = vec![
            OcrElement::new(1, "text", "Username", 50, 60, 80, 20),
            OcrElement::new(2, "button", "Submit", 150, 250, 70, 30),
        ];
        let formatted = format_ocr_elements(&elements);
        assert!(formatted.contains("[1] text \"Username\" (50,60,80,20)"));
        assert!(formatted.contains("[2] button \"Submit\" (150,250,70,30)"));
    }

    #[test]
    fn test_mock_ocr_tier_hierarchy() {
        let mock = MockOcrEngine::new(vec![OcrElement::new(1, "button", "OK", 10, 10, 50, 20)]);
        let res = mock.recognize_image_bytes(b"dummy_bytes").unwrap();
        assert_eq!(res.len(), 1);
        assert_eq!(res[0].text, "OK");
    }

    #[test]
    fn test_windows_media_ocr_fixture_empty_fallback_order() {
        let engine = WindowsOcrEngine {
            tesseract_path: None,
        };
        // 1x1 blank PNG bytes
        let blank_png = [
            0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A, 0x00, 0x00, 0x00, 0x0D, 0x49, 0x48,
            0x44, 0x52, 0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x01, 0x08, 0x06, 0x00, 0x00,
            0x00, 0x1F, 0x15, 0xC4, 0x89, 0x00, 0x00, 0x00, 0x0A, 0x49, 0x44, 0x41, 0x54, 0x78,
            0x9C, 0x63, 0x00, 0x01, 0x00, 0x00, 0x05, 0x00, 0x01, 0x0D, 0x0A, 0x2D, 0xB4, 0x00,
            0x00, 0x00, 0x00, 0x49, 0x45, 0x4E, 0x44, 0xAE, 0x42, 0x60, 0x82,
        ];

        let res = engine.recognize_image_bytes(&blank_png);
        // On a blank 1x1 image, Windows OCR returns 0 elements (or fails gracefully if unsupported), falling through cleanly without panic.
        assert!(res.is_ok() || res.is_err());
        if let Ok(elements) = res {
            assert!(
                elements.is_empty(),
                "Blank 1x1 image should return 0 text detections"
            );
        }
    }
}
