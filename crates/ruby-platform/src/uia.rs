//! Windows UI Automation (IUIAutomation) structured control tree inspector.
//! Traverses accessible UI element hierarchies, redacts password fields,
//! and caps depth and node count to provide structured UIA-first observation.

use crate::PlatformError;
use serde::{Deserialize, Serialize};
use windows::Win32::Foundation::HWND;
use windows::Win32::System::Com::{
    CoCreateInstance, CoInitializeEx, CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED,
};
use windows::Win32::UI::Accessibility::{
    CUIAutomation, IUIAutomation, IUIAutomationElement, IUIAutomationTreeWalker,
};
use windows::Win32::UI::WindowsAndMessaging::{GetForegroundWindow, GetWindowTextW};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RawUiaElement {
    pub name: String,
    pub control_type: String,
    pub value: Option<String>,
    pub bounding_box: Option<(i32, i32, i32, i32)>,
    pub is_password: bool,
    pub children: Vec<RawUiaElement>,
}

impl RawUiaElement {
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
}

/// Walks the active foreground window's UI Automation control tree safely.
pub fn walk_foreground_window_uia(
    max_depth: usize,
    max_nodes: usize,
) -> Result<RawUiaElement, PlatformError> {
    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);

        let hwnd: HWND = GetForegroundWindow();
        if hwnd.0.is_null() {
            return Ok(RawUiaElement::new(
                "Desktop (No Foreground Window)",
                "Window",
            ));
        }

        let mut title_buf = [0u16; 512];
        let len = GetWindowTextW(hwnd, &mut title_buf);
        let window_title = if len > 0 {
            String::from_utf16_lossy(&title_buf[..len as usize])
        } else {
            "Active Window".to_string()
        };

        let uia: IUIAutomation = match CoCreateInstance(&CUIAutomation, None, CLSCTX_INPROC_SERVER)
        {
            Ok(inst) => inst,
            Err(e) => {
                return Err(PlatformError::SecurityCheckFailed(format!(
                    "Failed to create CUIAutomation COM instance: {e}"
                )));
            }
        };

        let element = match uia.ElementFromHandle(hwnd) {
            Ok(el) => el,
            Err(e) => {
                return Err(PlatformError::SecurityCheckFailed(format!(
                    "Failed to get UIA element from hwnd: {e}"
                )));
            }
        };

        let walker = match uia.ControlViewWalker() {
            Ok(w) => w,
            Err(e) => {
                return Err(PlatformError::SecurityCheckFailed(format!(
                    "Failed to get ControlViewWalker: {e}"
                )));
            }
        };

        let mut node_counter = 0usize;
        let mut root = extract_element_data(&element, window_title)?;
        let limits = WalkLimits {
            max_depth,
            max_nodes,
        };
        walk_element_children(&walker, &element, &mut root, 1, limits, &mut node_counter)?;

        Ok(root)
    }
}

#[derive(Clone, Copy)]
struct WalkLimits {
    max_depth: usize,
    max_nodes: usize,
}

unsafe fn extract_element_data(
    element: &IUIAutomationElement,
    fallback_name: String,
) -> Result<RawUiaElement, PlatformError> {
    let name = match element.CurrentName() {
        Ok(bstr) => {
            let s = bstr.to_string();
            if s.is_empty() {
                fallback_name
            } else {
                s
            }
        }
        Err(_) => fallback_name,
    };

    let control_type = match element.CurrentLocalizedControlType() {
        Ok(bstr) => {
            let s = bstr.to_string();
            if s.is_empty() {
                "Control".to_string()
            } else {
                s
            }
        }
        Err(_) => "Control".to_string(),
    };

    let is_password = element
        .CurrentIsPassword()
        .map(|b| b.as_bool())
        .unwrap_or(false);

    let value = if is_password {
        Some("[REDACTED_PASSWORD]".to_string())
    } else {
        None
    };

    let bounding_box = match element.CurrentBoundingRectangle() {
        Ok(rect) => {
            let w = rect.right - rect.left;
            let h = rect.bottom - rect.top;
            if w > 0 && h > 0 {
                Some((rect.left, rect.top, w, h))
            } else {
                None
            }
        }
        Err(_) => None,
    };

    Ok(RawUiaElement {
        name,
        control_type,
        value,
        bounding_box,
        is_password,
        children: Vec::new(),
    })
}

unsafe fn walk_element_children(
    walker: &IUIAutomationTreeWalker,
    parent_el: &IUIAutomationElement,
    parent_node: &mut RawUiaElement,
    current_depth: usize,
    limits: WalkLimits,
    node_counter: &mut usize,
) -> Result<(), PlatformError> {
    if current_depth > limits.max_depth || *node_counter >= limits.max_nodes {
        return Ok(());
    }

    let mut child = match walker.GetFirstChildElement(parent_el) {
        Ok(c) => c,
        Err(_) => return Ok(()),
    };

    loop {
        *node_counter += 1;
        if *node_counter > limits.max_nodes {
            break;
        }

        let mut child_node = match extract_element_data(&child, "Item".to_string()) {
            Ok(node) => node,
            Err(_) => break,
        };

        walk_element_children(
            walker,
            &child,
            &mut child_node,
            current_depth + 1,
            limits,
            node_counter,
        )?;

        parent_node.children.push(child_node);

        child = match walker.GetNextSiblingElement(&child) {
            Ok(next) => next,
            Err(_) => break,
        };
    }

    Ok(())
}
