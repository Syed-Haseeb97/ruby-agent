# Phase 2 Evidence & Verification Report

**Milestone/Phase**: Phase 2 — M2 Chat + TTS + Emotion  
**Branch**: `m2-wip` (branched from `main` at `4423f8cee7c188948d739fb0136831e5831bb96a`)  
**Execution Environment**: Local-only (`CI not run`, GitHub remote locked, no workarounds attempted)  

---

## 1. Phase Goal & Summary of Work Done

- **Pluggable `TtsEngine` Trait & 3 Implementations (Task 1)**:
  - Trait `TtsEngine` with `EdgeTtsEngine`, `GeminiTtsEngine`, and `WindowsSpeechEngine` (or `WindowsSpeechTtsEngine`) (`crates/ruby-voice/src/tts.rs`, `crates/ruby-core/src/tts.rs`).
  - All network engines communicate via mock endpoints or synthesized loopbacks in test environments.
  - Added `TtsEngineChoice` and `TtsConfig` to `ruby-config` with environment variable overrides (`RUBY_TTS_ENGINE`, `RUBY_TTS_VOICE`, `RUBY_TTS_INTERRUPTIBLE`) (`crates/ruby-config/src/lib.rs`).
  - Added `TtsFallbackChain::from_config` in `ruby-core` prioritizing configured engine with automatic secondary fallbacks.
  - Non-blocking audio playback coordinated via `TtsPlaybackController` supporting instant cancellation via atomic token and `cancel_speech` IPC command.

- **Emotion Enum, Robust Parser, State Transitions & Decoupling (Task 2)**:
  - Validated 7-emotion enum: `Neutral`, `Happy`, `Excited`, `Sad`, `Empathetic`, `Curious`, `Surprised` (`crates/ruby-core/src/lib.rs`).
  - Parser `parse_emotion_response` handles raw text, unfences markdown JSON blocks, normalizes aliases, maps first-person distress expressions to `Empathetic`, and cleans spoken text so emotion metadata never leaks (`crates/ruby-core/src/chat.rs`).
  - State machine transitions via `Emotion::transition_to` with unit tests for all 49 transitions in the 7×7 matrix.
  - Decoupled `TaskStatus` and `OperationalState` completely from `Emotion` enum, verified by exhaustive orthogonal matrix tests.
  - Property test suite: 1,000 deterministic fuzz iterations with fixed seed asserting zero panics and 100% valid UTF-8 and Emotion variants.

- **Chat Pipeline in `ruby-core` with SQLite FTS5 Memory (Task 3)**:
  - `ChatPipeline` handles conversational state, user turns, and invokes `ChatBackendClient` (`crates/ruby-core/src/chat.rs`).
  - Integrated persistent SQLite memory store (`ruby-memory`) with FTS5 search. Queries relevant memories, formats them into passive data blocks (`format_memories_as_passive_data`), and feeds them into the conversation context for both single-turn (`process_message`) and streaming (`stream_message`).
  - Added unit tests: `test_chat_pipeline_with_sqlite_fts5_memory_search` and `test_chat_pipeline_streaming_with_sqlite_fts5_memory_search`.

- **Per-Emotion Orb Designs Ported from Python Prototype History (Task 4)**:
  - Mathematical models and visual parameters ported from legacy `ai_agent` PyQt6 `LiquidBlob` (`ui/liquid_blob.py`) at commits `c53e62d`, `7bc2c3a`, `07bf4bd`, and `50527bd` into `crates/ruby-desktop/frontend/src/LiquidOrbCanvas.tsx`.
  - Data-driven Canvas 2D parameters: mood color pairs (`MOOD_COLORS`), exact lighter gradients (`MOOD_EXACT_LIGHTER`), wave deformation equations, eye shapes (happy arcs, curious tilt, sad/empathetic downturns), and speaking mouth animation.
  - Visual parity is strictly classified as `UNVERIFIED-ON-DEVICE` until inspected on physical display.
  - Zero pulsing or blinking indicators anywhere in the UI.

- **Editorial Console Chat View (Task 5)**:
  - Chat interface in `crates/ruby-desktop/frontend/src/ConsoleView.tsx` wired to `send_chat_message` and `cancel_speech` Tauri commands.
  - Adheres strictly to Editorial Light Mode: warm paper canvas `#F5F3EE`, white cards `#FFFFFF` with stone hairline borders `#C8C2B5`, charcoal ink `#16181D`, graphite text `#5F626A`, and static status capsules (`#1D6B52` / `#E3EFE8`, `#86560D` / `#F6ECD9`).
  - Verified with frontend test suite (`vitest run`, 8 tests passing).

- **Milestone M2 Manual Verification Guide (Task 6)**:
  - Updated `docs/M2_MANUAL_TESTING.md` with ordered 8-step verification checklist and PASS/FAIL sign-off table.

---

## 2. Fresh Workspace Test Execution & Exit Code

**Captured Process Exit Code**: `0`  
**Raw Execution Log**: `docs/evidence/phase-2/workspace_test_raw.txt`

| Target / Crate | Passed | Failed | Ignored | Total | Status |
| :--- | :---: | :---: | :---: | :---: | :---: |
| `ruby-actions` | 44 | 0 | 0 | 44 | PASSED |
| `ruby-config` | 3 | 0 | 0 | 3 | PASSED |
| `ruby-core` | 80 | 0 | 0 | 80 | PASSED |
| `ruby-desktop` | 17 | 0 | 0 | 17 | PASSED |
| `ruby-dictation` | 11 | 0 | 0 | 11 | PASSED |
| `ruby-e2e-scenarios` | 6 | 0 | 0 | 6 | PASSED |
| `ruby-fuzz-action-grammar` | 2 | 0 | 0 | 2 | PASSED |
| `ruby-fuzz-parsers-matrix` | 3 | 0 | 0 | 3 | PASSED |
| `ruby-fuzz-property-tests` | 2 | 0 | 0 | 2 | PASSED |
| `ruby-fuzz-telegram-grammar` | 2 | 0 | 0 | 2 | PASSED |
| `ruby-gemini` | 34 | 0 | 0 | 34 | PASSED |
| `ruby-mcp` | 11 | 0 | 0 | 11 | PASSED |
| `ruby-memory` | 11 | 0 | 0 | 11 | PASSED |
| `ruby-platform` | 18 | 0 | 0 | 18 | PASSED |
| `ruby-policy` | 24 | 0 | 0 | 24 | PASSED |
| `ruby-prompt-injection-matrix` | 10 | 0 | 0 | 10 | PASSED |
| `ruby-remote` | 11 | 0 | 0 | 11 | PASSED |
| `ruby-remote (mock_telegram_tests)` | 29 | 0 | 0 | 29 | PASSED |
| `ruby-voice` | 12 | 0 | 0 | 12 | PASSED |
| :--- | :---: | :---: | :---: | :---: | :---: |
| **GRAND TOTAL** | **330** | **0** | **0** | **330** | **ALL PASSED** |

---

## 3. Raw Verification Toolchain Outputs

### (a) `cargo fmt --check`
```
(clean output, exit code 0)
```

### (b) `cargo clippy --workspace --all-targets -- -D warnings`
```
    Checking ruby-core v0.1.0 (D:\projects\ruby-agent\crates\ruby-core)
    Checking ruby-remote v0.1.0 (D:\projects\ruby-agent\crates\ruby-remote)
    Checking ruby-desktop v0.1.0 (D:\projects\ruby-agent\crates\ruby-desktop)
    Finished `dev` profile [unoptimized + debuginfo] target(s) in 9.90s
(clean output, exit code 0)
```

### (c) `cargo-deny check`
```
advisories ok, bans ok, licenses ok, sources ok
(exit code 0)
```

### (d) `cargo-audit`
```
      Loaded 1561 security advisories (from D:\advisory-db)
    Scanning Cargo.lock for vulnerabilities (566 crate dependencies)
(exit code 0, 0 unignored vulnerabilities found)
```

### (e) `secret_scan.py --all`
```
Scanning 217 files for secrets...
[SUCCESS] Secret scan clean! 0 secrets or API keys found across all scanned files.
(exit code 0)
```

### (f) `gitleaks git --verbose`
```
4:05PM INF 70 commits scanned.
4:05PM INF scanned ~2612101 bytes (2.61 MB) in 1.57s
4:05PM INF no leaks found
(exit code 0)
```

---

## 4. Classified Production Code & Test Diffs

### (1) `crates/ruby-config/src/lib.rs` (Product Enhancement)
Added `TtsEngineChoice` and `TtsConfig` structs to support engine selection via config and environment variables (`RUBY_TTS_ENGINE`, `RUBY_TTS_VOICE`, `RUBY_TTS_INTERRUPTIBLE`), with unit tests.

### (2) `crates/ruby-core/src/tts.rs` (Product Enhancement)
Added `TtsFallbackChain::from_config` and `build_engine_from_choice` to wire configuration choices to concrete `TtsEngine` instances, with unit tests.

### (3) `crates/ruby-core/src/chat.rs` (Product Enhancement & Bug Fix)
- Added `search_relevant_memories` FTS5 search integration to `ChatPipeline`.
- Enhanced fallback in `parse_emotion_response` so responses that consist entirely of stripped bracket tags or markdown fences fall back to `"I received an empty reply from the model. Please try again."` instead of empty strings.
- Added 1,000-case deterministic property test for emotion parsing robustness and decoupling assertions.

---

## 5. New Dependencies Table

| Crate Name | Version | Purpose | License |
| :--- | :---: | :--- | :--- |
| *(None)* | — | No new crates or external dependencies added. | — |

---

## 6. Task Status Table

| Item # | Task Description | Status | File(s) | Test Name(s) |
| :-: | :--- | :---: | :--- | :--- |
| **1** | `TtsEngine` trait with 3 engines (Edge, Gemini, Windows), config selection, interruptible playback | **done** | `crates/ruby-voice/src/tts.rs`, `crates/ruby-core/src/tts.rs`, `crates/ruby-config/src/lib.rs` | `test_edge_tts_synthesize_success`, `test_gemini_tts_synthesize_success`, `test_windows_speech_tts_synthesize_success`, `test_tts_chain_from_config_prioritizes_selected_engine`, `test_playback_controller_cancel` |
| **2** | Emotion enum, parser, state transitions, property tests, strict task state separation | **done** | `crates/ruby-core/src/chat.rs`, `crates/ruby-core/src/lib.rs` | `test_parses_response_and_supported_emotion`, `test_bad_day_maps_to_empathetic_even_if_model_says_sad`, `test_property_emotion_state_transitions_all_valid`, `test_property_emotion_parser_1000_fuzz_iterations_never_panics`, `test_strict_decoupling_of_task_status_operational_state_and_emotion` |
| **3** | Chat pipeline in `ruby-core` with SQLite FTS5 memory retrieval | **done** | `crates/ruby-core/src/chat.rs` | `test_chat_pipeline_with_sqlite_fts5_memory_search`, `test_chat_pipeline_streaming_with_sqlite_fts5_memory_search` |
| **4** | Port per-emotion orb designs from Python history (`c53e62d`, `7bc2c3a`, `07bf4bd`, `50527bd`) into Canvas orb | **done** | `crates/ruby-desktop/frontend/src/LiquidOrbCanvas.tsx`, `crates/ruby-desktop/frontend/src/OrbPreviewPanel.tsx` | Visual parity labeled `UNVERIFIED-ON-DEVICE` |
| **5** | Editorial Console chat view wired to pipeline (Tauri commands, typed events, warm paper palette) | **done** | `crates/ruby-desktop/frontend/src/ConsoleView.tsx`, `crates/ruby-desktop/src/commands.rs` | `src/settings.test.tsx` (8 frontend vitest tests pass) |
| **6** | `docs/M2_MANUAL_TESTING.md` generated with ordered checklist | **done** | `docs/M2_MANUAL_TESTING.md` | Verification checklist table with PASS/FAIL |

---

## 7. WHAT WAS NOT DONE / NOT OBSERVED (Mandatory)

1. **NO Remote Push**: Changes are committed locally on `m2-wip`. `git push` was not executed.
2. **NO Merge into `main`**: Milestone M2 remains strictly isolated on `m2-wip` until Haseeb explicitly issues `MERGE M2`.
3. **NO Real Speaker Audio / Microphone Ingestion**: All automated tests ran against mock audio endpoints and in-memory synthesized buffers. Physical audio output via Edge-TTS / Windows Speech was not directly heard.
4. **NO Real Screen Verification of Orb Rendering**: Canvas 2D math and geometries match PyQt `LiquidBlob` at commits `c53e62d`, `7bc2c3a`, `07bf4bd`, `50527bd`, but visual aesthetic parity on a real display remains `UNVERIFIED-ON-DEVICE`.
5. **No Paid Key Consumption**: Automated tests ran against loopback mock servers; no Gemini tokens were consumed during testing.

---

## 8. Manual Checks Haseeb Must Run

Haseeb must execute the 8-step verification checklist in [docs/M2_MANUAL_TESTING.md](file:///D:/projects/ruby-agent/docs/M2_MANUAL_TESTING.md) and report PASS/FAIL before issuing `MERGE M2`:
1. Console Launch & Palette (`#F5F3EE`, `#C8C2B5`, zero blinking dots).
2. Floating Orb Initialization (top-right, transparent, black core in Idle).
3. Speak / Listen Turn (audible speech, mouth movement, thinking spin).
4. Speech Interruption (Esc key stops audio instantly).
5. 7 Emotions Visual Verification (Neutral, Happy, Excited, Sad, Empathetic, Curious, Surprised in Orb Preview Matrix).
6. Distress Mapping (Empathy on "I had a hard day").
7. SQLite FTS5 Conversation Memory ("remember" and recall).
8. TTS Engine Switching (Edge-TTS, Gemini-TTS, Windows-Speech).

---

## 9. Version Control & Bundle Verification

- **Branch**: `m2-wip`
- **HEAD Commit**: `b601c551a4fc4169c5bba7197efe88d44514b97d`
- **Base Commit**: `4423f8cee7c188948d739fb0136831e5831bb96a` (`main`)
- **Offline Bundle Path**: `D:\backup\ruby-agent-phase-2.bundle`
- **Bundle Verification**: Complete history verified across all branches.
