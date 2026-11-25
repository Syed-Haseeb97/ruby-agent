//! On-Request Screen Awareness (Part 2.4).
//! Order: UI Automation first -> Windows OCR second -> Vision-model screenshot third.
//! Never captures continuously. Enforces Blind toggle (Ctrl+Alt+B) and denylist.
//! Screenshots are kept in memory only unless the user explicitly asks to save one.

use serde::{Deserialize, Serialize};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

use ruby_actions::computer_use::executor::ComputerUseExecutor;
use ruby_actions::computer_use::ocr::OcrEngineTier;
use ruby_actions::computer_use::uia::UiaInspector;
use ruby_platform::os_traits::WindowController;

use crate::selected_text::is_window_denylisted;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AwarenessSource {
    UiAutomation,
    WindowsOcr,
    VisionScreenshot,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ScreenContextObservation {
    pub source: AwarenessSource,
    pub window_title: String,
    pub process_name: String,
    pub text_summary: String,
    #[serde(skip_serializing)]
    pub in_memory_jpeg: Option<Vec<u8>>,
}

#[derive(Clone)]
pub struct ScreenAwarenessGuard {
    /// true = Awareness ON, false = Blind (Awareness OFF)
    awareness_enabled: Arc<AtomicBool>,
}

impl Default for ScreenAwarenessGuard {
    fn default() -> Self {
        Self::new(true)
    }
}

impl ScreenAwarenessGuard {
    pub fn new(initial_enabled: bool) -> Self {
        Self {
            awareness_enabled: Arc::new(AtomicBool::new(initial_enabled)),
        }
    }

    pub fn is_awareness_on(&self) -> bool {
        self.awareness_enabled.load(Ordering::SeqCst)
    }

    pub fn set_awareness(&self, enabled: bool) -> bool {
        self.awareness_enabled.store(enabled, Ordering::SeqCst);
        enabled
    }

    /// Blind toggle (Ctrl+Alt+B): flips awareness OFF immediately (or toggles).
    pub fn toggle_blind(&self) -> bool {
        let prev = self.awareness_enabled.load(Ordering::SeqCst);
        let next = !prev;
        self.awareness_enabled.store(next, Ordering::SeqCst);
        next
    }

    pub fn require_enabled(&self) -> Result<(), String> {
        if !self.is_awareness_on() {
            return Err(
                "Screen awareness is currently OFF (Blind mode active). Turn Awareness ON or press Ctrl+Alt+B to enable it."
                    .to_string(),
            );
        }
        Ok(())
    }
}

/// Checks if a user prompt is a screen-awareness question.
pub fn is_screen_question(prompt: &str) -> bool {
    let q = prompt.trim().to_ascii_lowercase();
    q.contains("what's on my screen")
        || q.contains("whats on my screen")
        || q.contains("what is on my screen")
        || q.contains("explain this error")
        || q.contains("summarize this page")
        || q.contains("what is this button")
        || q.contains("what's this error")
        || q.contains("look at my screen")
        || q.contains("read my screen")
}

/// Gathers on-request screen context in strict order:
/// 1) UI Automation text
/// 2) Windows OCR on in-memory screenshot
/// 3) In-memory JPEG screenshot for vision model
pub async fn gather_screen_context(
    guard: &ScreenAwarenessGuard,
    window: &dyn WindowController,
    uia: &dyn UiaInspector,
    ocr: &dyn OcrEngineTier,
    cu_executor: &dyn ComputerUseExecutor,
    extra_denylist: &[String],
) -> Result<ScreenContextObservation, String> {
    // Gate 1: Blind toggle MUST block all capture paths
    guard.require_enabled()?;

    // Gate 2: Denylist check BEFORE any UIA / OCR / screenshot call
    let fg = window.foreground_window_info()?;
    if is_window_denylisted(&fg.title, &fg.process_name, extra_denylist) {
        return Err(format!(
            "Refused: '{}' ({}) is on the sensitive window denylist.",
            fg.title, fg.process_name
        ));
    }

    // Tier 1: UI Automation text first
    if let Ok(tree) = uia.inspect_window(&fg.title, &fg.process_name).await {
        if !tree.is_empty_or_unsupported && !tree.formatted_tree.trim().is_empty() {
            return Ok(ScreenContextObservation {
                source: AwarenessSource::UiAutomation,
                window_title: fg.title,
                process_name: fg.process_name,
                text_summary: tree.formatted_tree,
                in_memory_jpeg: None,
            });
        }
    }

    // Re-check Blind toggle before screen capture
    guard.require_enabled()?;

    // Capture in-memory screenshot (never written to disk)
    let capture = cu_executor
        .capture_screen()
        .await
        .map_err(|e| format!("Screen capture failed: {e}"))?;

    // Tier 2: Windows OCR second
    if let Ok(elements) = ocr.recognize_image_bytes(&capture.jpeg_bytes) {
        let ocr_text: String = elements
            .iter()
            .map(|e| e.text.trim())
            .filter(|t| !t.is_empty())
            .collect::<Vec<_>>()
            .join(" ");
        if !ocr_text.is_empty() {
            return Ok(ScreenContextObservation {
                source: AwarenessSource::WindowsOcr,
                window_title: fg.title,
                process_name: fg.process_name,
                text_summary: ocr_text,
                in_memory_jpeg: None,
            });
        }
    }

    // Tier 3: Vision-model screenshot (held in memory only)
    Ok(ScreenContextObservation {
        source: AwarenessSource::VisionScreenshot,
        window_title: fg.title,
        process_name: fg.process_name,
        text_summary:
            "UI Automation and OCR returned no readable text; using in-memory screenshot."
                .to_string(),
        in_memory_jpeg: Some(capture.jpeg_bytes),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use ruby_actions::computer_use::action::ComputerAction;
    use ruby_actions::computer_use::executor::ScreenCapture;
    use ruby_actions::computer_use::ocr::OcrElement;
    use ruby_actions::computer_use::uia::{UiaNode, UiaTreeObservation};
    use ruby_actions::ActionError;
    use ruby_platform::os_traits::fake::RecordingOs;
    use std::sync::atomic::AtomicUsize;

    struct MockUia {
        unsupported: bool,
        calls: Arc<AtomicUsize>,
    }

    #[async_trait::async_trait]
    impl UiaInspector for MockUia {
        async fn inspect_window(
            &self,
            window_title: &str,
            process_name: &str,
        ) -> Result<UiaTreeObservation, String> {
            self.calls.fetch_add(1, Ordering::SeqCst);
            if self.unsupported {
                Ok(UiaTreeObservation {
                    window_title: window_title.into(),
                    process_name: process_name.into(),
                    root: UiaNode {
                        control_type: "Pane".into(),
                        name: "".into(),
                        value: None,
                        bounding_box: None,
                        is_password: false,
                        children: vec![],
                    },
                    total_nodes: 1,
                    formatted_tree: String::new(),
                    is_empty_or_unsupported: true,
                })
            } else {
                let root = UiaNode {
                    control_type: "Window".into(),
                    name: window_title.into(),
                    value: None,
                    bounding_box: None,
                    is_password: false,
                    children: vec![
                        UiaNode {
                            control_type: "Document".into(),
                            name: "Build failed with error CS0103".into(),
                            value: None,
                            bounding_box: None,
                            is_password: false,
                            children: vec![],
                        },
                        UiaNode {
                            control_type: "Button".into(),
                            name: "Rebuild".into(),
                            value: None,
                            bounding_box: None,
                            is_password: false,
                            children: vec![],
                        },
                    ],
                };
                Ok(UiaTreeObservation::new(
                    window_title.into(),
                    process_name.into(),
                    root,
                ))
            }
        }
    }

    struct MockOcr {
        text: Option<String>,
        calls: Arc<AtomicUsize>,
    }

    impl OcrEngineTier for MockOcr {
        fn recognize_image_bytes(&self, _bytes: &[u8]) -> Result<Vec<OcrElement>, String> {
            self.calls.fetch_add(1, Ordering::SeqCst);
            match &self.text {
                Some(t) => Ok(vec![OcrElement {
                    id: 1,
                    role: "Text".into(),
                    text: t.clone(),
                    x: 0,
                    y: 0,
                    width: 100,
                    height: 20,
                }]),
                None => Ok(vec![]),
            }
        }
    }

    struct MockExec {
        calls: Arc<AtomicUsize>,
    }

    #[async_trait::async_trait]
    impl ComputerUseExecutor for MockExec {
        async fn capture_screen(&self) -> Result<ScreenCapture, ActionError> {
            self.calls.fetch_add(1, Ordering::SeqCst);
            Ok(ScreenCapture {
                width: 100,
                height: 100,
                jpeg_bytes: vec![0xFF, 0xD8, 0xFF, 0xE0],
            })
        }
        async fn execute_action(&self, _action: &ComputerAction) -> Result<(), ActionError> {
            Ok(())
        }
        async fn release_all_held_inputs(&self) -> Result<(), ActionError> {
            Ok(())
        }
        fn screen_dimensions(&self) -> (u32, u32) {
            (100, 100)
        }
        fn is_dry_run(&self) -> bool {
            true
        }
    }

    #[tokio::test]
    async fn test_blind_toggle_blocks_all_capture_paths() {
        let guard = ScreenAwarenessGuard::new(true);
        assert!(guard.is_awareness_on());
        assert!(!guard.toggle_blind()); // Now Blind (OFF)

        let os = RecordingOs::new();
        let uia_calls = Arc::new(AtomicUsize::new(0));
        let ocr_calls = Arc::new(AtomicUsize::new(0));
        let cap_calls = Arc::new(AtomicUsize::new(0));

        let err = gather_screen_context(
            &guard,
            &os,
            &MockUia {
                unsupported: false,
                calls: uia_calls.clone(),
            },
            &MockOcr {
                text: Some("x".into()),
                calls: ocr_calls.clone(),
            },
            &MockExec {
                calls: cap_calls.clone(),
            },
            &[],
        )
        .await
        .unwrap_err();

        assert!(err.contains("Blind"));
        assert_eq!(uia_calls.load(Ordering::SeqCst), 0);
        assert_eq!(ocr_calls.load(Ordering::SeqCst), 0);
        assert_eq!(cap_calls.load(Ordering::SeqCst), 0);
    }

    #[tokio::test]
    async fn test_screen_awareness_denylist_and_fallback_order() {
        let guard = ScreenAwarenessGuard::new(true);
        let os = RecordingOs::new();
        os.state.lock().unwrap().foreground.title = "Chase Online Banking".to_string();

        let uia_calls = Arc::new(AtomicUsize::new(0));
        let ocr_calls = Arc::new(AtomicUsize::new(0));
        let cap_calls = Arc::new(AtomicUsize::new(0));

        let deny = gather_screen_context(
            &guard,
            &os,
            &MockUia {
                unsupported: false,
                calls: uia_calls.clone(),
            },
            &MockOcr {
                text: None,
                calls: ocr_calls.clone(),
            },
            &MockExec {
                calls: cap_calls.clone(),
            },
            &[],
        )
        .await
        .unwrap_err();
        assert!(deny.contains("denylist"));
        assert_eq!(cap_calls.load(Ordering::SeqCst), 0);

        // Normal window: Tier 1 UIA wins without screenshot
        os.state.lock().unwrap().foreground.title = "Visual Studio Code".to_string();
        let obs1 = gather_screen_context(
            &guard,
            &os,
            &MockUia {
                unsupported: false,
                calls: uia_calls.clone(),
            },
            &MockOcr {
                text: Some("ocr".into()),
                calls: ocr_calls.clone(),
            },
            &MockExec {
                calls: cap_calls.clone(),
            },
            &[],
        )
        .await
        .unwrap();
        assert_eq!(obs1.source, AwarenessSource::UiAutomation);
        assert_eq!(cap_calls.load(Ordering::SeqCst), 0);

        // Unsupported UIA -> Tier 2 OCR wins
        let obs2 = gather_screen_context(
            &guard,
            &os,
            &MockUia {
                unsupported: true,
                calls: uia_calls.clone(),
            },
            &MockOcr {
                text: Some("Error 404 Not Found".into()),
                calls: ocr_calls.clone(),
            },
            &MockExec {
                calls: cap_calls.clone(),
            },
            &[],
        )
        .await
        .unwrap();
        assert_eq!(obs2.source, AwarenessSource::WindowsOcr);
        assert!(obs2.in_memory_jpeg.is_none());

        // Unsupported UIA + empty OCR -> Tier 3 Vision in-memory JPEG
        let obs3 = gather_screen_context(
            &guard,
            &os,
            &MockUia {
                unsupported: true,
                calls: uia_calls,
            },
            &MockOcr {
                text: None,
                calls: ocr_calls,
            },
            &MockExec { calls: cap_calls },
            &[],
        )
        .await
        .unwrap();
        assert_eq!(obs3.source, AwarenessSource::VisionScreenshot);
        assert!(obs3.in_memory_jpeg.is_some());
    }
}
