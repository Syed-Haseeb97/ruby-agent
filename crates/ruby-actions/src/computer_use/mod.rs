//! Computer Use module: actions, native/mock executors, safety policies, and the agent loop.

pub mod action;
pub mod agent_loop;
pub mod executor;
pub mod gemini_vision;
pub mod ocr;
pub mod uia;

pub use action::{
    map_normalized_to_physical, map_normalized_to_virtual, map_physical_to_normalized,
    map_virtual_to_normalized, ComputerAction, MonitorGeometry, MouseButton,
};
pub use agent_loop::{
    get_active_window_info, get_all_visible_windows_info, ComputerUseAgentConfig,
    ComputerUseAgentLoop, ComputerUseModelClient, KillSwitchToken, MockComputerUseModelClient,
    MockPlatformSecurityInspector, PlatformSecurityInspector, StepRecord, TaskStatus,
};
pub use executor::{ComputerUseExecutor, HeldInputs, MockComputerUseExecutor, ScreenCapture};
pub use gemini_vision::GeminiVisionComputerUseModelClient;
pub use ocr::{format_ocr_elements, OcrElement, OcrEngineTier, WindowsOcrEngine};
pub use uia::{MockUiaInspector, Observation, UiaInspector, UiaNode, UiaTreeObservation};

#[cfg(windows)]
pub use agent_loop::WindowsPlatformSecurityInspector;
#[cfg(windows)]
pub use executor::WindowsComputerUseExecutor;
#[cfg(windows)]
pub use uia::WindowsUiaInspector;
