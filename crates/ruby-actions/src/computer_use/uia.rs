//! UIA-first Observation module for Mode A Computer Use.
//! Prefers structured UI Automation control trees over screenshots,
//! redacting password fields, capping depth and node limits, and falling back
//! to screenshots when the target application does not expose accessible controls.

use async_trait::async_trait;
use serde::{Deserialize, Serialize};

use super::executor::ScreenCapture;

pub const MAX_UIA_DEPTH: usize = 10;
pub const MAX_UIA_NODES: usize = 200;
pub const MAX_UIA_TEXT_BYTES: usize = 32768; // 32 KB cap

/// Structured UI Automation node representation.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct UiaNode {
    pub name: String,
    pub control_type: String,
    pub value: Option<String>,
    pub bounding_box: Option<(i32, i32, i32, i32)>,
    pub is_password: bool,
    pub children: Vec<UiaNode>,
}

impl UiaNode {
    pub fn new(name: impl Into<String>, control_type: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            control_type: control_type.into(),
            value: None,
            bounding_box: None,
            is_password: false,
            children: Vec::new(),
        }
    }

    pub fn with_value(mut self, value: impl Into<String>, is_password: bool) -> Self {
        self.is_password = is_password;
        if is_password {
            self.value = Some("[REDACTED_PASSWORD]".to_string());
        } else {
            self.value = Some(value.into());
        }
        self
    }

    pub fn with_bounds(mut self, x: i32, y: i32, w: i32, h: i32) -> Self {
        self.bounding_box = Some((x, y, w, h));
        self
    }

    pub fn add_child(&mut self, child: UiaNode) {
        self.children.push(child);
    }

    /// Recursively counts all nodes within this subtree.
    pub fn count_nodes(&self) -> usize {
        1 + self.children.iter().map(|c| c.count_nodes()).sum::<usize>()
    }

    /// Formats subtree as indented readable text for model prompt consumption.
    pub fn format_text(&self, indent: usize) -> String {
        let prefix = "  ".repeat(indent);
        let mut s = format!("{}- {} \"{}\"", prefix, self.control_type, self.name);
        if let Some(val) = &self.value {
            s.push_str(&format!(" [value: \"{}\"]", val));
        }
        if let Some((x, y, w, h)) = self.bounding_box {
            s.push_str(&format!(" [bounds: x={x}, y={y}, w={w}, h={h}]"));
        }
        s.push('\n');
        for child in &self.children {
            s.push_str(&child.format_text(indent + 1));
        }
        s
    }
}

/// Structured observation returned by Windows UI Automation.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct UiaTreeObservation {
    pub window_title: String,
    pub process_name: String,
    pub root: UiaNode,
    pub total_nodes: usize,
    pub formatted_tree: String,
    pub is_empty_or_unsupported: bool,
}

impl UiaTreeObservation {
    pub fn new(window_title: String, process_name: String, root: UiaNode) -> Self {
        let total_nodes = root.count_nodes();
        let mut formatted = root.format_text(0);
        if formatted.len() > MAX_UIA_TEXT_BYTES {
            let mut cut = MAX_UIA_TEXT_BYTES;
            while cut > 0 && !formatted.is_char_boundary(cut) {
                cut -= 1;
            }
            formatted.truncate(cut);
            formatted.push_str("\n[... UIA tree truncated at 32 KB]");
        }
        // An app is considered empty or unsupported if it only returns a naked root window with 0 controls
        let is_empty_or_unsupported = total_nodes <= 1 && root.children.is_empty();

        Self {
            window_title,
            process_name,
            root,
            total_nodes,
            formatted_tree: formatted,
            is_empty_or_unsupported,
        }
    }

    pub fn unsupported(window_title: String, process_name: String) -> Self {
        let root = UiaNode::new(window_title.clone(), "Window");
        Self {
            window_title,
            process_name,
            root,
            total_nodes: 0,
            formatted_tree: "[UIA Unsupported / No accessible controls found]".to_string(),
            is_empty_or_unsupported: true,
        }
    }
}

/// Unified observation payload provided to the agent loop and model client.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum Observation {
    Uia(UiaTreeObservation),
    Screenshot(ScreenCapture),
    Hybrid {
        uia: UiaTreeObservation,
        screenshot: ScreenCapture,
    },
}

impl Observation {
    pub fn mode(&self) -> &'static str {
        match self {
            Observation::Uia(_) => "UIA",
            Observation::Screenshot(_) => "Screenshot",
            Observation::Hybrid { .. } => "Hybrid",
        }
    }

    pub fn is_uia(&self) -> bool {
        matches!(self, Observation::Uia(_))
    }
}

/// Abstract UI Automation inspector trait enabling hermetic testability.
#[async_trait]
pub trait UiaInspector: Send + Sync {
    fn inspector_name(&self) -> &'static str {
        "UiaInspector"
    }
    async fn inspect_window(
        &self,
        window_title: &str,
        process_name: &str,
    ) -> Result<UiaTreeObservation, String>;
}

/// In-memory mock UIA inspector for offline and unit testing.
#[derive(Default, Clone)]
pub struct MockUiaInspector {
    pub canned_apps: std::collections::HashMap<String, UiaTreeObservation>,
    pub force_unsupported: bool,
}

impl MockUiaInspector {
    pub fn new() -> Self {
        let mut inspector = Self {
            canned_apps: std::collections::HashMap::new(),
            force_unsupported: false,
        };

        // Standard mock Notepad with accessible document & menu
        let mut notepad_root =
            UiaNode::new("Untitled - Notepad", "Window").with_bounds(100, 100, 800, 600);
        let mut menu_bar = UiaNode::new("Application", "MenuBar").with_bounds(100, 120, 800, 30);
        menu_bar.add_child(UiaNode::new("File", "MenuItem").with_bounds(105, 125, 40, 20));
        menu_bar.add_child(UiaNode::new("Edit", "MenuItem").with_bounds(150, 125, 40, 20));
        notepad_root.add_child(menu_bar);

        let doc_edit = UiaNode::new("Text Editor", "Document")
            .with_value("Drafting project notes", false)
            .with_bounds(100, 150, 800, 550);
        notepad_root.add_child(doc_edit);

        inspector.canned_apps.insert(
            "notepad".to_string(),
            UiaTreeObservation::new(
                "Untitled - Notepad".into(),
                "notepad.exe".into(),
                notepad_root,
            ),
        );

        // Standard mock Calculator with button controls
        let mut calc_root = UiaNode::new("Calculator", "Window").with_bounds(200, 200, 400, 500);
        let display = UiaNode::new("Display is 0", "Text")
            .with_value("0", false)
            .with_bounds(210, 240, 380, 50);
        calc_root.add_child(display);
        calc_root.add_child(UiaNode::new("One", "Button").with_bounds(210, 300, 80, 50));
        calc_root.add_child(UiaNode::new("Plus", "Button").with_bounds(300, 300, 80, 50));
        calc_root.add_child(UiaNode::new("Equals", "Button").with_bounds(300, 360, 80, 50));

        inspector.canned_apps.insert(
            "calculator".to_string(),
            UiaTreeObservation::new("Calculator".into(), "calc.exe".into(), calc_root),
        );

        inspector
    }

    pub fn with_app(mut self, key: impl Into<String>, obs: UiaTreeObservation) -> Self {
        self.canned_apps
            .insert(key.into().to_ascii_lowercase(), obs);
        self
    }
}

#[async_trait]
impl UiaInspector for MockUiaInspector {
    fn inspector_name(&self) -> &'static str {
        "MockUiaInspector"
    }

    async fn inspect_window(
        &self,
        window_title: &str,
        process_name: &str,
    ) -> Result<UiaTreeObservation, String> {
        if self.force_unsupported {
            return Ok(UiaTreeObservation::unsupported(
                window_title.to_string(),
                process_name.to_string(),
            ));
        }

        let lower_title = window_title.to_ascii_lowercase();
        let lower_proc = process_name.to_ascii_lowercase();

        for (k, obs) in &self.canned_apps {
            if lower_title.contains(k) || lower_proc.contains(k) {
                return Ok(obs.clone());
            }
        }

        // Default: If app is not in canned list, report unsupported to trigger screenshot fallback
        Ok(UiaTreeObservation::unsupported(
            window_title.to_string(),
            process_name.to_string(),
        ))
    }
}

/// Native Windows implementation of `UiaInspector`.
#[cfg(windows)]
pub struct WindowsUiaInspector;

#[cfg(windows)]
#[async_trait]
impl UiaInspector for WindowsUiaInspector {
    fn inspector_name(&self) -> &'static str {
        "WindowsUiaInspector"
    }

    async fn inspect_window(
        &self,
        window_title: &str,
        process_name: &str,
    ) -> Result<UiaTreeObservation, String> {
        match ruby_platform::walk_foreground_window_uia(MAX_UIA_DEPTH, MAX_UIA_NODES) {
            Ok(raw) => {
                let uia_node = convert_raw_to_uia_node(raw);
                Ok(UiaTreeObservation::new(
                    window_title.to_string(),
                    process_name.to_string(),
                    uia_node,
                ))
            }
            Err(e) => {
                tracing::warn!(
                    "Native UIA walk returned error: {:?}; reporting unsupported",
                    e
                );
                Ok(UiaTreeObservation::unsupported(
                    window_title.to_string(),
                    process_name.to_string(),
                ))
            }
        }
    }
}

#[cfg(windows)]
fn convert_raw_to_uia_node(raw: ruby_platform::RawUiaElement) -> UiaNode {
    let mut node = UiaNode {
        name: raw.name,
        control_type: raw.control_type,
        value: raw.value,
        bounding_box: raw.bounding_box,
        is_password: raw.is_password,
        children: Vec::with_capacity(raw.children.len()),
    };
    for child in raw.children {
        node.children.push(convert_raw_to_uia_node(child));
    }
    node
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_uia_node_password_redaction() {
        let pwd_node =
            UiaNode::new("Password Input", "Edit").with_value("SecretP@ssw0rd123!", true);
        assert!(pwd_node.is_password);
        assert_eq!(pwd_node.value, Some("[REDACTED_PASSWORD]".to_string()));

        let text = pwd_node.format_text(0);
        assert!(!text.contains("SecretP@ssw0rd123!"));
        assert!(text.contains("[REDACTED_PASSWORD]"));
    }

    #[test]
    fn test_uia_tree_observation_metrics_and_unsupported_detection() {
        let mock = MockUiaInspector::new();

        // 1. Notepad has interactive controls
        let notepad_obs = mock.canned_apps.get("notepad").unwrap();
        assert!(!notepad_obs.is_empty_or_unsupported);
        assert!(notepad_obs.total_nodes >= 3);
        assert!(notepad_obs.formatted_tree.contains("MenuBar"));
        assert!(notepad_obs.formatted_tree.contains("Text Editor"));

        // 2. Unsupported app (e.g. DirectX canvas)
        let unsupported = UiaTreeObservation::unsupported("3D Game".into(), "game.exe".into());
        assert!(unsupported.is_empty_or_unsupported);
        assert_eq!(unsupported.total_nodes, 0);
        assert!(unsupported.formatted_tree.contains("Unsupported"));
    }

    #[tokio::test]
    async fn test_mock_uia_inspector_fallback_trigger() {
        let inspector = MockUiaInspector::new();

        // Supported app
        let np = inspector
            .inspect_window("Untitled - Notepad", "notepad.exe")
            .await
            .unwrap();
        assert!(!np.is_empty_or_unsupported);

        // Unknown app triggers fallback (unsupported)
        let unknown = inspector
            .inspect_window("Unreal Engine Viewport", "unreal.exe")
            .await
            .unwrap();
        assert!(unknown.is_empty_or_unsupported);
    }

    #[test]
    fn test_uia_tree_observation_multibyte_truncation_no_panic() {
        let big_name = "₹".repeat(MAX_UIA_TEXT_BYTES / 3 + 10);
        let root = UiaNode::new(&big_name, "Window");
        let obs = UiaTreeObservation::new("Win".into(), "app.exe".into(), root);
        assert!(obs
            .formatted_tree
            .contains("[... UIA tree truncated at 32 KB]"));
    }
}
