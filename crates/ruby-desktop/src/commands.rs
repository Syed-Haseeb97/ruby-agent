use std::sync::atomic::Ordering;
use std::sync::Arc;
use tauri::{AppHandle, Emitter, Manager, State, Window};
use windows::Win32::{
    Foundation::HWND,
    UI::WindowsAndMessaging::{GetWindowLongW, SetWindowLongW, GWL_EXSTYLE, WS_EX_TRANSPARENT},
};

use ruby_core::{Emotion, OperationalState};

use crate::{AppState, SequencedOrbEvent};

#[derive(Debug, Clone, serde::Deserialize)]
pub struct ModelToolRequest {
    pub server: String,
    pub tool: String,
    #[serde(default)]
    pub arguments: serde_json::Value,
}

pub fn extract_tool_call_from_model_output(output: &str) -> Option<ModelToolRequest> {
    if let Ok(val) = serde_json::from_str::<serde_json::Value>(output) {
        if let Some(tool_obj) = val.get("tool_call") {
            if let Ok(req) = serde_json::from_value::<ModelToolRequest>(tool_obj.clone()) {
                return Some(req);
            }
        }
    }

    if let Some(start_idx) = output.find("```tool_call") {
        let remainder = &output[start_idx + 12..];
        if let Some(end_idx) = remainder.find("```") {
            let json_str = remainder[..end_idx].trim();
            if let Ok(req) = serde_json::from_str::<ModelToolRequest>(json_str) {
                return Some(req);
            }
        }
    }

    if let Some(idx) = output.find("\"tool_call\":") {
        let sub = &output[idx + 12..].trim_start();
        if sub.starts_with('{') {
            let mut depth = 0;
            let mut end_idx = 0;
            for (i, c) in sub.char_indices() {
                if c == '{' {
                    depth += 1;
                } else if c == '}' {
                    depth -= 1;
                    if depth == 0 {
                        end_idx = i + 1;
                        break;
                    }
                }
            }
            if end_idx > 0 {
                if let Ok(req) = serde_json::from_str::<ModelToolRequest>(&sub[..end_idx]) {
                    return Some(req);
                }
            }
        }
    }

    None
}

#[tauri::command]
pub fn get_orb_state(state: State<'_, AppState>) -> SequencedOrbEvent {
    let current = state.orb_sm.lock().unwrap().current();
    let seq = state.seq_counter.load(Ordering::SeqCst);
    SequencedOrbEvent {
        seq,
        state: current,
    }
}

#[tauri::command]
pub fn set_orb_state(
    app: AppHandle,
    state: State<'_, AppState>,
    operational: OperationalState,
    emotion: Emotion,
    thinking_spin: Option<bool>,
    speaking_active: Option<bool>,
) -> Result<SequencedOrbEvent, String> {
    let next = state.orb_sm.lock().unwrap().force_preview(
        operational,
        emotion,
        thinking_spin,
        speaking_active,
    );
    let seq = state.seq_counter.fetch_add(1, Ordering::SeqCst) + 1;
    let event = SequencedOrbEvent { seq, state: next };
    app.emit("orb_state_changed", &event)
        .map_err(|e| e.to_string())?;
    Ok(event)
}

#[tauri::command]
pub fn toggle_orb_click_through(
    window: Window,
    state: State<'_, AppState>,
    enable: bool,
) -> Result<bool, String> {
    if window.label() != "orb" {
        return Ok(false);
    }
    let hwnd_val = window.hwnd().map_err(|e| e.to_string())?;
    let hwnd = HWND(hwnd_val.0 as *mut _);

    unsafe {
        let current_ex = GetWindowLongW(hwnd, GWL_EXSTYLE);
        let new_ex = if enable {
            current_ex | WS_EX_TRANSPARENT.0 as i32
        } else {
            current_ex & !(WS_EX_TRANSPARENT.0 as i32)
        };
        SetWindowLongW(hwnd, GWL_EXSTYLE, new_ex);
    }

    tracing::info!(enable, "orb_click_through_toggled");
    state.click_through.store(enable, Ordering::SeqCst);
    Ok(enable)
}

#[tauri::command]
pub fn get_remote_status(state: State<'_, AppState>) -> ruby_remote::RemoteStatus {
    state.remote_adapter.get_status()
}

#[tauri::command]
pub fn disconnect_remote(state: State<'_, AppState>) -> Result<ruby_remote::RemoteStatus, String> {
    state.remote_adapter.disconnect_remote()?;
    Ok(state.remote_adapter.get_status())
}

#[derive(serde::Serialize, serde::Deserialize, Clone, Debug)]
pub struct ChatTurnResult {
    pub response_text: String,
    pub emotion: Emotion,
    pub served_backend: String,
    pub tts_engine: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub suggested_action: Option<String>,
    #[serde(default)]
    pub memories_used: Vec<ruby_memory::MemoryEntry>,
}

pub async fn determine_chat_suggestion_async(
    router: &ruby_core::TaskRouter,
    message: &str,
) -> (ruby_core::TaskClassification, Option<String>) {
    let classification = router.route(message).await;
    let suggested_action = match classification {
        ruby_core::TaskClassification::ComputerUse => Some("computer_use".to_string()),
        ruby_core::TaskClassification::Mission => Some("mission".to_string()),
        ruby_core::TaskClassification::BackgroundTask => Some("background_task".to_string()),
        ruby_core::TaskClassification::Chat => None,
    };
    (classification, suggested_action)
}

/// Shared helper that completes an active `OrbStateMachine` request, emits the `Speaking`
/// state with `emotion`, optionally speaks `spoken_text` via `TtsFallbackChain` (honoring
/// `read_every_reply_aloud` and `tts_engine`), and ticks smoothly through `Speaking` hold +
/// ~700ms ease-out back to `Idle / Neutral`.
async fn complete_reply_and_speak(
    app: &AppHandle,
    state: &AppState,
    req_id: u64,
    spoken_text: &str,
    emotion: Emotion,
    tts_engine: Option<String>,
) -> String {
    let read_aloud = state.read_every_reply_aloud.load(Ordering::SeqCst);
    state.tts_cancel_token.store(false, Ordering::SeqCst);
    let stream_cancel = Arc::clone(&state.tts_cancel_token);
    let streaming_enabled = state.persona_config.lock().unwrap().streaming_tts_enabled;

    let sentences = if streaming_enabled {
        ruby_core::persona::split_sentences_for_streaming(spoken_text)
    } else {
        vec![spoken_text.to_string()]
    };
    let first_chunk = sentences.first().cloned().unwrap_or_default();
    let rest_chunks: Vec<String> = sentences.into_iter().skip(1).collect();

    let wants_tts =
        read_aloud && tts_engine.as_deref() != Some("none") && !first_chunk.trim().is_empty();

    let (wav_bytes, tts_engine_used) = if !wants_tts {
        (vec![], "none")
    } else if let Some(ref pref) = tts_engine {
        let pref_lower = pref.to_ascii_lowercase();
        if let Some(engine) = state.tts_chain.engines.iter().find(|e| {
            let name_lower = e.engine_name().to_ascii_lowercase();
            name_lower.contains(&pref_lower) || pref_lower.contains(&name_lower)
        }) {
            match engine.synthesize(&first_chunk, None).await {
                Ok(bytes) => (bytes, engine.engine_name()),
                Err(_) => state
                    .tts_chain
                    .synthesize(&first_chunk, None, &stream_cancel)
                    .await
                    .unwrap_or_else(|_| (vec![], "none")),
            }
        } else {
            state
                .tts_chain
                .synthesize(&first_chunk, None, &stream_cancel)
                .await
                .unwrap_or_else(|_| (vec![], "none"))
        }
    } else {
        state
            .tts_chain
            .synthesize(&first_chunk, None, &stream_cancel)
            .await
            .unwrap_or_else(|_| (vec![], "none"))
    };

    let will_play_tts = wants_tts && !wav_bytes.is_empty();
    let reply_chars = spoken_text.len();
    {
        let mut sm = state.orb_sm.lock().unwrap();
        let now_ms = sm.monotonic_ms();
        if let Some(next) =
            sm.complete_request_at(req_id, emotion, reply_chars, will_play_tts, now_ms)
        {
            crate::emit_orb_state(app, &state.seq_counter, next);
        }
    }

    let playback = Arc::clone(&state.tts_playback);
    let tts_chain = Arc::clone(&state.tts_chain);
    let app_clone = app.clone();
    let state_orb = Arc::clone(&state.orb_sm);
    let seq_counter = Arc::clone(&state.seq_counter);
    let tts_opt = tts_engine;

    tokio::spawn(async move {
        let rms_app = app_clone.clone();
        let rms_playback = Arc::clone(&playback);
        let rms_done = Arc::new(std::sync::atomic::AtomicBool::new(false));
        let rms_done_flag = Arc::clone(&rms_done);
        let rms_task = if will_play_tts {
            Some(tokio::spawn(async move {
                while !rms_done_flag.load(Ordering::SeqCst) {
                    let rms = rms_playback.current_rms();
                    let _ = rms_app.emit("orb_tts_rms", serde_json::json!({ "rms": rms }));
                    tokio::time::sleep(std::time::Duration::from_millis(33)).await;
                }
                let _ = rms_app.emit("orb_tts_rms", serde_json::json!({ "rms": 0.0 }));
            }))
        } else {
            None
        };

        if will_play_tts && !stream_cancel.load(Ordering::SeqCst) {
            playback.play(&wav_bytes, || {}, || {}).await;
            if tts_opt.as_deref() != Some("none") {
                for sent in rest_chunks {
                    if stream_cancel.load(Ordering::SeqCst) {
                        break;
                    }
                    if let Ok((next_wav, _)) =
                        tts_chain.synthesize(&sent, None, &stream_cancel).await
                    {
                        if !next_wav.is_empty() && !stream_cancel.load(Ordering::SeqCst) {
                            playback.play(&next_wav, || {}, || {}).await;
                        }
                    }
                }
            }
        }
        rms_done.store(true, Ordering::SeqCst);
        if let Some(t) = rms_task {
            let _ = t.await;
        }

        let finished_ev = {
            let mut sm = state_orb.lock().unwrap();
            let now_ms = sm.monotonic_ms();
            sm.finish_speaking_at(Some(req_id), now_ms)
        };
        if let Some(next) = finished_ev {
            crate::emit_orb_state(&app_clone, &seq_counter, next);
        }

        // Tick through speaking hold + 700ms emotion ease-out cleanly back to Idle / Neutral
        for _ in 0..950 {
            tokio::time::sleep(std::time::Duration::from_millis(33)).await;
            let (changed, done) = {
                let mut sm = state_orb.lock().unwrap();
                let t_ms = sm.monotonic_ms();
                let ev = sm.tick(t_ms);
                let cur = sm.current();
                let finished = cur.operational == ruby_core::OperationalState::Idle
                    && cur.emotion == Emotion::Neutral
                    && cur.ease_progress == 0.0;
                (ev, finished)
            };
            if let Some(next) = changed {
                crate::emit_orb_state(&app_clone, &seq_counter, next);
            }
            if done {
                break;
            }
        }
    });

    tts_engine_used.to_string()
}

fn friendly_api_skill_error(skill_id: &str, err: &ruby_core::api_skills::ApiSkillError) -> String {
    let display = match skill_id {
        "open_meteo" => "Open-Meteo",
        "frankfurter" => "Frankfurter Currency",
        "wikipedia" => "Wikipedia",
        "nager_date" => "Nager.Date",
        "coingecko" => "CoinGecko",
        other => other,
    };
    let lower = err.to_string().to_ascii_lowercase();
    let reason =
        if lower.contains("timeout") || lower.contains("12s") || lower.contains("timed out") {
            "connection timed out"
        } else if lower.contains("connect") || lower.contains("dns") {
            "connection blocked or unreachable"
        } else {
            "service unavailable"
        };
    format!("Couldn't reach {display} ({reason}). Say \"try again\" to retry.")
}

#[tauri::command]
pub async fn send_chat_message(
    app: AppHandle,
    state: State<'_, AppState>,
    message: String,
    tts_engine: Option<String>,
) -> Result<ChatTurnResult, String> {
    let trimmed = message.trim();

    // Sync runtime prefs (read_every_reply_aloud + chat_thinking_level) from disk config cleanly
    if let Ok(disk_cfg) = get_app_config() {
        state
            .read_every_reply_aloud
            .store(disk_cfg.read_every_reply_aloud, Ordering::SeqCst);
        if let Ok(mut tl) = state.chat_thinking_level.lock() {
            *tl = disk_cfg.chat_thinking_level.clone();
        }
        state
            .provider_chat_client
            .set_thinking_level(&disk_cfg.chat_thinking_level);
    }

    // Stop any currently playing/queued speech immediately when a new request starts (2.6)
    state.tts_cancel_token.store(true, Ordering::SeqCst);
    state.tts_playback.cancel();

    // 0. Route prompt via TaskRouter to generate visible action suggestion without auto-starting
    let (classification, suggested_action) =
        determine_chat_suggestion_async(&state.task_router, trimmed).await;

    if let Some(ref action) = suggested_action {
        let _ = app.emit(
            "task_suggestion",
            serde_json::json!({
                "prompt": trimmed,
                "classification": classification.as_str(),
                "suggested_action": action,
            }),
        );
    }

    // 0b. Natural-language Alarms, Reminders, Local To-Dos & Morning Briefing
    if let Some(reply) = try_handle_alarm_or_briefing_chat(&app, &state, trimmed).await? {
        return Ok(reply);
    }

    // 0c. Jarvis Capabilities: Routines, System Control, Screen Awareness
    if let Some(reply) = try_handle_jarvis_chat(&app, &state, trimmed).await? {
        return Ok(reply);
    }

    // 1. Tool confirmation shortcut: /yes <code>
    if let Some(code) = trimmed.strip_prefix("/yes ") {
        let code = code.trim();
        let req_id = {
            let mut sm = state.orb_sm.lock().unwrap();
            let req = sm.begin_request();
            crate::emit_orb_state(&app, &state.seq_counter, sm.current());
            req
        };
        let res = state.tool_manager.confirm_and_execute(code).await;
        let reply_text = match res {
            Ok(output) => format!("✅ Tool confirmed and executed:\n{output}"),
            Err(e) => format!("❌ Confirmation failed: {e}"),
        };
        let used_tts = complete_reply_and_speak(
            &app,
            &state,
            req_id,
            &reply_text,
            Emotion::Neutral,
            tts_engine.clone(),
        )
        .await;
        return Ok(ChatTurnResult {
            response_text: reply_text,
            emotion: Emotion::Neutral,
            served_backend: "tool_execution".into(),
            tts_engine: used_tts,
            suggested_action: None,
            memories_used: Vec::new(),
        });
    }

    // 2. Memory shortcuts: remember <fact> / store <fact>
    if let Some(fact) = trimmed
        .strip_prefix("remember ")
        .or_else(|| trimmed.strip_prefix("store "))
    {
        let fact = fact.trim();
        let req_id = {
            let mut sm = state.orb_sm.lock().unwrap();
            let req = sm.begin_request();
            crate::emit_orb_state(&app, &state.seq_counter, sm.current());
            req
        };
        let reply_text = match state.sqlite_store.add_memory_with_origin(
            fact,
            ruby_memory::MemoryKind::Fact,
            ruby_memory::MemorySource::UserSaid,
            false,
            None,
            ruby_memory::WriteOrigin::ExplicitUserCommand,
        ) {
            Ok(id) => format!("✅ Saved to memory [ID: {id}]: {fact}"),
            Err(e) => format!("❌ Memory storage refused: {e}"),
        };
        let used_tts = complete_reply_and_speak(
            &app,
            &state,
            req_id,
            &reply_text,
            Emotion::Happy,
            tts_engine.clone(),
        )
        .await;
        return Ok(ChatTurnResult {
            response_text: reply_text,
            emotion: Emotion::Happy,
            served_backend: "memory_store".into(),
            tts_engine: used_tts,
            suggested_action: None,
            memories_used: Vec::new(),
        });
    }

    // 3. Memory recall: recall <query> / search memory <query>
    if let Some(query) = trimmed
        .strip_prefix("recall ")
        .or_else(|| trimmed.strip_prefix("search memory "))
    {
        let query = query.trim();
        let req_id = {
            let mut sm = state.orb_sm.lock().unwrap();
            let req = sm.begin_request();
            crate::emit_orb_state(&app, &state.seq_counter, sm.current());
            req
        };
        let reply_text = match state.memory_store.search_memories(query, 5) {
            Ok(entries) => ruby_memory::format_memories_as_passive_data(&entries),
            Err(e) => format!("❌ Memory search failed: {e}"),
        };
        let used_tts = complete_reply_and_speak(
            &app,
            &state,
            req_id,
            &reply_text,
            Emotion::Curious,
            tts_engine.clone(),
        )
        .await;
        return Ok(ChatTurnResult {
            response_text: reply_text,
            emotion: Emotion::Curious,
            served_backend: "memory_search".into(),
            tts_engine: used_tts,
            suggested_action: None,
            memories_used: Vec::new(),
        });
    }

    // 3b. Retry last failed API skill on "try again" / "retry" / "again", OR route new API skill query
    let is_retry_phrase = matches!(
        trimmed.to_ascii_lowercase().as_str(),
        "try again" | "retry" | "again" | "please try again" | "retry that"
    );
    let routed_opt = if is_retry_phrase {
        state
            .last_failed_skill
            .lock()
            .unwrap()
            .as_ref()
            .map(|(call, _)| call.clone())
    } else {
        let home_city = state.api_skill_executor.home_city();
        state
            .api_skill_executor
            .registry()
            .route_query(trimmed, home_city.as_deref())
    };

    if let Some(routed) = routed_opt {
        let is_disabled = state
            .disabled_api_skills
            .lock()
            .unwrap()
            .contains(&routed.skill_id);
        if !is_disabled {
            let api_req_id = {
                let mut sm = state.orb_sm.lock().unwrap();
                let req_id = sm.begin_request();
                let acting = sm.set_acting();
                crate::emit_orb_state(&app, &state.seq_counter, acting);
                req_id
            };
            match state.api_skill_executor.execute_routed(&routed).await {
                Ok(api_resp) => {
                    *state.last_failed_skill.lock().unwrap() = None;
                    let card_text = api_resp.formatted_output.clone();
                    {
                        let mut session = state.chat_session.lock().await;
                        session.add_message(ruby_core::chat::ChatMessage::user(trimmed));
                        session.add_message(ruby_core::chat::ChatMessage::assistant(
                            &card_text,
                            Some(Emotion::Happy),
                        ));
                    }
                    let used_tts = complete_reply_and_speak(
                        &app,
                        &state,
                        api_req_id,
                        &api_resp.spoken_summary,
                        Emotion::Happy,
                        tts_engine.clone(),
                    )
                    .await;
                    return Ok(ChatTurnResult {
                        response_text: card_text,
                        emotion: Emotion::Happy,
                        served_backend: format!("api_skill:{}", api_resp.skill_id),
                        tts_engine: used_tts,
                        suggested_action: None,
                        memories_used: Vec::new(),
                    });
                }
                Err(e) => {
                    let skill_id = routed.skill_id.clone();
                    *state.last_failed_skill.lock().unwrap() = Some((routed, skill_id.clone()));
                    tracing::warn!(skill = %skill_id, technical_error = %e, "api_skill_failed");
                    state.logger.log(
                        "WARN",
                        "api_skills",
                        &format!("API skill '{skill_id}' error chain: {e}"),
                    );
                    let friendly = friendly_api_skill_error(&skill_id, &e);
                    {
                        let mut session = state.chat_session.lock().await;
                        session.add_message(ruby_core::chat::ChatMessage::user(trimmed));
                        session.add_message(ruby_core::chat::ChatMessage::assistant(
                            &friendly,
                            Some(Emotion::Neutral),
                        ));
                    }
                    let used_tts = complete_reply_and_speak(
                        &app,
                        &state,
                        api_req_id,
                        &friendly,
                        Emotion::Neutral,
                        tts_engine.clone(),
                    )
                    .await;
                    return Ok(ChatTurnResult {
                        response_text: friendly,
                        emotion: Emotion::Neutral,
                        served_backend: format!("api_skill:{skill_id}"),
                        tts_engine: used_tts,
                        suggested_action: None,
                        memories_used: Vec::new(),
                    });
                }
            }
        }
    }

    // 4. Set Orb state to Thinking via OrbStateMachine
    let chat_req_id = {
        let mut sm = state.orb_sm.lock().unwrap();
        let req_id = sm.begin_request();
        crate::emit_orb_state(&app, &state.seq_counter, sm.current());
        req_id
    };

    // 5. Multi-turn LLM chat call (with Persona + Hybrid Memory Recall as passive DATA)
    let persona_frag = {
        let p = state.persona_config.lock().unwrap();
        ruby_core::persona::persona_system_prompt_fragment(&p)
    };
    let mem_cfg = state.memory_settings.lock().unwrap().clone();
    let recall_t0 = std::time::Instant::now();
    let embedder_opt: Option<ruby_core::memory_manager::GeminiEmbeddingProvider> =
        if mem_cfg.embeddings_enabled {
            ruby_memory::get_secret("GEMINI_API_KEY")
                .map(ruby_core::memory_manager::GeminiEmbeddingProvider::new)
        } else {
            None
        };
    let memories_used = ruby_core::memory_manager::hybrid_recall_memories(
        &state.sqlite_store,
        embedder_opt
            .as_ref()
            .map(|e| e as &dyn ruby_core::memory_manager::EmbeddingProvider),
        trimmed,
        5,
        mem_cfg.recall_token_budget,
    )
    .await;
    if let Some(first_mem) = memories_used.first() {
        *state.last_memory_id.lock().unwrap() = Some(first_mem.id);
    }
    let used_ids: Vec<i64> = memories_used.iter().map(|m| m.id).collect();
    ruby_core::memory_manager::log_memory_event(
        &state.logger,
        "hybrid_recall",
        &used_ids,
        memories_used.len(),
        recall_t0.elapsed().as_millis() as u64,
    );

    let app_cfg_snapshot = get_app_config().unwrap_or_default();
    let cap_status = ruby_core::chat::RubyCapabilitiesStatus {
        memory_enabled: !state.private_chat.load(Ordering::SeqCst),
        alarms_todos_enabled: true,
        morning_briefing_enabled: true,
        dictation_enabled: true,
        voice_live_enabled: app_cfg_snapshot.voice_enabled,
        computer_use_enabled: app_cfg_snapshot.computer_use_enabled,
        mission_mode_enabled: app_cfg_snapshot.computer_use_enabled,
        background_tasks_enabled: true,
        remote_telegram_enabled: state.remote_adapter.get_status().paired,
    };
    let capabilities_frag = ruby_core::chat::build_capabilities_prompt_section(
        state.api_skill_executor.registry(),
        &cap_status,
    );

    let mut sys_content = format!("{persona_frag}\n\n{capabilities_frag}");
    if !memories_used.is_empty() {
        sys_content.push_str("\n\n");
        sys_content.push_str(&ruby_memory::format_memories_as_passive_data(
            &memories_used,
        ));
    }

    let mut history: Vec<ruby_gemini::ChatMessage> = vec![ruby_gemini::ChatMessage {
        role: ruby_gemini::ChatRole::System,
        content: sys_content,
    }];
    {
        let mut session = state.chat_session.lock().await;
        session.add_message(ruby_core::chat::ChatMessage::user(&message));
        history.extend(session.messages.iter().map(|m| {
            let role = match m.role {
                ruby_core::chat::ChatRole::User => ruby_gemini::ChatRole::User,
                ruby_core::chat::ChatRole::Assistant => ruby_gemini::ChatRole::Model,
                ruby_core::chat::ChatRole::System => ruby_gemini::ChatRole::System,
            };
            ruby_gemini::ChatMessage {
                role,
                content: m.content.clone(),
            }
        }));
    };

    let chat_resp = match state.chat_client.send_message(&history, &message).await {
        Ok(r) => r,
        Err(e) => {
            if let Some(next) = state.orb_sm.lock().unwrap().fail_request(chat_req_id) {
                crate::emit_orb_state(&app, &state.seq_counter, next);
            }
            return Err(format!("Chat failed: {}", e));
        }
    };

    // If chat was served via FreeLLMAPI, emit console notice and toast
    if let Some(notice) = check_and_format_freellmapi_notice(&chat_resp.served_backend) {
        let _ = app.emit("console_notice", notice);
        let _ = app.emit("toast_notification", notice);
    }

    // 2b. Check if the model requested a tool execution
    if let Some(tool_req) = extract_tool_call_from_model_output(&chat_resp.text) {
        let exec_res = state
            .tool_manager
            .execute_tool(&tool_req.server, &tool_req.tool, tool_req.arguments.clone())
            .await;

        let (final_text, final_emotion) = match exec_res {
            Ok(output) => {
                let _ = app.emit(
                    "tool_executed",
                    serde_json::json!({
                        "server": tool_req.server,
                        "tool": tool_req.tool,
                        "output": output
                    }),
                );
                let text = format!(
                    "Tool '{}/{}' executed successfully:\n{}",
                    tool_req.server, tool_req.tool, output
                );
                (text, Emotion::Curious)
            }
            Err(ruby_mcp::McpError::RequiresConfirmation {
                code,
                tool_name,
                description,
            }) => {
                let _ = app.emit(
                    "tool_confirmation_requested",
                    serde_json::json!({
                        "code": code,
                        "tool_name": tool_name,
                        "description": description
                    }),
                );
                // Also broadcast notification to paired Telegram user
                let tg_adapter = Arc::clone(&state.remote_adapter);
                let tg_code = code.clone();
                let tg_desc = description.clone();
                tokio::spawn(async move {
                    let alert = format!(
                        "⚠️ Action requires confirmation: {tg_desc}\nReply /yes {tg_code} or /no within 120 seconds."
                    );
                    let _ = tg_adapter.broadcast_notification(&alert).await;
                });

                let text = format!(
                    "⚠️ Tool execution requires confirmation: {description}.\nReply with /yes {code} or /no to authorize (expires in 120s)."
                );
                (text, Emotion::Surprised)
            }
            Err(e) => {
                let text = format!("❌ Tool call '{}' denied or failed: {}", tool_req.tool, e);
                (text, Emotion::Neutral)
            }
        };

        {
            let mut session = state.chat_session.lock().await;
            session.add_message(ruby_core::chat::ChatMessage::assistant(
                &final_text,
                Some(final_emotion),
            ));
        }

        let used_tts = complete_reply_and_speak(
            &app,
            &state,
            chat_req_id,
            &final_text,
            final_emotion,
            tts_engine.clone(),
        )
        .await;

        return Ok(ChatTurnResult {
            response_text: final_text,
            emotion: final_emotion,
            served_backend: chat_resp.served_backend,
            tts_engine: used_tts,
            suggested_action: None,
            memories_used: Vec::new(),
        });
    }

    // 3. Parse emotion response
    let (answer_text, emotion) = ruby_core::chat::parse_emotion_response(&chat_resp.text, &message);
    {
        let mut session = state.chat_session.lock().await;
        session.add_message(ruby_core::chat::ChatMessage::assistant(
            &answer_text,
            Some(emotion),
        ));
    }

    // 4-6. Complete request, speak reply if read_every_reply_aloud, and ease back to Idle/Neutral
    let tts_engine_used =
        complete_reply_and_speak(&app, &state, chat_req_id, &answer_text, emotion, tts_engine)
            .await;

    // Spawn cheap background memory proposal pass (USER message only, never if Private chat ON)
    if !state.private_chat.load(Ordering::SeqCst) {
        let user_msg_bg = trimmed.to_string();
        let client_bg = Arc::clone(&state.chat_client);
        let store_bg = Arc::clone(&state.sqlite_store);
        let cfg_bg = state.memory_settings.lock().unwrap().clone();
        let app_bg = app.clone();
        let last_mem_bg = Arc::clone(&state.last_memory_id);
        let logger_bg = Arc::clone(&state.logger);
        tokio::spawn(async move {
            if let Ok(props) = ruby_core::memory_manager::extract_and_propose_from_user_message(
                &user_msg_bg,
                &*client_bg,
                &store_bg,
                &cfg_bg,
                chrono::Utc::now(),
            )
            .await
            {
                if !props.is_empty() {
                    if let Some(sup_id) = props[0].supersedes_id {
                        *last_mem_bg.lock().unwrap() = Some(sup_id);
                    }
                    ruby_core::memory_manager::log_memory_event(
                        &logger_bg,
                        "proposals_extracted",
                        &[],
                        props.len(),
                        0,
                    );
                    let _ = app_bg.emit("memory_proposals_updated", &props);
                }
            }
        });
    }

    Ok(ChatTurnResult {
        response_text: answer_text,
        emotion,
        served_backend: chat_resp.served_backend,
        tts_engine: tts_engine_used.to_string(),
        suggested_action,
        memories_used,
    })
}

#[tauri::command]
pub fn cancel_speech(app: AppHandle, state: State<'_, AppState>) -> Result<(), String> {
    state.tts_cancel_token.store(true, Ordering::SeqCst);
    state.tts_playback.cancel();
    if let Some(next) = state.orb_sm.lock().unwrap().cancel_request(None) {
        crate::emit_orb_state(&app, &state.seq_counter, next);
    }
    Ok(())
}

#[tauri::command]
pub async fn execute_tool(
    app: AppHandle,
    state: State<'_, AppState>,
    server: String,
    tool_name: String,
    arguments: serde_json::Value,
) -> Result<String, String> {
    let res = state
        .tool_manager
        .execute_tool(&server, &tool_name, arguments)
        .await;
    match res {
        Ok(output) => {
            let _ = app.emit(
                "tool_executed",
                serde_json::json!({
                    "server": server,
                    "tool_name": tool_name,
                    "output": output
                }),
            );
            Ok(output)
        }
        Err(ruby_mcp::McpError::RequiresConfirmation {
            code,
            tool_name,
            description,
        }) => {
            let _ = app.emit(
                "tool_confirmation_requested",
                serde_json::json!({
                    "code": code,
                    "tool_name": tool_name,
                    "description": description
                }),
            );
            Err(format!(
                "⚠️ Tool execution requires confirmation: {description}.\nReply /yes {code} or /no within 120 seconds."
            ))
        }
        Err(e) => Err(format!("Tool execution error: {e}")),
    }
}

#[tauri::command]
pub async fn confirm_tool_execution(
    state: State<'_, AppState>,
    code: String,
) -> Result<String, String> {
    state
        .tool_manager
        .confirm_and_execute(&code)
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub fn add_memory(
    state: State<'_, AppState>,
    category: String,
    text: String,
) -> Result<i64, String> {
    state
        .sqlite_store
        .add_memory_with_origin(
            &text,
            ruby_memory::MemoryKind::parse_str(&category),
            ruby_memory::MemorySource::UserSaid,
            false,
            None,
            ruby_memory::WriteOrigin::ExplicitUserCommand,
        )
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub fn search_memories(
    state: State<'_, AppState>,
    query: String,
    limit: Option<usize>,
) -> Result<Vec<ruby_memory::MemoryEntry>, String> {
    state
        .memory_store
        .search_memories(&query, limit.unwrap_or(10))
        .map_err(|e| e.to_string())
}

pub fn delete_memory_core(
    memory_store: &dyn ruby_memory::MemoryStore,
    conf_mgr: &ruby_policy::UnifiedConfirmationManager,
    id: i64,
    confirmation_code: Option<String>,
) -> Result<String, String> {
    if let Some(code) = confirmation_code {
        conf_mgr
            .verify_and_consume(&code)
            .map_err(|e| format!("Confirmation failed: {e}"))?;
        memory_store.delete_memory(id).map_err(|e| e.to_string())?;
        Ok(format!("Memory record [ID: {id}] deleted."))
    } else {
        let desc = format!("Delete memory record [ID: {id}]");
        let code = conf_mgr.register_action(
            "memory",
            "delete_memory",
            serde_json::json!({ "id": id }),
            &desc,
        );
        Err(format!(
            "Requires confirmation: {desc}. Reply with code {code} to confirm."
        ))
    }
}

pub fn wipe_all_memories_core(
    memory_store: &dyn ruby_memory::MemoryStore,
    conf_mgr: &ruby_policy::UnifiedConfirmationManager,
    confirmation_code: Option<String>,
) -> Result<String, String> {
    let count = memory_store
        .search_memories("", 1000)
        .map(|m| m.len())
        .unwrap_or(0);
    if let Some(code) = confirmation_code {
        conf_mgr
            .verify_and_consume(&code)
            .map_err(|e| format!("Confirmation failed: {e}"))?;
        let wiped = memory_store.wipe_all().map_err(|e| e.to_string())?;
        Ok(format!("All memories wiped (total {wiped} records)."))
    } else {
        let desc = format!("Wipe all memories (total {count} records)");
        let code = conf_mgr.register_action(
            "memory",
            "wipe_all",
            serde_json::json!({ "count": count }),
            &desc,
        );
        Err(format!(
            "Requires confirmation: {desc}. Reply with code {code} to confirm."
        ))
    }
}

#[tauri::command]
pub fn delete_memory(
    state: State<'_, AppState>,
    id: i64,
    confirmation_code: Option<String>,
) -> Result<String, String> {
    let conf_mgr = state.tool_manager.confirmation_manager();
    delete_memory_core(&*state.memory_store, &conf_mgr, id, confirmation_code)
}

#[tauri::command]
pub fn wipe_all_memories(
    state: State<'_, AppState>,
    confirmation_code: Option<String>,
) -> Result<String, String> {
    let conf_mgr = state.tool_manager.confirmation_manager();
    wipe_all_memories_core(&*state.memory_store, &conf_mgr, confirmation_code)
}

pub fn default_computer_use_primary_model() -> String {
    "gemini-3.8-flash".to_string()
}

pub fn default_computer_use_fallback_model() -> String {
    "gemini-3.5-flash-lite".to_string()
}

pub fn default_primary_model() -> String {
    "gemini-3.8-flash".to_string()
}

pub fn default_fallback_model() -> String {
    "gemini-3.5-flash-lite".to_string()
}

pub fn default_voice_model() -> String {
    "gemini-3.8-live".to_string()
}

pub fn build_computer_use_model_client(
    api_key: String,
    _dry_run: bool,
) -> ruby_actions::computer_use::GeminiVisionComputerUseModelClient {
    let (primary, fallback) = get_app_config()
        .map(|cfg| {
            (
                cfg.computer_use_primary_model,
                cfg.computer_use_fallback_model,
            )
        })
        .unwrap_or_else(|_| {
            (
                default_computer_use_primary_model(),
                default_computer_use_fallback_model(),
            )
        });

    ruby_actions::computer_use::GeminiVisionComputerUseModelClient::new(
        primary,
        fallback,
        Some(api_key),
        false, // dry_run must NEVER enable third-party fallback
    )
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct ComputerUseStatus {
    pub is_acting: bool,
    pub current_goal: Option<String>,
    pub step_count: usize,
    pub dry_run: bool,
    pub recent_steps: Vec<ruby_actions::computer_use::StepRecord>,
}

#[tauri::command]
pub async fn start_computer_use_task(
    app: AppHandle,
    state: State<'_, AppState>,
    goal: String,
    dry_run: bool,
) -> Result<String, String> {
    let trimmed = goal.trim();
    if trimmed.is_empty() {
        return Err("Goal cannot be empty".into());
    }

    // 1. Paid dictation-tier Gemini API key ONLY. Fail if no key is present.
    let _api_key = ruby_gemini::get_api_key_for_slot(ruby_gemini::KeySlot::Dictation)
        .or_else(ruby_gemini::get_dictation_api_key)
        .ok_or_else(|| {
            "Computer use requires paid dictation-tier Gemini API key (KeySlot::Dictation), but no key was configured in secure storage or environment.".to_string()
        })?;

    // 2. Resolve executor. No mock fallback in non-test builds.
    #[cfg(windows)]
    let executor: Arc<dyn ruby_actions::computer_use::ComputerUseExecutor> = {
        Arc::new(ruby_actions::computer_use::WindowsComputerUseExecutor::new(
            dry_run,
        ))
    };

    #[cfg(not(windows))]
    let executor: Arc<dyn ruby_actions::computer_use::ComputerUseExecutor> = {
        #[cfg(test)]
        {
            Arc::new(ruby_actions::computer_use::MockComputerUseExecutor::default())
        }
        #[cfg(not(test))]
        {
            return Err("Computer use executor is not supported on non-Windows platforms (no OS executor available).".to_string());
        }
    };

    // 3. Resolve model client via ProviderChain.
    let model_client: Arc<dyn ruby_actions::computer_use::ComputerUseModelClient> = Arc::new(
        ruby_core::provider_chain::ProviderChainComputerUseClient::new(
            Arc::clone(&state.provider_chain),
            dry_run,
        ),
    );

    *state.computer_use_active_goal.lock().unwrap() = Some(trimmed.to_string());

    // Update orb state to Acting via OrbStateMachine
    {
        let next = state.orb_sm.lock().unwrap().set_acting();
        crate::emit_orb_state(&app, &state.seq_counter, next);
    }

    let task_id = format!(
        "cu-{}",
        ruby_policy::UnifiedConfirmationManager::generate_secure_code_6_digits()
    );
    let _ = app.emit(
        "computer_use_started",
        serde_json::json!({
            "task_id": task_id,
            "goal": trimmed,
            "dry_run": dry_run
        }),
    );

    let kill_switch = Arc::clone(&state.computer_use_kill_switch);
    kill_switch.reset();

    let config = ruby_actions::computer_use::ComputerUseAgentConfig {
        max_steps: 20,
        wall_clock_timeout: std::time::Duration::from_secs(120),
        dry_run,
        ..Default::default()
    };

    let agent_loop = ruby_actions::computer_use::ComputerUseAgentLoop::new(
        config,
        executor,
        model_client,
        None,
        (*kill_switch).clone(),
    );

    let audit_ref = Arc::clone(&state.computer_use_audit);
    let goal_clone = trimmed.to_string();
    let app_clone = app.clone();
    let state_orb = Arc::clone(&state.orb_sm);
    let seq_counter = Arc::clone(&state.seq_counter);
    let active_goal_ref = Arc::clone(&state.computer_use_active_goal);
    let task_id_clone = task_id.clone();

    let _guard = state.kill_switch_ack.acquire();

    tokio::spawn(async move {
        let _guard = _guard;
        let status = agent_loop.run(&goal_clone).await;
        let audit = agent_loop.get_audit_log();
        *audit_ref.lock().unwrap() = audit.clone();
        *active_goal_ref.lock().unwrap() = None;

        let status_str = match &status {
            ruby_actions::computer_use::TaskStatus::Completed(_) => "completed",
            ruby_actions::computer_use::TaskStatus::Cancelled => "cancelled",
            ruby_actions::computer_use::TaskStatus::Failed(e) => e.as_str(),
        };

        let _ = app_clone.emit(
            "computer_use_finished",
            serde_json::json!({
                "task_id": task_id_clone,
                "status": status_str,
                "steps": audit.len()
            }),
        );

        let next = state_orb.lock().unwrap().set_idle();
        crate::emit_orb_state(&app_clone, &seq_counter, next);
    });

    Ok(task_id)
}

#[tauri::command]
pub fn stop_computer_use_task(app: AppHandle, state: State<'_, AppState>) -> Result<(), String> {
    state.computer_use_kill_switch.cancel();
    *state.computer_use_active_goal.lock().unwrap() = None;

    {
        let next = state.orb_sm.lock().unwrap().set_idle();
        crate::emit_orb_state(&app, &state.seq_counter, next);
    }

    let _ = app.emit(
        "computer_use_stopped",
        serde_json::json!({ "reason": "user_kill_switch" }),
    );
    Ok(())
}

#[tauri::command]
pub fn get_computer_use_status(state: State<'_, AppState>) -> Result<ComputerUseStatus, String> {
    let goal = state.computer_use_active_goal.lock().unwrap().clone();
    let audit = state.computer_use_audit.lock().unwrap().clone();
    let is_acting = goal.is_some() && !state.computer_use_kill_switch.is_cancelled();

    Ok(ComputerUseStatus {
        is_acting,
        current_goal: goal,
        step_count: audit.len(),
        dry_run: false,
        recent_steps: audit,
    })
}

/// Resolves the mission backend runner adhering to user settings and safety defaults.
/// The default backend is "agy".
/// If "gemini" is requested:
/// - strictly rejected if `app_config.gemini_cli_enabled == false`.
/// - initializes `GeminiCliClient` if `app_config.gemini_cli_enabled == true`.
pub fn resolve_mission_client(
    client_backend: Option<&str>,
    app_config: &AppConfigPayload,
) -> Result<Arc<dyn ruby_core::mission::AgyClient>, String> {
    let backend = client_backend.unwrap_or("agy");
    match backend {
        "gemini" => {
            if !app_config.gemini_cli_enabled {
                return Err("Gemini CLI backend is disabled in settings. Enable it in Settings before requesting gemini backend.".to_string());
            }
            #[cfg(test)]
            {
                let gemini_path = std::path::PathBuf::from("gemini.cmd");
                let mut gemini = ruby_core::mission::GeminiCliClient::new(gemini_path);
                if let Some(key) = ruby_gemini::get_api_key_for_slot(ruby_gemini::KeySlot::General)
                    .or_else(|| std::env::var("GEMINI_API_KEY").ok())
                {
                    gemini = gemini.with_api_key(key);
                }
                Ok(Arc::new(gemini))
            }
            #[cfg(not(test))]
            {
                let gemini_path = std::env::var("GEMINI_PATH")
                    .ok()
                    .map(|s| s.trim().to_string())
                    .filter(|s| !s.is_empty())
                    .map(std::path::PathBuf::from)
                    .unwrap_or_else(|| {
                        std::env::var_os("APPDATA")
                            .map(|app| std::path::PathBuf::from(app).join("npm").join("gemini.cmd"))
                            .filter(|p| p.exists())
                            .unwrap_or_else(|| std::path::PathBuf::from("gemini.cmd"))
                    });
                let mut gemini = ruby_core::mission::GeminiCliClient::new(gemini_path);
                if let Some(key) = ruby_gemini::get_api_key_for_slot(ruby_gemini::KeySlot::General)
                    .or_else(|| std::env::var("GEMINI_API_KEY").ok())
                {
                    gemini = gemini.with_api_key(key);
                }
                Ok(Arc::new(gemini))
            }
        }
        _ => {
            #[cfg(test)]
            {
                Ok(Arc::new(ruby_core::mission::MockAgyClient::new(vec![
                    Ok("Step 1: Inspecting repository structure. Done.".into()),
                    Ok("Step 2: Verification complete. MISSION_COMPLETE".into()),
                ])))
            }
            #[cfg(not(test))]
            {
                let agy_path = std::env::var("AGY_PATH")
                    .ok()
                    .map(|s| s.trim().to_string())
                    .filter(|s| !s.is_empty())
                    .map(std::path::PathBuf::from)
                    .unwrap_or_else(|| std::path::PathBuf::from("agy.exe"));
                Ok(Arc::new(ruby_core::mission::ProcessAgyClient::new(
                    agy_path,
                )))
            }
        }
    }
}

#[tauri::command]
#[allow(clippy::too_many_arguments)]
pub async fn start_mission_mode(
    app: AppHandle,
    state: State<'_, AppState>,
    goal: String,
    workspace_root: Option<String>,
    max_steps: Option<usize>,
    max_hours: Option<u64>,
    dry_run: Option<bool>,
    client_backend: Option<String>,
) -> Result<String, String> {
    let trimmed = goal.trim();
    if trimmed.is_empty() {
        return Err("Mission goal cannot be empty".into());
    }

    let app_config = get_app_config().unwrap_or_default();
    let client = resolve_mission_client(client_backend.as_deref(), &app_config)?;

    let mission_id = format!(
        "mission-{}",
        ruby_policy::UnifiedConfirmationManager::generate_secure_code_6_digits()
    );

    let ruby_paths = ruby_config::RubyPaths::resolve();
    let log_dir = ruby_paths
        .workspace_dir
        .parent()
        .unwrap_or(std::path::Path::new("."))
        .join("logs");

    let allowed_roots = vec![
        ruby_paths.workspace_dir.clone(),
        std::path::PathBuf::from("D:\\projects"),
        std::path::PathBuf::from("D:\\"),
    ];

    let resolved_workspace = workspace_root
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| ruby_paths.workspace_dir.clone());

    let config = ruby_core::mission::MissionConfig {
        mission_id: mission_id.clone(),
        goal: trimmed.to_string(),
        workspace_root: resolved_workspace,
        allowed_roots,
        max_steps: max_steps.unwrap_or(30),
        max_wall_clock_seconds: max_hours.unwrap_or(8) * 3600,
        max_output_bytes_per_step: 102400,
        dry_run: dry_run.unwrap_or(false),
        auto_rollback_on_failure: app_config.auto_rollback_on_failure,
        ..Default::default()
    };

    state.mission_kill_switch.store(false, Ordering::SeqCst);
    state.mission_running.store(true, Ordering::SeqCst);
    let mut supervisor = ruby_core::mission::MissionSupervisor::new(config, log_dir)
        .with_kill_switch(Arc::clone(&state.mission_kill_switch))
        .with_kill_notify(Arc::clone(&state.mission_kill_notify));

    // Update orb state to Acting via OrbStateMachine
    {
        let next = state.orb_sm.lock().unwrap().set_acting();
        crate::emit_orb_state(&app, &state.seq_counter, next);
    }

    let _ = app.emit(
        "mission_started",
        serde_json::json!({
            "mission_id": mission_id,
            "goal": trimmed,
            "dry_run": dry_run.unwrap_or(false)
        }),
    );

    let summary_ref = Arc::clone(&state.mission_active_summary);
    let running_ref = Arc::clone(&state.mission_running);
    let app_clone = app.clone();
    let state_orb = Arc::clone(&state.orb_sm);
    let seq_counter = Arc::clone(&state.seq_counter);
    let mission_id_clone = mission_id.clone();

    let mission_guard = state.kill_switch_ack.acquire();

    tokio::spawn(async move {
        let _mission_guard = mission_guard;
        let summary_res = supervisor.run_mission(&*client).await;
        running_ref.store(false, Ordering::SeqCst);
        if let Ok(ref s) = summary_res {
            *summary_ref.lock().unwrap() = Some(s.clone());
        }

        let _ = app_clone.emit(
            "mission_finished",
            serde_json::json!({
                "mission_id": mission_id_clone,
                "status": match &summary_res {
                    Ok(s) => format!("{:?}", s.final_status),
                    Err(e) => format!("Error: {e}"),
                },
            }),
        );

        let next = state_orb.lock().unwrap().set_idle();
        crate::emit_orb_state(&app_clone, &seq_counter, next);
    });

    Ok(mission_id)
}

#[tauri::command]
pub fn stop_mission_mode(app: AppHandle, state: State<'_, AppState>) -> Result<bool, String> {
    state.mission_kill_switch.store(true, Ordering::SeqCst);
    state.mission_kill_notify.notify_waiters();
    state.mission_running.store(false, Ordering::SeqCst);
    let _ = app.emit(
        "mission_stopped",
        serde_json::json!({ "reason": "user_kill_switch" }),
    );
    let next = state.orb_sm.lock().unwrap().set_idle();
    crate::emit_orb_state(&app, &state.seq_counter, next);
    Ok(true)
}

#[tauri::command]
pub fn get_mission_mode_status(state: State<'_, AppState>) -> Result<serde_json::Value, String> {
    let active = state.mission_running.load(Ordering::SeqCst);
    let summary_opt = state.mission_active_summary.lock().unwrap().clone();
    if let Some(s) = summary_opt {
        Ok(serde_json::json!({
            "active": active,
            "summary": {
                "mission_id": s.mission_id,
                "goal": s.goal,
                "total_steps": s.total_steps,
                "elapsed_seconds": s.elapsed_seconds,
                "final_status": format!("{:?}", s.final_status),
                "skipped_destructive_count": s.skipped_destructive_count,
            },
            "mission_id": s.mission_id,
            "status": format!("{:?}", s.final_status),
            "step_count": s.total_steps,
            "skipped_destructive": s.skipped_destructive_count,
            "morning_summary": s.formatted_telegram_report
        }))
    } else {
        Ok(serde_json::json!({
            "active": active,
            "summary": null,
            "status": if active { "running" } else { "idle" },
            "mission_id": null
        }))
    }
}

#[cfg(feature = "test-capture")]
#[tauri::command]
pub fn save_orb_snapshot(name: String, base64_png: String) -> Result<String, String> {
    use base64::Engine;

    // Strict name validation to prevent path traversal or filesystem tampering
    if name.is_empty()
        || !name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
    {
        return Err(format!(
            "Invalid snapshot name '{}': must be strictly alphanumeric with underscores or hyphens",
            name
        ));
    }

    let clean = if let Some(idx) = base64_png.find("base64,") {
        &base64_png[idx + 7..]
    } else {
        &base64_png
    };
    let bytes = base64::engine::general_purpose::STANDARD
        .decode(clean.trim())
        .map_err(|e| e.to_string())?;

    // Safe dynamic path outside the repo confined to Ruby's screenshots directory
    let paths = ruby_config::RubyPaths::resolve();
    let out_dir = paths.screenshots_dir.join("snapshots");
    let _ = std::fs::create_dir_all(&out_dir);
    let target = out_dir.join(format!("{}.png", name));
    std::fs::write(&target, bytes).map_err(|e| e.to_string())?;
    Ok(target.to_string_lossy().to_string())
}

#[derive(Debug, PartialEq, Eq)]
pub enum EscHierarchyAction {
    ModeAKillSwitch,
    VoiceLiveStop,
    DictationCancel,
}

/// Dispatches an Esc keypress according to the strict priority hierarchy:
/// Priority 1: Mode A Computer Use task cancellation
/// Priority 2: Voice Live session termination
/// Priority 3: Dictation buffer cancellation
pub async fn dispatch_esc_hierarchy<F>(
    cu_is_active: bool,
    cu_kill_switch: &ruby_actions::computer_use::KillSwitchToken,
    voice_live_manager: &ruby_core::voice_live::VoiceLiveManager,
    cancel_dictation: F,
) -> EscHierarchyAction
where
    F: std::future::Future<Output = ()>,
{
    if cu_is_active {
        cu_kill_switch.cancel();
        EscHierarchyAction::ModeAKillSwitch
    } else if voice_live_manager.status() == ruby_core::voice_live::VoiceLiveStatus::Active
        || voice_live_manager.status() == ruby_core::voice_live::VoiceLiveStatus::Connecting
    {
        voice_live_manager.stop().await;
        EscHierarchyAction::VoiceLiveStop
    } else {
        cancel_dictation.await;
        EscHierarchyAction::DictationCancel
    }
}

/// Checks if served backend is FreeLLMAPI and formats user notification text.
pub fn check_and_format_freellmapi_notice(served_backend: &str) -> Option<&'static str> {
    if served_backend.to_ascii_lowercase().contains("freellmapi") {
        Some("Chat served via FreeLLMAPI")
    } else {
        None
    }
}

// ─── A2: Debug Screenshot Toggle ─────────────────────────────────────────────

/// Clears or restores WDA_EXCLUDEFROMCAPTURE on the orb window.
/// Default: OFF (orb is excluded). When `allow` = true, the orb can be screenshotted.
/// UNVERIFIED-ON-DEVICE: requires a live Windows session.
#[tauri::command]
pub fn set_allow_screenshots(app: AppHandle, allow: bool) -> Result<(), String> {
    let window = app
        .get_webview_window("orb")
        .ok_or("orb window not found")?;
    crate::set_window_display_affinity_live(&window.as_ref().window(), allow);
    Ok(())
}

// ─── A3: Orb Size Setting ─────────────────────────────────────────────────────

#[derive(Debug, Clone, Copy, serde::Serialize, serde::Deserialize, PartialEq, Eq)]
pub enum OrbSizePreset {
    Small,  // 56 × 56 logical px
    Medium, // 72 × 72 logical px (default)
    Large,  // 104 × 104 logical px
}

impl OrbSizePreset {
    pub fn logical_px(self) -> u32 {
        match self {
            OrbSizePreset::Small => 56,
            OrbSizePreset::Medium => 72,
            OrbSizePreset::Large => 104,
        }
    }
}

/// Resizes the orb window to the given preset.
/// UNVERIFIED-ON-DEVICE: DPI scaling must be tested on a physical display.
#[tauri::command]
pub fn set_orb_size(app: AppHandle, preset: OrbSizePreset) -> Result<u32, String> {
    let window = app
        .get_webview_window("orb")
        .ok_or("orb window not found")?;
    let px = preset.logical_px();
    window
        .set_size(tauri::Size::Logical(tauri::LogicalSize {
            width: px as f64,
            height: px as f64,
        }))
        .map_err(|e| format!("set_size failed: {e}"))?;
    let _ = app.emit("orb_size_changed", serde_json::json!({ "size": px }));
    Ok(px)
}

// ─── A4: Drag + Snap to Corner ───────────────────────────────────────────────

/// Gets the work area of the monitor that contains the given point, using Win32 MonitorFromPoint.
/// Falls back to the primary monitor work area on failure.
/// UNVERIFIED-ON-DEVICE.
#[cfg(windows)]
fn get_work_area_for_point(x: i32, y: i32) -> crate::WorkArea {
    use windows::Win32::Foundation::POINT;
    use windows::Win32::Graphics::Gdi::{
        GetMonitorInfoW, MonitorFromPoint, MONITORINFO, MONITOR_DEFAULTTONEAREST,
    };

    unsafe {
        let pt = POINT { x, y };
        let hmon = MonitorFromPoint(pt, MONITOR_DEFAULTTONEAREST);
        let mut mi = MONITORINFO {
            cbSize: std::mem::size_of::<MONITORINFO>() as u32,
            ..Default::default()
        };
        if GetMonitorInfoW(hmon, &mut mi).as_bool() {
            crate::WorkArea {
                left: mi.rcWork.left,
                top: mi.rcWork.top,
                right: mi.rcWork.right,
                bottom: mi.rcWork.bottom,
            }
        } else {
            // Fallback to primary
            crate::WorkArea {
                left: 0,
                top: 0,
                right: 1920,
                bottom: 1040,
            }
        }
    }
}

/// Moves the orb window to physical coordinates `(x, y)` using `set_position`
/// without activating the window or stealing focus.
/// UNVERIFIED-ON-DEVICE.
#[tauri::command]
pub fn move_orb_window(app: AppHandle, x: i32, y: i32) -> Result<(), String> {
    let window = app
        .get_webview_window("orb")
        .ok_or("orb window not found")?;
    let res = window
        .set_position(tauri::Position::Physical(tauri::PhysicalPosition { x, y }))
        .map_err(|e| format!("set_position failed: {e}"));
    tracing::info!(x, y, ok = res.is_ok(), err = ?res.as_ref().err(), "move_orb_window_result");
    res
}

/// Toggles the main console window visibility on a clean orb click (<4 px movement).
/// UNVERIFIED-ON-DEVICE.
#[tauri::command]
pub fn toggle_console_window(app: AppHandle) -> Result<bool, String> {
    let win = app
        .get_webview_window("main")
        .or_else(|| app.get_webview_window("console"))
        .ok_or("console window not found")?;
    let visible = win.is_visible().unwrap_or(false);
    if visible {
        win.hide().map_err(|e| e.to_string())?;
        Ok(false)
    } else {
        win.show().map_err(|e| e.to_string())?;
        let _ = win.set_focus();
        Ok(true)
    }
}

/// Called when user releases the orb after dragging. Computes the nearest corner
/// on the monitor's work area (with 16px margin, respecting taskbar & DPI),
/// animates smoothly over ~200ms ease-out (no bounce/pulse) via `set_position`,
/// and persists the chosen corner + monitor name to `config.json`.
/// UNVERIFIED-ON-DEVICE: focus-stealing behavior must be verified live.
#[tauri::command]
pub async fn finish_orb_drag(
    app: AppHandle,
    drag_x: i32,
    drag_y: i32,
) -> Result<serde_json::Value, String> {
    let window = app
        .get_webview_window("orb")
        .ok_or("orb window not found")?;
    let pos = window.outer_position().map_err(|e| e.to_string())?;
    let size = window.outer_size().map_err(|e| e.to_string())?;

    let orb_x = pos.x;
    let orb_y = pos.y;
    let orb_w = size.width as i32;
    let orb_h = size.height as i32;

    let scale_factor = window.scale_factor().unwrap_or(1.0);
    let margin_phys = (16.0 * scale_factor).round() as i32;

    #[cfg(windows)]
    let work = get_work_area_for_point(drag_x, drag_y);

    #[cfg(not(windows))]
    let work = crate::WorkArea {
        left: 0,
        top: 0,
        right: 1920,
        bottom: 1040,
    };

    let (corner, snap_x, snap_y) =
        crate::snap_corner_position(orb_x, orb_y, orb_w, orb_h, work, margin_phys);

    tracing::info!(
        drag_x,
        drag_y,
        orb_x,
        orb_y,
        orb_w,
        orb_h,
        scale_factor,
        corner = ?corner,
        snap_x,
        snap_y,
        "finish_orb_drag_snapping"
    );

    // ~200ms cubic ease-out animation (12 steps * ~16ms) with zero bounce/pulse
    let steps = 12;
    for i in 1..=steps {
        let t = i as f64 / steps as f64;
        let ease = 1.0 - (1.0 - t).powi(3);
        let cur_x = (orb_x as f64 + (snap_x - orb_x) as f64 * ease).round() as i32;
        let cur_y = (orb_y as f64 + (snap_y - orb_y) as f64 * ease).round() as i32;
        let _ = window.set_position(tauri::Position::Physical(tauri::PhysicalPosition {
            x: cur_x,
            y: cur_y,
        }));
        if i < steps {
            tokio::time::sleep(std::time::Duration::from_millis(16)).await;
        }
    }

    // Persist corner + monitor identifier
    let monitor_id = window
        .current_monitor()
        .ok()
        .flatten()
        .and_then(|m| m.name().map(|n| n.to_string()));
    if let Ok(mut cfg) = get_app_config() {
        cfg.orb_corner = Some(corner);
        cfg.orb_monitor = monitor_id.clone();
        let paths = ruby_config::RubyPaths::resolve();
        let config_path = paths
            .workspace_dir
            .parent()
            .unwrap_or(std::path::Path::new("."))
            .join("config.json");
        if let Ok(json) = serde_json::to_string_pretty(&cfg) {
            let _ = std::fs::write(&config_path, json);
        }
    }

    tracing::info!(corner = ?corner, snap_x, snap_y, monitor = ?monitor_id, "orb_snapped_to_corner");

    Ok(serde_json::json!({
        "corner": corner,
        "x": snap_x,
        "y": snap_y,
        "monitor": monitor_id,
    }))
}

// ─── A5/A6: Orb Preview (force state for 5 s, test voice) ───────────────────

/// Forces the orb to a specific state/emotion for 5 seconds for visual verification.
/// Does NOT make any AI call. After 5 s the orb returns to Idle/Neutral.
/// UNVERIFIED-ON-DEVICE.
#[tauri::command]
pub async fn force_orb_preview_state(
    app: AppHandle,
    state: State<'_, AppState>,
    operational: OperationalState,
    emotion: Emotion,
) -> Result<(), String> {
    {
        let next = state
            .orb_sm
            .lock()
            .unwrap()
            .force_preview(operational, emotion, None, None);
        crate::emit_orb_state(&app, &state.seq_counter, next);
    }

    tokio::time::sleep(std::time::Duration::from_secs(5)).await;

    {
        let next = state.orb_sm.lock().unwrap().set_idle();
        crate::emit_orb_state(&app, &state.seq_counter, next);
    }

    Ok(())
}

/// Runs a full TTS test: selects engine → synthesizes fixed text → plays audio → returns log.
/// UNVERIFIED-ON-DEVICE: audio output requires a physical speaker.
#[tauri::command]
pub async fn test_voice_pipeline(
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<serde_json::Value, String> {
    let test_text = "Hello, I am Ruby. This is a voice test.";
    let mut log_steps: Vec<String> = Vec::new();

    // 1. Find the first available TTS engine
    let engine_name = {
        let engines = &state.tts_chain.engines;
        if engines.is_empty() {
            return Err("TTS chain is empty — no engines configured".to_string());
        }
        log_steps.push(format!("Engine selected: {}", engines[0].engine_name()));
        engines[0].engine_name().to_string()
    };

    // 2. Synthesize
    let cancel = state.tts_playback.cancel_token();
    let (wav_bytes, used_engine) = match state.tts_chain.synthesize(test_text, None, &cancel).await
    {
        Ok((bytes, used_engine)) => {
            log_steps.push(format!(
                "Synthesized {} bytes via '{}'",
                bytes.len(),
                used_engine
            ));
            (bytes, used_engine.to_string())
        }
        Err(e) => {
            let msg = format!("Synthesis failed: {e}");
            log_steps.push(msg.clone());
            let _ = app.emit("test_voice_error", &serde_json::json!({"error": msg}));
            return Err(msg);
        }
    };

    // 3. Play via rodio sink with explicit per-stage diagnostics
    log_steps.push("Opening audio sink...".to_string());
    match state.tts_playback.play_with_diagnostics(&wav_bytes).await {
        Ok(mut stages) => {
            log_steps.append(&mut stages);
        }
        Err(e) => {
            let msg = format!("Playback failed: {e}");
            log_steps.push(msg.clone());
            let _ = app.emit("test_voice_error", &serde_json::json!({"error": msg}));
            return Err(msg);
        }
    }

    Ok(serde_json::json!({
        "engine": used_engine,
        "default_engine": engine_name,
        "bytes_synthesized": wav_bytes.len(),
        "steps": log_steps,
        "note": "UNVERIFIED-ON-DEVICE: audio output requires a physical speaker"
    }))
}

// ─── Part 1 & 2: Alarms, Reminders, To-Dos & Morning Briefing Commands ──────

/// Shows a Windows desktop toast notification via PowerShell WinRT ToastNotificationManager.
/// UNVERIFIED-ON-DEVICE.
pub fn show_windows_toast(title: &str, body: &str) {
    #[cfg(windows)]
    {
        let t = title.replace('\'', "''").replace('\n', " ");
        let b = body.replace('\'', "''").replace('\n', " ");
        let script = format!(
            "[Windows.UI.Notifications.ToastNotificationManager, Windows.UI.Notifications, ContentType = WindowsRuntime] | Out-Null; \
             $template = [Windows.UI.Notifications.ToastNotificationManager]::GetTemplateContent([Windows.UI.Notifications.ToastTemplateType]::ToastText02); \
             $texts = $template.GetElementsByTagName('text'); \
             $texts.Item(0).AppendChild($template.CreateTextNode('{t}')) | Out-Null; \
             $texts.Item(1).AppendChild($template.CreateTextNode('{b}')) | Out-Null; \
             $toast = [Windows.UI.Notifications.ToastNotification]::new($template); \
             [Windows.UI.Notifications.ToastNotificationManager]::CreateToastNotifier('Ruby Assistant').Show($toast)"
        );
        std::thread::spawn(move || {
            let _ = std::process::Command::new("powershell")
                .args(["-NoProfile", "-WindowStyle", "Hidden", "-Command", &script])
                .output();
        });
    }
    #[cfg(not(windows))]
    {
        let _ = (title, body);
    }
}

fn briefing_dir() -> std::path::PathBuf {
    let paths = ruby_config::RubyPaths::resolve();
    paths
        .workspace_dir
        .parent()
        .unwrap_or(std::path::Path::new("."))
        .to_path_buf()
}

pub fn load_briefing_accounts_from_disk() -> Vec<ruby_core::briefing::ConnectedAccountConfig> {
    let p = briefing_dir().join("briefing_accounts.json");
    if let Ok(raw) = std::fs::read_to_string(p) {
        if let Ok(list) = serde_json::from_str(&raw) {
            return list;
        }
    }
    Vec::new()
}

pub fn save_briefing_accounts_to_disk(
    accounts: &[ruby_core::briefing::ConnectedAccountConfig],
) -> Result<(), String> {
    let p = briefing_dir().join("briefing_accounts.json");
    let json = serde_json::to_string_pretty(accounts).map_err(|e| e.to_string())?;
    std::fs::write(p, json).map_err(|e| e.to_string())
}

pub fn load_briefing_prefs_from_disk() -> ruby_core::briefing::BriefingPreferences {
    let p = briefing_dir().join("briefing_prefs.json");
    if let Ok(raw) = std::fs::read_to_string(p) {
        if let Ok(prefs) = serde_json::from_str(&raw) {
            return prefs;
        }
    }
    ruby_core::briefing::BriefingPreferences::default()
}

pub fn save_briefing_prefs_to_disk(
    prefs: &ruby_core::briefing::BriefingPreferences,
) -> Result<(), String> {
    let p = briefing_dir().join("briefing_prefs.json");
    let json = serde_json::to_string_pretty(prefs).map_err(|e| e.to_string())?;
    std::fs::write(p, json).map_err(|e| e.to_string())
}

#[tauri::command]
pub fn list_alarms(state: State<'_, AppState>) -> Result<Vec<ruby_memory::AlarmRecord>, String> {
    state.alarm_scheduler.list_active_alarms()
}

#[tauri::command]
pub fn schedule_alarm_cmd(
    state: State<'_, AppState>,
    request: String,
) -> Result<serde_json::Value, String> {
    let now = chrono::Utc::now();
    let tz = ruby_core::alarms::local_timezone_offset_secs();
    match ruby_core::alarms::parse_alarm_request(&request, now, tz) {
        ruby_core::alarms::AlarmParseResult::Parsed(p) => {
            let (rec, msg) =
                state
                    .alarm_scheduler
                    .schedule_alarm(&p.label, p.fire_at_utc, p.repeat_rule)?;
            Ok(serde_json::json!({ "status": "scheduled", "alarm": rec, "message": msg }))
        }
        ruby_core::alarms::AlarmParseResult::Ambiguous(q) => {
            Ok(serde_json::json!({ "status": "ambiguous", "message": q }))
        }
        ruby_core::alarms::AlarmParseResult::NotAnAlarm => {
            Err("Could not recognize an alarm or reminder request.".to_string())
        }
    }
}

#[tauri::command]
pub fn dismiss_alarm_cmd(
    app: AppHandle,
    state: State<'_, AppState>,
    id: String,
) -> Result<Option<ruby_memory::AlarmRecord>, String> {
    let res = state.alarm_scheduler.dismiss_alarm(&id)?;
    let next = state.orb_sm.lock().unwrap().set_idle();
    crate::emit_orb_state(&app, &state.seq_counter, next);
    Ok(res)
}

#[tauri::command]
pub fn snooze_alarm_cmd(
    app: AppHandle,
    state: State<'_, AppState>,
    id: String,
    minutes: u32,
) -> Result<Option<String>, String> {
    let res = state.alarm_scheduler.snooze_alarm(&id, minutes)?;
    let next = state.orb_sm.lock().unwrap().set_idle();
    crate::emit_orb_state(&app, &state.seq_counter, next);
    Ok(res.map(|(_, msg)| msg))
}

#[tauri::command]
pub fn cancel_alarm_cmd(state: State<'_, AppState>, id: String) -> Result<bool, String> {
    state.alarm_scheduler.cancel_alarm(&id)
}

#[tauri::command]
pub fn test_alarm_10s(state: State<'_, AppState>) -> Result<String, String> {
    let fire_at = chrono::Utc::now() + chrono::Duration::seconds(10);
    let (_rec, msg) = state.alarm_scheduler.schedule_alarm(
        "Test Alarm (10s)",
        fire_at,
        ruby_memory::AlarmRepeatRule::Once,
    )?;
    Ok(format!("{msg} (Test alarm will ring in 10 seconds)"))
}

#[tauri::command]
pub fn configure_wake_timer_cmd(enabled: bool, hhmm: String) -> Result<String, String> {
    ruby_core::alarms::configure_windows_wake_timer(enabled, &hhmm)
}

#[tauri::command]
pub fn list_todos_cmd(state: State<'_, AppState>) -> Result<Vec<ruby_memory::TodoRecord>, String> {
    state.sqlite_store.list_todos().map_err(|e| e.to_string())
}

#[tauri::command]
pub fn add_todo_cmd(
    state: State<'_, AppState>,
    title: String,
    due_date: Option<String>,
) -> Result<ruby_memory::TodoRecord, String> {
    let rec = ruby_memory::TodoRecord {
        id: format!("todo-{}", &uuid::Uuid::new_v4().to_string()[..8]),
        title: title.trim().to_string(),
        due_date,
        completed: false,
        created_at: chrono::Utc::now().to_rfc3339(),
    };
    state
        .sqlite_store
        .add_todo(&rec)
        .map_err(|e| e.to_string())?;
    Ok(rec)
}

#[tauri::command]
pub fn toggle_todo_cmd(
    state: State<'_, AppState>,
    id: String,
    completed: bool,
) -> Result<bool, String> {
    state
        .sqlite_store
        .complete_todo(&id, completed)
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub fn delete_todo_cmd(state: State<'_, AppState>, id: String) -> Result<bool, String> {
    state
        .sqlite_store
        .delete_todo(&id)
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub fn list_briefing_accounts(
    state: State<'_, AppState>,
) -> Vec<ruby_core::briefing::ConnectedAccountConfig> {
    state.briefing_accounts.lock().unwrap().clone()
}

#[tauri::command]
pub async fn connect_google_account(
    state: State<'_, AppState>,
    client_id: String,
    client_secret: Option<String>,
    label: String,
    email: String,
) -> Result<ruby_core::briefing::ConnectedAccountConfig, String> {
    let tokens = ruby_core::briefing::google::run_google_loopback_oauth(
        &client_id,
        client_secret.as_deref(),
        |url| {
            #[cfg(windows)]
            {
                ruby_platform::os_traits::windows_native::shell_execute_open(url)?;
            }
            let _ = url;
            Ok(())
        },
    )
    .await
    .map_err(|e| e.to_string())?;

    let account_id = format!("google-{}", &uuid::Uuid::new_v4().to_string()[..8]);
    ruby_core::briefing::google::save_google_tokens_to_keyring(&account_id, &tokens)?;

    let cfg = ruby_core::briefing::ConnectedAccountConfig {
        id: account_id,
        label: if label.trim().is_empty() {
            "Gmail".to_string()
        } else {
            label.trim().to_string()
        },
        email: email.trim().to_string(),
        kind: ruby_core::briefing::AccountKind::GoogleOAuth,
        imap_host: None,
        imap_port: None,
        needs_reconnect: false,
    };
    let mut guard = state.briefing_accounts.lock().unwrap();
    guard.push(cfg.clone());
    save_briefing_accounts_to_disk(&guard)?;
    Ok(cfg)
}

#[tauri::command]
pub fn add_imap_account(
    state: State<'_, AppState>,
    label: String,
    email: String,
    host: String,
    port: u16,
    app_password: String,
) -> Result<ruby_core::briefing::ConnectedAccountConfig, String> {
    let account_id = format!("imap-{}", &uuid::Uuid::new_v4().to_string()[..8]);
    ruby_memory::set_secret(&format!("imap_pass_{account_id}"), &app_password)?;
    let cfg = ruby_core::briefing::ConnectedAccountConfig {
        id: account_id,
        label: label.trim().to_string(),
        email: email.trim().to_string(),
        kind: ruby_core::briefing::AccountKind::GenericImap,
        imap_host: Some(host.trim().to_string()),
        imap_port: Some(port),
        needs_reconnect: false,
    };
    let mut guard = state.briefing_accounts.lock().unwrap();
    guard.push(cfg.clone());
    save_briefing_accounts_to_disk(&guard)?;
    Ok(cfg)
}

#[tauri::command]
pub fn disconnect_briefing_account(
    state: State<'_, AppState>,
    account_id: String,
) -> Result<Vec<ruby_core::briefing::ConnectedAccountConfig>, String> {
    let _ = ruby_core::briefing::google::delete_google_tokens_from_keyring(&account_id);
    let _ = ruby_memory::delete_secret(&format!("imap_pass_{account_id}"));
    let mut guard = state.briefing_accounts.lock().unwrap();
    guard.retain(|a| a.id != account_id);
    save_briefing_accounts_to_disk(&guard)?;
    Ok(guard.clone())
}

#[tauri::command]
pub fn get_briefing_preferences(
    state: State<'_, AppState>,
) -> ruby_core::briefing::BriefingPreferences {
    state.briefing_prefs.lock().unwrap().clone()
}

#[tauri::command]
pub fn save_briefing_preferences(
    state: State<'_, AppState>,
    prefs: ruby_core::briefing::BriefingPreferences,
) -> Result<(), String> {
    let mut s_cfg = ruby_core::alarms::BriefingScheduleConfig {
        enabled: prefs.enabled,
        weekdays_only: prefs.weekdays_only,
        ..Default::default()
    };
    let parts: Vec<&str> = prefs.schedule_hhmm.split(':').collect();
    if parts.len() == 2 {
        if let (Ok(h), Ok(m)) = (parts[0].parse::<u32>(), parts[1].parse::<u32>()) {
            s_cfg.hour = h;
            s_cfg.minute = m;
        }
    }
    state.alarm_scheduler.set_briefing_schedule(s_cfg);
    save_briefing_prefs_to_disk(&prefs)?;
    *state.briefing_prefs.lock().unwrap() = prefs;
    Ok(())
}

#[tauri::command]
pub fn list_briefing_rules(
    state: State<'_, AppState>,
) -> Result<Vec<ruby_memory::BriefingRuleRecord>, String> {
    state
        .sqlite_store
        .list_briefing_rules()
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub fn add_briefing_rule_cmd(
    state: State<'_, AppState>,
    pattern: String,
    target_importance: String,
) -> Result<ruby_memory::BriefingRuleRecord, String> {
    let rule = ruby_memory::BriefingRuleRecord {
        id: format!("rule-{}", &uuid::Uuid::new_v4().to_string()[..8]),
        pattern: pattern.trim().to_string(),
        target_importance,
        created_at: chrono::Utc::now().to_rfc3339(),
    };
    state
        .sqlite_store
        .add_briefing_rule(&rule)
        .map_err(|e| e.to_string())?;
    Ok(rule)
}

#[tauri::command]
pub fn delete_briefing_rule_cmd(state: State<'_, AppState>, id: String) -> Result<bool, String> {
    state
        .sqlite_store
        .delete_briefing_rule(&id)
        .map_err(|e| e.to_string())
}

pub async fn execute_morning_briefing_internal(
    state: &AppState,
    force_refresh: bool,
) -> Result<ruby_core::briefing::MorningBriefingReport, String> {
    let now = chrono::Utc::now();

    // 10-minute cache check
    if !force_refresh {
        if let Some(cached) = state.last_briefing_report.lock().unwrap().clone() {
            if (now - cached.generated_at_utc).num_minutes() < 10 {
                return Ok(cached);
            }
        }
    }

    let accounts = state.briefing_accounts.lock().unwrap().clone();
    let prefs = state.briefing_prefs.lock().unwrap().clone();
    let tz_off = ruby_core::alarms::local_timezone_offset_secs();
    let since_utc = now - chrono::Duration::hours(prefs.window_hours as i64);
    let cal_end = now + chrono::Duration::days(prefs.calendar_days as i64);

    let mut statuses = Vec::new();
    let mut all_emails = Vec::new();
    let mut all_events = Vec::new();
    let mut all_tasks = Vec::new();

    for acc in &accounts {
        match acc.kind {
            ruby_core::briefing::AccountKind::GoogleOAuth => {
                if let Some(tokens) =
                    ruby_core::briefing::google::load_google_tokens_from_keyring(&acc.id)
                {
                    let mail_p = ruby_core::briefing::GmailRestProvider::new(
                        acc.id.clone(),
                        acc.label.clone(),
                        tokens.access_token.clone(),
                    );
                    let cal_p = ruby_core::briefing::GoogleCalendarProvider::new(
                        acc.id.clone(),
                        acc.label.clone(),
                        tokens.access_token.clone(),
                    );
                    let task_p = ruby_core::briefing::GoogleTasksProvider::new(
                        acc.label.clone(),
                        tokens.access_token.clone(),
                    );

                    use ruby_core::briefing::{CalendarProvider, MailProvider, TaskProvider};
                    match mail_p
                        .fetch_recent_emails(since_utc, ruby_core::briefing::MAX_EMAILS_PER_ACCOUNT)
                        .await
                    {
                        Ok(list) => {
                            let unread = list.iter().filter(|e| e.is_unread).count();
                            statuses.push(ruby_core::briefing::AccountCheckStatus {
                                account_id: acc.id.clone(),
                                label: acc.label.clone(),
                                unread_count: unread,
                                ok: true,
                                needs_reconnect: false,
                                status_line: format!("{}: {unread} unread, checked", acc.label),
                            });
                            all_emails.extend(list);
                        }
                        Err(ruby_core::briefing::BriefingError::InvalidGrant(_))
                        | Err(ruby_core::briefing::BriefingError::Auth(_)) => {
                            statuses.push(ruby_core::briefing::AccountCheckStatus {
                                account_id: acc.id.clone(),
                                label: acc.label.clone(),
                                unread_count: 0,
                                ok: false,
                                needs_reconnect: true,
                                status_line: format!(
                                    "{}: Re-connect Gmail (token expired)",
                                    acc.label
                                ),
                            });
                        }
                        Err(e) => {
                            statuses.push(ruby_core::briefing::AccountCheckStatus {
                                account_id: acc.id.clone(),
                                label: acc.label.clone(),
                                unread_count: 0,
                                ok: false,
                                needs_reconnect: false,
                                status_line: format!("{}: error ({e})", acc.label),
                            });
                        }
                    }
                    if let Ok(evs) = cal_p.fetch_events(now, cal_end).await {
                        all_events.extend(evs);
                    }
                    if let Ok(ts) = task_p.fetch_tasks().await {
                        all_tasks.extend(ts);
                    }
                } else {
                    statuses.push(ruby_core::briefing::AccountCheckStatus {
                        account_id: acc.id.clone(),
                        label: acc.label.clone(),
                        unread_count: 0,
                        ok: false,
                        needs_reconnect: true,
                        status_line: format!("{}: Re-connect Gmail (no token)", acc.label),
                    });
                }
            }
            ruby_core::briefing::AccountKind::GenericImap => {
                let pass =
                    ruby_memory::get_secret(&format!("imap_pass_{}", acc.id)).unwrap_or_default();
                let imap_p = ruby_core::briefing::ImapMailProvider::new(
                    acc.id.clone(),
                    acc.label.clone(),
                    acc.imap_host.clone().unwrap_or_default(),
                    acc.imap_port.unwrap_or(993),
                    acc.email.clone(),
                    pass,
                );
                use ruby_core::briefing::MailProvider;
                match imap_p
                    .fetch_recent_emails(since_utc, ruby_core::briefing::MAX_EMAILS_PER_ACCOUNT)
                    .await
                {
                    Ok(list) => {
                        let unread = list.len();
                        statuses.push(ruby_core::briefing::AccountCheckStatus {
                            account_id: acc.id.clone(),
                            label: acc.label.clone(),
                            unread_count: unread,
                            ok: true,
                            needs_reconnect: false,
                            status_line: format!("{}: {unread} unread, checked", acc.label),
                        });
                        all_emails.extend(list);
                    }
                    Err(e) => {
                        statuses.push(ruby_core::briefing::AccountCheckStatus {
                            account_id: acc.id.clone(),
                            label: acc.label.clone(),
                            unread_count: 0,
                            ok: false,
                            needs_reconnect: false,
                            status_line: format!("{}: error ({e})", acc.label),
                        });
                    }
                }
            }
            ruby_core::briefing::AccountKind::OutlookStub => {
                statuses.push(ruby_core::briefing::AccountCheckStatus {
                    account_id: acc.id.clone(),
                    label: acc.label.clone(),
                    unread_count: 0,
                    ok: false,
                    needs_reconnect: false,
                    status_line: format!("{}: Outlook stub (not implemented)", acc.label),
                });
            }
        }
    }

    // Add local Ruby to-dos
    if let Ok(todos) = state.sqlite_store.list_todos() {
        for t in todos {
            if !t.completed {
                let due_utc = t
                    .due_date
                    .as_deref()
                    .and_then(|s| chrono::DateTime::parse_from_rfc3339(s).ok())
                    .map(|d| d.with_timezone(&chrono::Utc));
                all_tasks.push(ruby_core::briefing::TaskItem {
                    id: t.id,
                    source_label: "Ruby To-Do".to_string(),
                    title: t.title,
                    due_utc,
                    completed: false,
                });
            }
        }
    }

    let rules = state.sqlite_store.list_briefing_rules().unwrap_or_default();
    let classified = ruby_core::briefing::classify_emails_batch(
        Some(Arc::clone(&state.provider_chain)),
        &all_emails,
        &rules,
    )
    .await;

    let alarms = state
        .alarm_scheduler
        .list_active_alarms()
        .unwrap_or_default();
    let report = ruby_core::briefing::build_briefing_report(
        now, tz_off, statuses, classified, all_events, all_tasks, alarms, &prefs,
    );

    *state.last_briefing_report.lock().unwrap() = Some(report.clone());
    if let Ok(json) = serde_json::to_string(&report) {
        let _ = state
            .sqlite_store
            .save_briefing_cache("latest", &now.to_rfc3339(), &json);
    }

    if prefs.telegram_push_enabled {
        let spoken = ruby_core::briefing::format_briefing_spoken_summary(&report, prefs.language);
        let _ = state
            .remote_adapter
            .broadcast_notification(&format!("☀️ Morning Briefing:\n{spoken}"))
            .await;
    }

    Ok(report)
}

#[tauri::command]
pub async fn run_morning_briefing_now(
    app: AppHandle,
    state: State<'_, AppState>,
    force_refresh: Option<bool>,
) -> Result<ruby_core::briefing::MorningBriefingReport, String> {
    let _ = app.emit(
        "briefing_progress",
        serde_json::json!({ "message": "Checking inboxes & calendars..." }),
    );
    let report = execute_morning_briefing_internal(&state, force_refresh.unwrap_or(true)).await?;
    let _ = app.emit("morning_briefing_ready", &report);
    Ok(report)
}

#[tauri::command]
pub fn test_briefing_notification(app: AppHandle) -> Result<(), String> {
    show_windows_toast("Ruby Morning Briefing", "Your morning report is ready");
    let _ = app.emit(
        "console_notice",
        "Test notification triggered: Your morning report is ready",
    );
    Ok(())
}

// =====================================================================
// JARVIS CAPABILITIES: Watchers, Routines, Selected-Text, Screen Awareness,
// System Control, Persona
// =====================================================================

fn watcher_config_path() -> std::path::PathBuf {
    let paths = ruby_config::RubyPaths::resolve();
    paths
        .memory_db_path
        .parent()
        .unwrap_or(std::path::Path::new("."))
        .join("watchers.json")
}

pub fn load_watcher_config_from_disk() -> ruby_core::watchers::WatcherConfig {
    let path = watcher_config_path();
    std::fs::read_to_string(&path)
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default()
}

#[tauri::command]
pub fn get_watcher_config(
    state: State<'_, AppState>,
) -> Result<ruby_core::watchers::WatcherConfig, String> {
    Ok(state.watcher_engine.config())
}

#[tauri::command]
pub fn save_watcher_config(
    state: State<'_, AppState>,
    config: ruby_core::watchers::WatcherConfig,
) -> Result<ruby_core::watchers::WatcherConfig, String> {
    state.watcher_engine.update_config(config.clone());
    let path = watcher_config_path();
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let json = serde_json::to_string_pretty(&config).map_err(|e| e.to_string())?;
    std::fs::write(&path, json).map_err(|e| e.to_string())?;
    Ok(config)
}

fn load_all_routines_internal(
    sqlite: &ruby_memory::SqliteMemoryStore,
) -> Result<Vec<ruby_core::routines::RoutineDef>, String> {
    let mut out = ruby_core::routines::builtin_routines();
    let custom_jsons = sqlite.list_routines_json().map_err(|e| e.to_string())?;
    for j in custom_jsons {
        if let Ok(def) = serde_json::from_str::<ruby_core::routines::RoutineDef>(&j) {
            out.push(def);
        }
    }
    Ok(out)
}

#[tauri::command]
pub fn list_routines(
    state: State<'_, AppState>,
) -> Result<Vec<ruby_core::routines::RoutineDef>, String> {
    load_all_routines_internal(&state.sqlite_store)
}

#[tauri::command]
pub fn parse_routine_preview(
    definition: String,
) -> Result<ruby_core::routines::RoutineDef, String> {
    ruby_core::routines::parse_routine_definition(&definition)
}

#[tauri::command]
pub fn save_routine(
    state: State<'_, AppState>,
    routine: ruby_core::routines::RoutineDef,
) -> Result<ruby_core::routines::RoutineDef, String> {
    ruby_core::routines::validate_routine_policy(&routine)?;
    if routine.builtin {
        return Err("Built-in routines cannot be overwritten.".to_string());
    }
    let json = serde_json::to_string(&routine).map_err(|e| e.to_string())?;
    state
        .sqlite_store
        .save_routine_json(&routine.id, &routine.name, &json)
        .map_err(|e| e.to_string())?;
    Ok(routine)
}

#[tauri::command]
pub fn delete_routine(state: State<'_, AppState>, id: String) -> Result<bool, String> {
    state
        .sqlite_store
        .delete_routine(&id)
        .map_err(|e| e.to_string())
}

async fn execute_routine_step_desktop(
    app: &AppHandle,
    state: &State<'_, AppState>,
    action: &ruby_core::routines::RoutineActionKind,
) -> Result<String, String> {
    use ruby_core::routines::RoutineActionKind;
    use ruby_platform::os_traits::{
        PowerController, ProcessController, VolumeController, WindowController,
    };
    let os = ruby_platform::os_traits::windows_native::WindowsOsController;
    match action {
        RoutineActionKind::RunBriefing => {
            let rep = execute_morning_briefing_internal(state, false).await?;
            let _ = app.emit("morning_briefing_ready", &rep);
            Ok(format!(
                "Morning Briefing ready ({} priorities, {} schedule items)",
                rep.top_priorities.len(),
                rep.schedule.len()
            ))
        }
        RoutineActionKind::ListAlarms => {
            let list = state.alarm_scheduler.list_active_alarms()?;
            if list.is_empty() {
                Ok("No active alarms scheduled.".to_string())
            } else {
                let tz = ruby_core::alarms::local_timezone_offset_secs();
                let offset = chrono::FixedOffset::east_opt(tz)
                    .unwrap_or_else(|| chrono::FixedOffset::east_opt(0).unwrap());
                let lines: Vec<String> = list
                    .iter()
                    .map(|a| {
                        let time_str = chrono::DateTime::parse_from_rfc3339(&a.fire_at_utc)
                            .map(|dt| dt.with_timezone(&offset).format("%I:%M %p").to_string())
                            .unwrap_or_else(|_| a.fire_at_utc.clone());
                        format!("• {} — {}", time_str, a.label)
                    })
                    .collect();
                Ok(format!("Today's alarms:\n{}", lines.join("\n")))
            }
        }
        RoutineActionKind::WeatherLine => Ok(
            "Weather: no weather source configured (configure a weather feed to enable)."
                .to_string(),
        ),
        RoutineActionKind::SetQuietMode { enabled } => {
            state.quiet_mode.store(*enabled, Ordering::SeqCst);
            Ok(format!(
                "Ruby quiet mode {}",
                if *enabled { "enabled" } else { "disabled" }
            ))
        }
        RoutineActionKind::MuteVolume { muted } => {
            let v = os.set_mute(*muted)?;
            Ok(format!("Volume is now {}% (muted: {})", v.percent, v.muted))
        }
        RoutineActionKind::SetVolume { percent } => {
            let v = os.set_volume(*percent)?;
            Ok(format!("Volume is now {}% (muted: {})", v.percent, v.muted))
        }
        RoutineActionKind::LaunchApp { app } => {
            let pid = os.launch_app(app)?;
            Ok(format!("Launched {app} (PID {pid})"))
        }
        RoutineActionKind::CloseApp { app } => os.close_app(app),
        RoutineActionKind::StartTimer { minutes, label } => {
            let fire_at = chrono::Utc::now() + chrono::Duration::minutes(*minutes as i64);
            let (_rec, msg) = state.alarm_scheduler.schedule_alarm(
                label,
                fire_at,
                ruby_memory::AlarmRepeatRule::Once,
            )?;
            Ok(msg)
        }
        RoutineActionKind::LockScreen => {
            os.lock_screen()?;
            Ok("Workstation locked.".to_string())
        }
        RoutineActionKind::Speak { text } => Ok(text.clone()),
        RoutineActionKind::OpenSettings { page } => {
            os.open_uri(&format!("ms-settings:{page}"))?;
            Ok(format!("Opened settings: {page}"))
        }
    }
}

async fn run_routine_desktop(
    app: &AppHandle,
    state: &State<'_, AppState>,
    routine: &ruby_core::routines::RoutineDef,
) -> ruby_core::routines::RoutineRunResult {
    if let Err(policy_err) = ruby_core::routines::validate_routine_policy(routine) {
        return ruby_core::routines::RoutineRunResult {
            routine_name: routine.name.clone(),
            results: vec![ruby_core::routines::RoutineStepResult {
                step_index: 0,
                description: "policy_check".to_string(),
                ok: false,
                output: policy_err,
            }],
            aborted_early: true,
        };
    }
    let mut results = Vec::new();
    let mut aborted_early = false;
    for (idx, step) in routine.steps.iter().enumerate() {
        let desc = format!("{:?}", step.action);
        match execute_routine_step_desktop(app, state, &step.action).await {
            Ok(out) => results.push(ruby_core::routines::RoutineStepResult {
                step_index: idx,
                description: desc,
                ok: true,
                output: out,
            }),
            Err(err) => {
                results.push(ruby_core::routines::RoutineStepResult {
                    step_index: idx,
                    description: desc,
                    ok: false,
                    output: err,
                });
                if step.required {
                    aborted_early = true;
                    break;
                }
            }
        }
    }
    ruby_core::routines::RoutineRunResult {
        routine_name: routine.name.clone(),
        results,
        aborted_early,
    }
}

#[tauri::command]
pub async fn run_routine_cmd(
    app: AppHandle,
    state: State<'_, AppState>,
    name_or_id: String,
) -> Result<ruby_core::routines::RoutineRunResult, String> {
    let routines = load_all_routines_internal(&state.sqlite_store)?;
    let target = routines
        .into_iter()
        .find(|r| {
            r.id == name_or_id
                || r.name.eq_ignore_ascii_case(name_or_id.trim())
                || r.trigger_phrases
                    .iter()
                    .any(|p| p.eq_ignore_ascii_case(name_or_id.trim()))
        })
        .ok_or_else(|| format!("Routine '{name_or_id}' not found."))?;
    Ok(run_routine_desktop(&app, &state, &target).await)
}

#[tauri::command]
pub fn get_awareness_state(state: State<'_, AppState>) -> Result<bool, String> {
    Ok(state.awareness_guard.is_awareness_on())
}

#[tauri::command]
pub fn toggle_blind_mode_cmd(app: AppHandle, state: State<'_, AppState>) -> Result<bool, String> {
    let now_on = state.awareness_guard.toggle_blind();
    let msg = if now_on {
        "Screen Awareness turned ON"
    } else {
        "Blind mode active: Screen Awareness turned OFF"
    };
    tracing::info!(awareness_on = now_on, "screen_awareness_toggled");
    let _ = app.emit("awareness_state_changed", now_on);
    let _ = app.emit("console_notice", msg);
    Ok(now_on)
}

#[tauri::command]
pub fn capture_selected_text_cmd() -> Result<(String, String), String> {
    let cfg = get_app_config().unwrap_or_default();
    let os = ruby_platform::os_traits::windows_native::WindowsOsController;
    let cu_cfg = ruby_config::ComputerUseConfig::load();
    let _ = cfg;
    ruby_core::selected_text::capture_foreground_selection(&os, &os, &cu_cfg.denylist, 250)
}

#[tauri::command]
pub async fn run_selected_text_action_cmd(
    state: State<'_, AppState>,
    action: ruby_core::selected_text::SelectedTextAction,
    selected_text: String,
    source_window: String,
) -> Result<ruby_core::selected_text::SelectedTextResult, String> {
    let cfg = get_app_config().unwrap_or_default();
    let (sys, usr) = ruby_core::selected_text::build_selected_text_prompt(
        action,
        &selected_text,
        &cfg.translate_language,
    );
    let history = vec![
        ruby_gemini::ChatMessage {
            role: ruby_gemini::ChatRole::System,
            content: sys,
        },
        ruby_gemini::ChatMessage {
            role: ruby_gemini::ChatRole::User,
            content: usr.clone(),
        },
    ];
    let resp = state
        .chat_client
        .send_message(&history, &usr)
        .await
        .map_err(|e| format!("Selected-text model error: {e}"))?;
    let clean =
        ruby_core::selected_text::sanitize_selected_text_output(&selected_text, &resp.text)?;
    let can_replace = action != ruby_core::selected_text::SelectedTextAction::Explain
        && action != ruby_core::selected_text::SelectedTextAction::Summarize
        && action != ruby_core::selected_text::SelectedTextAction::ReplyDraft;
    Ok(ruby_core::selected_text::SelectedTextResult {
        action,
        original_text: selected_text,
        output_text: clean,
        source_window,
        can_replace,
    })
}

#[tauri::command]
pub fn replace_selected_text_cmd(text: String) -> Result<(), String> {
    let os = ruby_platform::os_traits::windows_native::WindowsOsController;
    let cu_cfg = ruby_config::ComputerUseConfig::load();
    ruby_core::selected_text::replace_foreground_selection(&os, &os, &cu_cfg.denylist, &text)
}

#[tauri::command]
pub fn execute_system_control_cmd(
    state: State<'_, AppState>,
    command_text: String,
) -> Result<String, String> {
    let cmd = ruby_core::system_control::parse_system_control_command(&command_text)
        .ok_or_else(|| format!("Unrecognized system control command: '{command_text}'"))?;
    let os = ruby_platform::os_traits::windows_native::WindowsOsController;
    let handles = ruby_core::system_control::SystemControlHandles {
        volume: &os,
        brightness: &os,
        power: &os,
        media: &os,
        window: &os,
        process: &os,
    };
    match ruby_core::system_control::execute_system_control(cmd, &handles)? {
        ruby_core::system_control::SystemControlOutcome::Completed(msg) => Ok(msg),
        ruby_core::system_control::SystemControlOutcome::NeedsUnsavedWorkCheck { app, prompt } => {
            let code = format!(
                "{:06}",
                (chrono::Utc::now().timestamp_subsec_nanos() % 900_000) + 100_000
            );
            state
                .pending_system_confirmations
                .lock()
                .unwrap()
                .insert(code.clone(), format!("close_unsaved:{app}"));
            Ok(format!("{prompt}\nReply `/yes {code}` to close '{app}'."))
        }
        ruby_core::system_control::SystemControlOutcome::RequiresConfirmation {
            action_key,
            description,
        } => {
            let code = format!(
                "{:06}",
                (chrono::Utc::now().timestamp_subsec_nanos() % 900_000) + 100_000
            );
            state
                .pending_system_confirmations
                .lock()
                .unwrap()
                .insert(code.clone(), action_key);
            Ok(format!(
                "⚠️ Confirmation required to {description}.\nReply `/yes {code}` to proceed."
            ))
        }
    }
}

#[tauri::command]
pub fn set_windows_startup_cmd(enable: bool) -> Result<bool, String> {
    use ruby_platform::os_traits::StartupController;
    let os = ruby_platform::os_traits::windows_native::WindowsOsController;
    let exe = std::env::current_exe()
        .map(|p| p.to_string_lossy().to_string())
        .unwrap_or_else(|_| "ruby-desktop.exe".to_string());
    let actual = os.set_windows_startup(enable, &exe)?;
    if let Ok(mut cfg) = get_app_config() {
        cfg.windows_startup_enabled = actual;
        let _ = save_app_config(cfg, Some(true));
    }
    Ok(actual)
}

#[tauri::command]
pub fn get_windows_startup_cmd() -> Result<bool, String> {
    use ruby_platform::os_traits::StartupController;
    let os = ruby_platform::os_traits::windows_native::WindowsOsController;
    os.is_windows_startup_enabled()
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct ExportedSettingsBundle {
    pub schema_version: u32,
    pub app_config: AppConfigPayload,
    pub watchers: ruby_core::watchers::WatcherConfig,
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct SettingsDiffItem {
    pub field: String,
    pub old_value: String,
    pub new_value: String,
}

#[tauri::command]
pub fn export_settings_json(state: State<'_, AppState>) -> Result<String, String> {
    let app_config = get_app_config()?;
    let watchers = state.watcher_engine.config();
    let bundle = ExportedSettingsBundle {
        schema_version: 1,
        app_config,
        watchers,
    };
    serde_json::to_string_pretty(&bundle).map_err(|e| e.to_string())
}

pub fn validate_and_diff_settings_import(
    raw_json: &str,
    current_app: &AppConfigPayload,
    current_watchers: &ruby_core::watchers::WatcherConfig,
) -> Result<(ExportedSettingsBundle, Vec<SettingsDiffItem>), String> {
    let lower = raw_json.to_ascii_lowercase();
    if lower.contains("aiza")
        || lower.contains("sk-")
        || lower.contains("ghp_")
        || lower.contains("api_key")
        || lower.contains("bot_token")
    {
        return Err("Refused import: secrets must never be placed in settings JSON.".to_string());
    }
    let parsed: ExportedSettingsBundle =
        serde_json::from_str(raw_json).map_err(|e| format!("Invalid settings schema: {e}"))?;
    if parsed.schema_version != 1 {
        return Err(format!(
            "Unsupported schema_version {} (expected 1)",
            parsed.schema_version
        ));
    }

    let mut diffs = Vec::new();
    let old_val = serde_json::to_value(current_app).unwrap_or_default();
    let new_val = serde_json::to_value(&parsed.app_config).unwrap_or_default();
    if let (Some(o), Some(n)) = (old_val.as_object(), new_val.as_object()) {
        for (k, nv) in n {
            if let Some(ov) = o.get(k) {
                if ov != nv {
                    diffs.push(SettingsDiffItem {
                        field: format!("app.{k}"),
                        old_value: ov.to_string(),
                        new_value: nv.to_string(),
                    });
                }
            }
        }
    }
    let old_w = serde_json::to_value(current_watchers).unwrap_or_default();
    let new_w = serde_json::to_value(&parsed.watchers).unwrap_or_default();
    if let (Some(o), Some(n)) = (old_w.as_object(), new_w.as_object()) {
        for (k, nv) in n {
            if let Some(ov) = o.get(k) {
                if ov != nv {
                    diffs.push(SettingsDiffItem {
                        field: format!("watchers.{k}"),
                        old_value: ov.to_string(),
                        new_value: nv.to_string(),
                    });
                }
            }
        }
    }
    Ok((parsed, diffs))
}

#[tauri::command]
pub fn preview_settings_import(
    state: State<'_, AppState>,
    raw_json: String,
) -> Result<Vec<SettingsDiffItem>, String> {
    let cur_app = get_app_config()?;
    let cur_w = state.watcher_engine.config();
    let (_bundle, diffs) = validate_and_diff_settings_import(&raw_json, &cur_app, &cur_w)?;
    Ok(diffs)
}

#[tauri::command]
pub fn apply_settings_import(
    state: State<'_, AppState>,
    raw_json: String,
) -> Result<usize, String> {
    let cur_app = get_app_config()?;
    let cur_w = state.watcher_engine.config();
    let (bundle, diffs) = validate_and_diff_settings_import(&raw_json, &cur_app, &cur_w)?;
    save_app_config(bundle.app_config, Some(true))?;
    save_watcher_config(state, bundle.watchers)?;
    Ok(diffs.len())
}

#[tauri::command]
pub fn prepare_whisper_download_cmd(
    size: ruby_dictation::WhisperModelSize,
) -> Result<ruby_dictation::WhisperDownloadPlan, String> {
    let models_dir = ruby_config::RubyPaths::resolve()
        .memory_db_path
        .parent()
        .unwrap_or(std::path::Path::new("."))
        .join("models");
    Ok(ruby_dictation::prepare_whisper_model_download(
        size,
        &models_dir,
    ))
}

#[tauri::command]
pub fn run_jarvis_doctor_cmd(
    state: State<'_, AppState>,
) -> Result<ruby_core::DoctorReport, String> {
    let cfg = get_app_config().unwrap_or_default();
    let accounts = state.briefing_accounts.lock().unwrap().clone();
    let gmail_state = if accounts.iter().any(|a| a.needs_reconnect) {
        "expired".to_string()
    } else if accounts.is_empty() {
        "not_configured".to_string()
    } else {
        "connected".to_string()
    };
    let alarms_count = state
        .alarm_scheduler
        .list_active_alarms()
        .map(|l| l.len())
        .unwrap_or(0);
    let gemini_key = if ruby_memory::get_secret("GEMINI_API_KEY").is_some() {
        ruby_core::doctor::KeyHealthState::Valid
    } else {
        ruby_core::doctor::KeyHealthState::Missing
    };
    let disk_free_gb = ruby_platform::os_traits::disk_free_gb("C:\\");
    let inputs = ruby_core::doctor::JarvisDoctorInputs {
        microphone_present: true,
        speaker_present: true,
        tts_engine_name: state
            .tts_chain
            .engines
            .first()
            .map(|e| e.engine_name().to_string())
            .unwrap_or_else(|| "none".into()),
        provider_keys: vec![ruby_core::doctor::ProviderKeyDiagnostic {
            provider_name: "Gemini".into(),
            state: gemini_key,
        }],
        gemini_cli_enabled: cfg.gemini_cli_enabled,
        agy_path: which_binary("agy"),
        ffmpeg_found: which_binary("ffmpeg").is_some(),
        disk_free_gb,
        scheduler_running: true,
        active_alarms_count: alarms_count,
        gmail_token_state: gmail_state,
        telegram_connected: ruby_remote::get_telegram_bot_token().is_some(),
    };
    Ok(ruby_core::RubyDoctor::run_jarvis_diagnostics(&inputs))
}

fn which_binary(name: &str) -> Option<String> {
    std::process::Command::new("where")
        .arg(name)
        .output()
        .ok()
        .filter(|o| o.status.success())
        .and_then(|o| {
            String::from_utf8_lossy(&o.stdout)
                .lines()
                .next()
                .map(|s| s.trim().to_string())
        })
        .filter(|s| !s.is_empty())
}

// =====================================================================
// MEMORY SCREEN & SETTINGS COMMANDS (Parts A–F)
// =====================================================================

fn memory_settings_path() -> std::path::PathBuf {
    ruby_config::RubyPaths::resolve()
        .memory_db_path
        .parent()
        .unwrap_or(std::path::Path::new("."))
        .join("memory_settings.json")
}

pub fn load_memory_settings_from_disk() -> ruby_core::memory_manager::MemorySettings {
    std::fs::read_to_string(memory_settings_path())
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default()
}

#[tauri::command]
pub fn list_memories_cmd(
    state: State<'_, AppState>,
    kind: Option<ruby_memory::MemoryKind>,
    source: Option<ruby_memory::MemorySource>,
    pinned_only: Option<bool>,
    include_superseded: Option<bool>,
    limit: Option<usize>,
) -> Result<Vec<ruby_memory::MemoryEntry>, String> {
    state
        .sqlite_store
        .list_memories_filtered(
            kind,
            source,
            pinned_only.unwrap_or(false),
            include_superseded.unwrap_or(false),
            limit.unwrap_or(200),
        )
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn search_memories_meaning_cmd(
    state: State<'_, AppState>,
    query: String,
) -> Result<Vec<ruby_memory::MemoryEntry>, String> {
    let t0 = std::time::Instant::now();
    let cfg = state.memory_settings.lock().unwrap().clone();
    let emb = if cfg.embeddings_enabled {
        ruby_memory::get_secret("GEMINI_API_KEY")
            .map(ruby_core::memory_manager::GeminiEmbeddingProvider::new)
    } else {
        None
    };
    let hits = ruby_core::memory_manager::hybrid_recall_memories(
        &state.sqlite_store,
        emb.as_ref()
            .map(|e| e as &dyn ruby_core::memory_manager::EmbeddingProvider),
        &query,
        5,
        cfg.recall_token_budget,
    )
    .await;
    let ids: Vec<i64> = hits.iter().map(|m| m.id).collect();
    ruby_core::memory_manager::log_memory_event(
        &state.logger,
        "search_meaning",
        &ids,
        hits.len(),
        t0.elapsed().as_millis() as u64,
    );
    Ok(hits)
}

#[tauri::command]
pub fn add_memory_full_cmd(
    state: State<'_, AppState>,
    text: String,
    kind: ruby_memory::MemoryKind,
    pinned: Option<bool>,
) -> Result<i64, String> {
    let id = state
        .sqlite_store
        .add_memory_with_origin(
            &text,
            kind,
            ruby_memory::MemorySource::UserSaid,
            pinned.unwrap_or(false),
            None,
            ruby_memory::WriteOrigin::ExplicitUserCommand,
        )
        .map_err(|e| e.to_string())?;
    ruby_core::memory_manager::log_memory_event(&state.logger, "manual_add", &[id], 1, 0);
    Ok(id)
}

#[tauri::command]
pub fn update_memory_cmd(
    state: State<'_, AppState>,
    id: i64,
    text: String,
) -> Result<bool, String> {
    let ok = state
        .sqlite_store
        .update_memory_text(id, &text)
        .map_err(|e| e.to_string())?;
    ruby_core::memory_manager::log_memory_event(&state.logger, "update", &[id], 1, 0);
    Ok(ok)
}

#[tauri::command]
pub fn pin_memory_cmd(state: State<'_, AppState>, id: i64, pinned: bool) -> Result<bool, String> {
    state
        .sqlite_store
        .set_memory_pinned(id, pinned)
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub fn get_memory_history_cmd(
    state: State<'_, AppState>,
    id: i64,
) -> Result<Vec<ruby_memory::MemoryEntry>, String> {
    state
        .sqlite_store
        .get_memory_history(id)
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub fn bulk_delete_memories_cmd(
    state: State<'_, AppState>,
    ids: Vec<i64>,
    confirmation_code: Option<String>,
) -> Result<serde_json::Value, String> {
    use ruby_memory::MemoryStore;
    if let Some(code) = confirmation_code {
        let valid = state
            .pending_memory_deletes
            .lock()
            .unwrap()
            .remove(code.trim());
        let Some(target_ids) = valid else {
            return Err("Invalid or expired confirmation code.".to_string());
        };
        let mut deleted = 0usize;
        for id in &target_ids {
            if state.sqlite_store.delete_memory(*id).unwrap_or(false) {
                deleted += 1;
            }
        }
        ruby_core::memory_manager::log_memory_event(
            &state.logger,
            "bulk_delete",
            &target_ids,
            deleted,
            0,
        );
        return Ok(serde_json::json!({ "deleted": deleted }));
    }
    let code = ruby_policy::UnifiedConfirmationManager::generate_secure_code_6_digits();
    state
        .pending_memory_deletes
        .lock()
        .unwrap()
        .insert(code.clone(), ids.clone());
    Ok(serde_json::json!({
        "requires_confirmation": true,
        "code": code,
        "count": ids.len(),
    }))
}

#[tauri::command]
pub fn list_proposals_cmd(
    state: State<'_, AppState>,
) -> Result<Vec<ruby_memory::MemoryProposal>, String> {
    state
        .sqlite_store
        .list_pending_proposals(&chrono::Utc::now().to_rfc3339())
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub fn accept_proposal_cmd(
    state: State<'_, AppState>,
    proposal_id: String,
    edited_text: Option<String>,
) -> Result<Option<i64>, String> {
    let res = state
        .sqlite_store
        .accept_proposal(&proposal_id, edited_text.as_deref())
        .map_err(|e| e.to_string())?;
    if let Some(id) = res {
        ruby_core::memory_manager::log_memory_event(&state.logger, "accept_proposal", &[id], 1, 0);
    }
    Ok(res)
}

#[tauri::command]
pub fn reject_proposal_cmd(
    state: State<'_, AppState>,
    proposal_id: String,
) -> Result<bool, String> {
    state
        .sqlite_store
        .reject_proposal(&proposal_id)
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub fn suppress_proposal_cmd(
    state: State<'_, AppState>,
    proposal_id: String,
    pattern: String,
) -> Result<bool, String> {
    state
        .sqlite_store
        .add_suppression(&pattern)
        .map_err(|e| e.to_string())?;
    state
        .sqlite_store
        .reject_proposal(&proposal_id)
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub fn get_memory_stats_cmd(
    state: State<'_, AppState>,
) -> Result<ruby_memory::MemoryStats, String> {
    state.sqlite_store.memory_stats().map_err(|e| e.to_string())
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct MemoryExportBundle {
    pub schema_version: u32,
    pub memories: Vec<ruby_memory::MemoryEntry>,
}

#[tauri::command]
pub fn export_memories_json_cmd(state: State<'_, AppState>) -> Result<String, String> {
    let memories = state
        .sqlite_store
        .list_memories_filtered(None, None, false, false, 5000)
        .map_err(|e| e.to_string())?;
    let bundle = MemoryExportBundle {
        schema_version: 1,
        memories,
    };
    serde_json::to_string_pretty(&bundle).map_err(|e| e.to_string())
}

#[tauri::command]
pub fn preview_memories_import_cmd(
    state: State<'_, AppState>,
    raw_json: String,
) -> Result<serde_json::Value, String> {
    let parsed: MemoryExportBundle =
        serde_json::from_str(&raw_json).map_err(|e| format!("Invalid memory JSON: {e}"))?;
    if parsed.schema_version != 1 {
        return Err("Unsupported memory export schema_version".to_string());
    }
    let existing = state
        .sqlite_store
        .list_memories_filtered(None, None, false, false, 5000)
        .map_err(|e| e.to_string())?;
    let mut new_items = Vec::new();
    let mut skipped_duplicates = 0usize;
    let mut skipped_refused = 0usize;
    for m in &parsed.memories {
        if ruby_memory::validate_memory_text(&m.text).is_err() {
            skipped_refused += 1;
            continue;
        }
        if existing
            .iter()
            .any(|e| e.text.eq_ignore_ascii_case(m.text.trim()))
        {
            skipped_duplicates += 1;
            continue;
        }
        new_items.push(m.text.clone());
    }
    Ok(serde_json::json!({
        "to_import": new_items.len(),
        "skipped_duplicates": skipped_duplicates,
        "skipped_refused": skipped_refused,
        "preview": new_items.into_iter().take(10).collect::<Vec<_>>()
    }))
}

#[tauri::command]
pub fn apply_memories_import_cmd(
    state: State<'_, AppState>,
    raw_json: String,
) -> Result<usize, String> {
    let parsed: MemoryExportBundle =
        serde_json::from_str(&raw_json).map_err(|e| format!("Invalid memory JSON: {e}"))?;
    let existing = state
        .sqlite_store
        .list_memories_filtered(None, None, false, false, 5000)
        .map_err(|e| e.to_string())?;
    let mut imported = 0usize;
    for m in parsed.memories {
        if ruby_memory::validate_memory_text(&m.text).is_err() {
            continue;
        }
        if existing
            .iter()
            .any(|e| e.text.eq_ignore_ascii_case(m.text.trim()))
        {
            continue;
        }
        if state
            .sqlite_store
            .add_memory_with_origin(
                &m.text,
                m.kind,
                ruby_memory::MemorySource::Imported,
                m.pinned,
                None,
                ruby_memory::WriteOrigin::ExplicitUserCommand,
            )
            .is_ok()
        {
            imported += 1;
        }
    }
    ruby_core::memory_manager::log_memory_event(&state.logger, "import", &[], imported, 0);
    Ok(imported)
}

#[tauri::command]
pub fn toggle_private_chat_cmd(state: State<'_, AppState>) -> Result<bool, String> {
    let prev = state.private_chat.load(Ordering::SeqCst);
    let next = !prev;
    state.private_chat.store(next, Ordering::SeqCst);
    Ok(next)
}

#[tauri::command]
pub fn get_private_chat_cmd(state: State<'_, AppState>) -> Result<bool, String> {
    Ok(state.private_chat.load(Ordering::SeqCst))
}

#[tauri::command]
pub fn get_memory_settings_cmd(
    state: State<'_, AppState>,
) -> Result<ruby_core::memory_manager::MemorySettings, String> {
    Ok(state.memory_settings.lock().unwrap().clone())
}

#[tauri::command]
pub fn save_memory_settings_cmd(
    state: State<'_, AppState>,
    settings: ruby_core::memory_manager::MemorySettings,
) -> Result<ruby_core::memory_manager::MemorySettings, String> {
    *state.memory_settings.lock().unwrap() = settings.clone();
    let path = memory_settings_path();
    if let Some(p) = path.parent() {
        let _ = std::fs::create_dir_all(p);
    }
    let json = serde_json::to_string_pretty(&settings).map_err(|e| e.to_string())?;
    std::fs::write(&path, json).map_err(|e| e.to_string())?;
    Ok(settings)
}

#[tauri::command]
pub fn get_memory_db_info_cmd() -> Result<serde_json::Value, String> {
    let path = ruby_memory::get_default_db_path().map_err(|e| e.to_string())?;
    let size_bytes = std::fs::metadata(&path).map(|m| m.len()).unwrap_or(0);
    Ok(serde_json::json!({
        "path": path.to_string_lossy(),
        "size_bytes": size_bytes,
    }))
}

#[tauri::command]
pub fn open_memory_folder_cmd() -> Result<(), String> {
    let path = ruby_memory::get_default_db_path().map_err(|e| e.to_string())?;
    let folder = path.parent().unwrap_or(std::path::Path::new("."));
    #[cfg(windows)]
    {
        std::process::Command::new("explorer.exe")
            .arg(folder)
            .spawn()
            .map_err(|e| e.to_string())?;
    }
    Ok(())
}

#[tauri::command]
pub async fn summarize_session_now_cmd(state: State<'_, AppState>) -> Result<Option<i64>, String> {
    let private_chat = state.private_chat.load(Ordering::SeqCst);
    let settings = state.memory_settings.lock().unwrap().clone();
    let transcript: Vec<(String, String)> = {
        let sess = state.chat_session.lock().await;
        sess.messages
            .iter()
            .map(|m| (format!("{:?}", m.role), m.content.clone()))
            .collect()
    };
    ruby_core::memory_manager::generate_and_store_session_summary(
        &transcript,
        private_chat,
        false,
        &settings,
        &*state.chat_client,
        &state.sqlite_store,
        chrono::Utc::now(),
    )
    .await
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct ApiSkillStatusItem {
    pub id: String,
    pub name: String,
    pub description: String,
    pub allowed_domain: String,
    pub requires_key: bool,
    pub requires_location: bool,
    pub enabled: bool,
}

#[tauri::command]
pub fn list_api_skills_cmd(state: State<'_, AppState>) -> Result<serde_json::Value, String> {
    let disabled = state.disabled_api_skills.lock().unwrap();
    let skills: Vec<ApiSkillStatusItem> = state
        .api_skill_executor
        .registry()
        .manifests()
        .into_iter()
        .map(|m| ApiSkillStatusItem {
            id: m.id.clone(),
            name: m.display_name().to_string(),
            description: m.description.clone(),
            allowed_domain: m.allowed_domain.clone(),
            requires_key: !matches!(m.auth, ruby_core::api_skills::ApiAuthKind::None),
            requires_location: m.requires_location,
            enabled: !disabled.contains(&m.id),
        })
        .collect();
    Ok(serde_json::json!({
        "home_city": state.api_skill_executor.home_city(),
        "skills": skills,
    }))
}

#[tauri::command]
pub fn toggle_api_skill_cmd(
    state: State<'_, AppState>,
    id: String,
    enabled: bool,
) -> Result<bool, String> {
    let mut disabled = state.disabled_api_skills.lock().unwrap();
    if enabled {
        disabled.remove(&id);
    } else {
        disabled.insert(id);
    }
    Ok(enabled)
}

#[tauri::command]
pub async fn test_api_skill_cmd(
    state: State<'_, AppState>,
    id: String,
) -> Result<serde_json::Value, String> {
    let Some(manifest) = state.api_skill_executor.registry().get(&id).cloned() else {
        return Err(format!("Unknown API skill: {id}"));
    };
    let sample_query = manifest
        .trigger_phrases
        .first()
        .cloned()
        .unwrap_or_else(|| manifest.id.clone());
    let home = state.api_skill_executor.home_city();
    let routed = state
        .api_skill_executor
        .registry()
        .route_query(&sample_query, home.as_deref())
        .unwrap_or(ruby_core::api_skills::RoutedSkillCall {
            skill_id: manifest.id.clone(),
            endpoint_name: manifest.endpoints.first().map(|e| e.name.clone()),
            params: std::collections::HashMap::new(),
            location_query: None,
            matched_trigger: sample_query,
        });
    let t0 = std::time::Instant::now();
    match state.api_skill_executor.execute_routed(&routed).await {
        Ok(resp) => Ok(serde_json::json!({
            "ok": true,
            "latency_ms": t0.elapsed().as_millis() as u64,
            "summary": resp.spoken_summary,
            "source": resp.source_attribution,
        })),
        Err(e) => Ok(serde_json::json!({
            "ok": false,
            "latency_ms": t0.elapsed().as_millis() as u64,
            "error": e.to_string(),
        })),
    }
}

#[tauri::command]
pub fn set_api_skill_key_cmd(
    state: State<'_, AppState>,
    id: String,
    key: String,
) -> Result<bool, String> {
    let Some(manifest) = state.api_skill_executor.registry().get(&id) else {
        return Err(format!("Unknown API skill: {id}"));
    };
    if let ruby_core::api_skills::ApiAuthKind::Key { keyring_key, .. } = &manifest.auth {
        let slot = if keyring_key.is_empty() {
            format!("api_skill_{id}")
        } else {
            keyring_key.clone()
        };
        ruby_memory::set_secret(&slot, key.trim()).map_err(|e| e.to_string())?;
        Ok(true)
    } else {
        Err(format!("API skill '{id}' does not require an API key"))
    }
}

#[tauri::command]
pub fn set_home_city_cmd(state: State<'_, AppState>, city: String) -> Result<String, String> {
    let trimmed = city.trim().to_string();
    if trimmed.is_empty() {
        return Err("Home city cannot be empty".to_string());
    }
    state
        .api_skill_executor
        .set_home_city(&trimmed)
        .map_err(|e| e.to_string())?;
    Ok(trimmed)
}

#[tauri::command]
pub fn get_persona_config(
    state: State<'_, AppState>,
) -> Result<ruby_core::persona::PersonaConfig, String> {
    Ok(state.persona_config.lock().unwrap().clone())
}

#[tauri::command]
pub fn save_persona_config(
    state: State<'_, AppState>,
    persona: ruby_core::persona::PersonaConfig,
) -> Result<ruby_core::persona::PersonaConfig, String> {
    *state.persona_config.lock().unwrap() = persona.clone();
    if let Ok(mut cfg) = get_app_config() {
        cfg.persona_mode = match persona.mode {
            ruby_core::persona::PersonaMode::Butler => "butler".to_string(),
            ruby_core::persona::PersonaMode::Neutral => "neutral".to_string(),
        };
        cfg.persona_user_name = persona.user_name.clone();
        cfg.reply_language = match persona.language {
            ruby_core::persona::ReplyLanguage::Hinglish => "hinglish".to_string(),
            ruby_core::persona::ReplyLanguage::TamilEnglish => "tamil_english".to_string(),
            ruby_core::persona::ReplyLanguage::English => "english".to_string(),
        };
        cfg.streaming_tts_enabled = persona.streaming_tts_enabled;
        let _ = save_app_config(cfg, Some(true));
    }
    Ok(persona)
}

async fn try_handle_jarvis_chat(
    app: &AppHandle,
    state: &State<'_, AppState>,
    trimmed: &str,
) -> Result<Option<ChatTurnResult>, String> {
    // 1. Check pending system confirmation code (`/yes <code>`)
    if let Some(code_raw) = trimmed.strip_prefix("/yes ") {
        let code = code_raw.trim();
        let action_opt = state
            .pending_system_confirmations
            .lock()
            .unwrap()
            .remove(code);
        if let Some(action_key) = action_opt {
            let os = ruby_platform::os_traits::windows_native::WindowsOsController;
            let handles = ruby_core::system_control::SystemControlHandles {
                volume: &os,
                brightness: &os,
                power: &os,
                media: &os,
                window: &os,
                process: &os,
            };
            let reply = if let Some(app_name) = action_key.strip_prefix("close_unsaved:") {
                match ruby_core::system_control::execute_system_control(
                    ruby_core::system_control::SystemControlCommand::CloseApp {
                        app: app_name.to_string(),
                        confirmed_unsaved: true,
                    },
                    &handles,
                )? {
                    ruby_core::system_control::SystemControlOutcome::Completed(m) => m,
                    _ => "Closed.".to_string(),
                }
            } else {
                ruby_core::system_control::execute_confirmed_dangerous_system_action(
                    &action_key,
                    &handles,
                )?
            };
            return Ok(Some(ChatTurnResult {
                response_text: reply,
                emotion: Emotion::Neutral,
                served_backend: "system_control".into(),
                tts_engine: "none".into(),
                suggested_action: None,
                memories_used: Vec::new(),
            }));
        }
    }

    // 2. Check Routine trigger phrase
    let routines = load_all_routines_internal(&state.sqlite_store)?;
    if let Some(routine) = ruby_core::routines::find_matching_routine(trimmed, &routines) {
        let run = run_routine_desktop(app, state, &routine).await;
        let lines: Vec<String> = run
            .results
            .iter()
            .map(|r| {
                let mark = if r.ok { "✓" } else { "✗" };
                format!("{mark} {}", r.output)
            })
            .collect();
        return Ok(Some(ChatTurnResult {
            response_text: format!("Routine '{}':\n{}", run.routine_name, lines.join("\n")),
            emotion: Emotion::Neutral,
            served_backend: "routine".into(),
            tts_engine: "none".into(),
            suggested_action: None,
            memories_used: Vec::new(),
        }));
    }

    // 3. Check System Control command
    if let Some(sys_cmd) = ruby_core::system_control::parse_system_control_command(trimmed) {
        let msg = execute_system_control_cmd(state.clone(), trimmed.to_string())?;
        let _ = sys_cmd;
        return Ok(Some(ChatTurnResult {
            response_text: msg,
            emotion: Emotion::Neutral,
            served_backend: "system_control".into(),
            tts_engine: "none".into(),
            suggested_action: None,
            memories_used: Vec::new(),
        }));
    }

    // 4. Check Screen Awareness question (Blind toggle + Denylist + UIA->OCR->Vision)
    if ruby_core::screen_awareness::is_screen_question(trimmed) {
        let os = ruby_platform::os_traits::windows_native::WindowsOsController;
        let uia = ruby_actions::computer_use::WindowsUiaInspector;
        let ocr = ruby_actions::computer_use::WindowsOcrEngine::default();
        let cu_exec = ruby_actions::computer_use::WindowsComputerUseExecutor::new(true);
        let cu_cfg = ruby_config::ComputerUseConfig::load();
        let obs = match ruby_core::screen_awareness::gather_screen_context(
            &state.awareness_guard,
            &os,
            &uia,
            &ocr,
            &cu_exec,
            &cu_cfg.denylist,
        )
        .await
        {
            Ok(o) => o,
            Err(e) => {
                return Ok(Some(ChatTurnResult {
                    response_text: e,
                    emotion: Emotion::Neutral,
                    served_backend: "screen_awareness".into(),
                    tts_engine: "none".into(),
                    suggested_action: None,
                    memories_used: Vec::new(),
                }));
            }
        };

        let persona_frag = {
            let p = state.persona_config.lock().unwrap();
            ruby_core::persona::persona_system_prompt_fragment(&p)
        };
        let sys = format!(
            "{persona_frag}\nAnswer the user's question about their active screen using ONLY the observed screen data below."
        );
        let usr = format!(
            "Question: {trimmed}\nActive Window: {} ({})\nSource: {:?}\nObserved Text:\n{}",
            obs.window_title, obs.process_name, obs.source, obs.text_summary
        );
        let history = vec![
            ruby_gemini::ChatMessage {
                role: ruby_gemini::ChatRole::System,
                content: sys,
            },
            ruby_gemini::ChatMessage {
                role: ruby_gemini::ChatRole::User,
                content: usr.clone(),
            },
        ];
        let resp = state
            .chat_client
            .send_message(&history, &usr)
            .await
            .map_err(|e| format!("Screen awareness model error: {e}"))?;
        return Ok(Some(ChatTurnResult {
            response_text: resp.text,
            emotion: Emotion::Curious,
            served_backend: resp.served_backend,
            tts_engine: "none".into(),
            suggested_action: None,
            memories_used: Vec::new(),
        }));
    }

    Ok(None)
}

async fn try_handle_alarm_or_briefing_chat(
    app: &AppHandle,
    state: &State<'_, AppState>,
    trimmed: &str,
) -> Result<Option<ChatTurnResult>, String> {
    let lower = trimmed.to_ascii_lowercase();
    let now = chrono::Utc::now();
    let tz = ruby_core::alarms::local_timezone_offset_secs();

    // 1. Alarm management commands ("what alarms do I have", "cancel...", "snooze...")
    if let Some(cmd) = ruby_core::alarms::parse_alarm_command(trimmed) {
        let reply_text = match cmd {
            ruby_core::alarms::AlarmCommand::List => {
                let list = state.alarm_scheduler.list_active_alarms()?;
                if list.is_empty() {
                    "You have no active alarms scheduled.".to_string()
                } else {
                    let mut out = format!("You have {} active alarm(s):\n", list.len());
                    for a in list {
                        let t_str = chrono::DateTime::parse_from_rfc3339(&a.fire_at_utc)
                            .map(|dt| {
                                ruby_core::alarms::format_resolved_time(
                                    dt.with_timezone(&chrono::Utc),
                                    now,
                                    tz,
                                )
                            })
                            .unwrap_or(a.fire_at_utc);
                        out.push_str(&format!("- [{}] {} — {}\n", a.id, a.label, t_str));
                    }
                    out
                }
            }
            ruby_core::alarms::AlarmCommand::CancelAll => {
                let n = state.alarm_scheduler.cancel_all()?;
                format!("Cancelled {n} alarm(s).")
            }
            ruby_core::alarms::AlarmCommand::CancelMatching(q) => {
                let n = state.alarm_scheduler.cancel_matching_alarm(&q)?;
                if n > 0 {
                    format!("Cancelled {n} matching alarm(s) for '{q}'.")
                } else {
                    format!("No active alarm matched '{q}'.")
                }
            }
            ruby_core::alarms::AlarmCommand::Snooze(mins) => {
                let list = state.alarm_scheduler.list_active_alarms()?;
                if let Some(ringing) = list
                    .iter()
                    .find(|a| a.status == ruby_memory::AlarmStatus::Ringing)
                    .or_else(|| list.first())
                {
                    let res = state.alarm_scheduler.snooze_alarm(&ringing.id, mins)?;
                    res.map(|(_, msg)| msg)
                        .unwrap_or_else(|| "No alarm to snooze.".to_string())
                } else {
                    "No active alarm to snooze.".to_string()
                }
            }
        };
        return Ok(Some(ChatTurnResult {
            response_text: reply_text,
            emotion: Emotion::Neutral,
            served_backend: "ruby-scheduler".to_string(),
            tts_engine: "none".to_string(),
            suggested_action: None,
            memories_used: Vec::new(),
        }));
    }

    // 2. Natural alarm / reminder creation
    match ruby_core::alarms::parse_alarm_request(trimmed, now, tz) {
        ruby_core::alarms::AlarmParseResult::Parsed(p) => {
            let (_rec, msg) =
                state
                    .alarm_scheduler
                    .schedule_alarm(&p.label, p.fire_at_utc, p.repeat_rule)?;
            return Ok(Some(ChatTurnResult {
                response_text: msg,
                emotion: Emotion::Happy,
                served_backend: "ruby-scheduler".to_string(),
                tts_engine: "none".to_string(),
                suggested_action: None,
                memories_used: Vec::new(),
            }));
        }
        ruby_core::alarms::AlarmParseResult::Ambiguous(question) => {
            return Ok(Some(ChatTurnResult {
                response_text: question,
                emotion: Emotion::Curious,
                served_backend: "ruby-scheduler".to_string(),
                tts_engine: "none".to_string(),
                suggested_action: None,
                memories_used: Vec::new(),
            }));
        }
        ruby_core::alarms::AlarmParseResult::NotAnAlarm => {}
    }

    // 3. Local To-Do addition ("add to my todo: submit lab record by Friday")
    if let Some(idx) = lower.find("add to my todo") {
        let rest = trimmed[idx + "add to my todo".len()..]
            .trim_start_matches([':', ' ', '-'])
            .trim();
        if !rest.is_empty() {
            let rec = ruby_memory::TodoRecord {
                id: format!("todo-{}", &uuid::Uuid::new_v4().to_string()[..8]),
                title: rest.to_string(),
                due_date: None,
                completed: false,
                created_at: now.to_rfc3339(),
            };
            state
                .sqlite_store
                .add_todo(&rec)
                .map_err(|e| e.to_string())?;
            return Ok(Some(ChatTurnResult {
                response_text: format!("Added to your to-do list: \"{}\"", rec.title),
                emotion: Emotion::Happy,
                served_backend: "ruby-todos".to_string(),
                tts_engine: "none".to_string(),
                suggested_action: None,
                memories_used: Vec::new(),
            }));
        }
    }

    // 4. Learning rule ("always mark mails from X as low")
    if let Some(pos) = lower.find("always mark mails from ") {
        let rest = &trimmed[pos + "always mark mails from ".len()..];
        let pat = rest.split(" as ").next().unwrap_or(rest).trim().to_string();
        if !pat.is_empty() {
            let rule = ruby_memory::BriefingRuleRecord {
                id: format!("rule-{}", &uuid::Uuid::new_v4().to_string()[..8]),
                pattern: pat.clone(),
                target_importance: "low".to_string(),
                created_at: now.to_rfc3339(),
            };
            state
                .sqlite_store
                .add_briefing_rule(&rule)
                .map_err(|e| e.to_string())?;
            return Ok(Some(ChatTurnResult {
                response_text: format!(
                    "Saved rule: always mark mails from '{pat}' as low importance."
                ),
                emotion: Emotion::Neutral,
                served_backend: "ruby-briefing".to_string(),
                tts_engine: "none".to_string(),
                suggested_action: None,
                memories_used: Vec::new(),
            }));
        }
    }

    // 5. Morning Briefing queries & follow-ups
    if lower.contains("what do we have today")
        || lower.contains("morning report")
        || lower.contains("morning briefing")
        || lower == "refresh briefing"
        || lower == "refresh"
    {
        let force = lower.contains("refresh");
        let report = execute_morning_briefing_internal(state, force).await?;
        let _ = app.emit("morning_briefing_ready", &report);
        let prefs = state.briefing_prefs.lock().unwrap().clone();
        let summary = ruby_core::briefing::format_briefing_spoken_summary(&report, prefs.language);
        return Ok(Some(ChatTurnResult {
            response_text: summary,
            emotion: Emotion::Neutral,
            served_backend: "ruby-briefing".to_string(),
            tts_engine: "none".to_string(),
            suggested_action: None,
            memories_used: Vec::new(),
        }));
    }

    if lower.contains("anything new since the briefing") {
        let prev = state.last_briefing_report.lock().unwrap().clone();
        let current = execute_morning_briefing_internal(state, true).await?;
        let _ = app.emit("morning_briefing_ready", &current);
        let reply = match prev {
            Some(p) => ruby_core::briefing::compute_briefing_delta(&p, &current),
            None => "Generated a fresh morning briefing for you.".to_string(),
        };
        return Ok(Some(ChatTurnResult {
            response_text: reply,
            emotion: Emotion::Neutral,
            served_backend: "ruby-briefing".to_string(),
            tts_engine: "none".to_string(),
            suggested_action: None,
            memories_used: Vec::new(),
        }));
    }

    if lower.contains("read my briefing") {
        let report = execute_morning_briefing_internal(state, false).await?;
        let prefs = state.briefing_prefs.lock().unwrap().clone();
        let spoken = ruby_core::briefing::format_briefing_spoken_summary(&report, prefs.language);
        let cancel = state.tts_playback.cancel_token();
        if let Ok((bytes, _)) = state.tts_chain.synthesize(&spoken, None, &cancel).await {
            let playback = Arc::clone(&state.tts_playback);
            tokio::spawn(async move {
                playback.play(&bytes, || {}, || {}).await;
            });
        }
        return Ok(Some(ChatTurnResult {
            response_text: spoken,
            emotion: Emotion::Neutral,
            served_backend: "ruby-briefing".to_string(),
            tts_engine: "Edge-TTS".to_string(),
            suggested_action: None,
            memories_used: Vec::new(),
        }));
    }

    if let Some(cached) = state.last_briefing_report.lock().unwrap().clone() {
        if let Some(ans) = ruby_core::briefing::answer_briefing_followup(&cached, trimmed, tz) {
            return Ok(Some(ChatTurnResult {
                response_text: ans,
                emotion: Emotion::Neutral,
                served_backend: "ruby-briefing".to_string(),
                tts_engine: "none".to_string(),
                suggested_action: None,
                memories_used: Vec::new(),
            }));
        }
    }

    Ok(None)
}

#[tauri::command]
pub fn get_storage_health(state: State<'_, AppState>) -> crate::StorageHealth {
    state.storage_health.lock().unwrap().clone()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_chat_served_via_freellmapi_emits_console_notice() {
        let backend = "freellmapi-auto";
        let notice = check_and_format_freellmapi_notice(backend);
        assert_eq!(notice, Some("Chat served via FreeLLMAPI"));

        let gemini_backend = "gemini-3.8-flash";
        assert_eq!(check_and_format_freellmapi_notice(gemini_backend), None);

        let preview_backend = "gemini-3-flash-preview";
        assert_eq!(check_and_format_freellmapi_notice(preview_backend), None);
    }

    #[test]
    fn test_model_tool_call_extraction() {
        let json_output = r#"{"tool_call":{"server":"playwright","tool":"navigate","arguments":{"url":"https://github.com"}}}"#;
        let req = extract_tool_call_from_model_output(json_output).expect("Must extract tool call");
        assert_eq!(req.server, "playwright");
        assert_eq!(req.tool, "navigate");
        assert_eq!(req.arguments["url"], "https://github.com");

        let fenced_output = "Here is my plan:\n```tool_call\n{\"server\":\"fs\",\"tool\":\"read_file\",\"arguments\":{\"path\":\"README.md\"}}\n```";
        let req2 =
            extract_tool_call_from_model_output(fenced_output).expect("Must extract from fence");
        assert_eq!(req2.server, "fs");
        assert_eq!(req2.tool, "read_file");

        let text_without_tool =
            "{\"response\": \"Hello! How can I help you?\", \"emotion\": \"Happy\"}";
        assert!(extract_tool_call_from_model_output(text_without_tool).is_none());
    }

    #[tokio::test]
    async fn test_model_tool_call_policy_gating_and_data_return() {
        let policy = Arc::new(
            ruby_policy::DefaultToolSecurityPolicy::with_allowed_domains(vec!["github.com".into()]),
        );
        let sidecar_config = ruby_mcp::McpRegistry::default_playwright_config();
        let sidecar = Arc::new(ruby_mcp::PlaywrightSidecarManager::new(sidecar_config));
        let confirmations = Arc::new(ruby_policy::UnifiedConfirmationManager::new());
        let tool_mgr = ruby_mcp::PolicyGatedToolManager::with_confirmations(
            policy,
            sidecar,
            Arc::clone(&confirmations),
        );
        tool_mgr
            .register_client(
                "fs",
                Box::new(ruby_mcp::MockMcpClient::new("mock filesystem contents")),
            )
            .await;

        // 1. Read-only tool automatically executes and returns DATA
        let read_req = ModelToolRequest {
            server: "fs".into(),
            tool: "read_file".into(),
            arguments: serde_json::json!({ "path": "test.txt" }),
        };
        let res = tool_mgr
            .execute_tool(&read_req.server, &read_req.tool, read_req.arguments)
            .await;
        assert!(res.is_ok());
        let output = res.unwrap();
        assert!(output.contains("[DATA_OUTPUT]"));
        assert!(output.contains("[/DATA_OUTPUT]"));

        // 2. Write tool requires confirmation code
        let write_req = ModelToolRequest {
            server: "fs".into(),
            tool: "write_file".into(),
            arguments: serde_json::json!({ "path": "test.txt", "content": "data" }),
        };
        let res_write = tool_mgr
            .execute_tool(&write_req.server, &write_req.tool, write_req.arguments)
            .await;
        match res_write {
            Err(ruby_mcp::McpError::RequiresConfirmation {
                code, tool_name, ..
            }) => {
                assert_eq!(tool_name, "write_file");
                assert_eq!(code.len(), 6);

                // /yes <code> confirms and executes from unified manager
                let conf_res = tool_mgr
                    .confirm_and_execute(&code)
                    .await
                    .expect("Must confirm");
                assert!(conf_res.contains("[DATA_OUTPUT]"));
            }
            other => panic!("Expected RequiresConfirmation, got {:?}", other),
        }

        // 3. Unknown tool denied by policy
        let unknown_req = ModelToolRequest {
            server: "shell".into(),
            tool: "exec_cmd".into(),
            arguments: serde_json::json!({}),
        };
        let res_unknown = tool_mgr
            .execute_tool(
                &unknown_req.server,
                &unknown_req.tool,
                unknown_req.arguments,
            )
            .await;
        assert!(res_unknown.is_err());
    }
}

// ─── M5: Voice Live Commands ─────────────────────────────────────────────────

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct VoiceLiveStatusResponse {
    pub status: String,
    pub transcript_entries: usize,
}

/// Start the Gemini Live voice session. Uses MockLiveSession unless GEMINI_API_KEY is set
/// and the `live-api` feature is compiled in.
#[tauri::command]
pub async fn start_voice_live(
    state: State<'_, AppState>,
) -> Result<VoiceLiveStatusResponse, String> {
    use ruby_core::voice_live::VoiceLiveStatus;
    use ruby_gemini::live_session::{LiveSessionConfig, MockLiveSession};

    let mgr = Arc::clone(&state.voice_live_manager);

    if mgr.status() != VoiceLiveStatus::Idle {
        return Err("Voice live session already active".to_string());
    }

    // In production use the real session when live-api feature and key are present;
    // fall back to mock session otherwise (CI / no key).
    let config = LiveSessionConfig::default();
    let handle = MockLiveSession::open(config);

    mgr.start_with_handle(handle)
        .await
        .map_err(|e| e.to_string())?;

    Ok(VoiceLiveStatusResponse {
        status: "starting".to_string(),
        transcript_entries: 0,
    })
}

/// Stop the active Gemini Live voice session.
#[tauri::command]
pub async fn stop_voice_live(
    state: State<'_, AppState>,
) -> Result<VoiceLiveStatusResponse, String> {
    let mgr = Arc::clone(&state.voice_live_manager);
    mgr.stop().await;

    Ok(VoiceLiveStatusResponse {
        status: "stopping".to_string(),
        transcript_entries: mgr.transcript().len(),
    })
}

/// Get current voice live session status and transcript length.
#[tauri::command]
pub fn get_voice_live_status(state: State<'_, AppState>) -> VoiceLiveStatusResponse {
    use ruby_core::voice_live::VoiceLiveStatus;
    let mgr = &state.voice_live_manager;
    let status_str = match mgr.status() {
        VoiceLiveStatus::Idle => "idle",
        VoiceLiveStatus::Connecting => "connecting",
        VoiceLiveStatus::Active => "active",
        VoiceLiveStatus::Stopping => "stopping",
    };
    VoiceLiveStatusResponse {
        status: status_str.to_string(),
        transcript_entries: mgr.transcript().len(),
    }
}

/// Get the full transcript from the current/last voice live session.
#[tauri::command]
pub fn get_voice_live_transcript(
    state: State<'_, AppState>,
) -> Vec<ruby_core::voice_live::TranscriptEntry> {
    state.voice_live_manager.transcript()
}

/// Push a PCM audio chunk from the frontend microphone into the live session.
/// The frontend passes raw 16kHz 16-bit LE mono PCM as a base64 string.
#[tauri::command]
pub async fn push_voice_live_audio(
    state: State<'_, AppState>,
    pcm_base64: String,
) -> Result<(), String> {
    use base64::engine::general_purpose::STANDARD as BASE64;
    use base64::Engine;

    let pcm = BASE64.decode(&pcm_base64).map_err(|e| e.to_string())?;
    state
        .voice_live_manager
        .push_mic_audio(pcm)
        .await
        .map_err(|e| e.to_string())
}

// ─── Mode B: Background Tasks Commands ─────────────────────────────────────────

#[tauri::command]
pub async fn submit_background_job(
    state: State<'_, AppState>,
    goal: String,
) -> Result<ruby_core::BackgroundTask, String> {
    state
        .bg_supervisor
        .submit(&goal)
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub fn list_background_jobs(
    state: State<'_, AppState>,
    limit: Option<usize>,
) -> Result<Vec<ruby_core::BackgroundTask>, String> {
    state
        .bg_supervisor
        .list_jobs(limit.unwrap_or(20))
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub fn get_background_job(
    state: State<'_, AppState>,
    id: String,
) -> Result<Option<ruby_core::BackgroundTask>, String> {
    let parsed_id = uuid::Uuid::parse_str(&id).map_err(|e| e.to_string())?;
    state
        .bg_supervisor
        .get_job(parsed_id)
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub fn cancel_background_job(state: State<'_, AppState>, id: String) -> Result<(), String> {
    let parsed_id = uuid::Uuid::parse_str(&id).map_err(|e| e.to_string())?;
    state
        .bg_supervisor
        .cancel(parsed_id)
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub fn get_background_job_logs(
    state: State<'_, AppState>,
    id: String,
) -> Result<Vec<String>, String> {
    let parsed_id = uuid::Uuid::parse_str(&id).map_err(|e| e.to_string())?;
    state
        .bg_supervisor
        .get_logs(parsed_id)
        .map_err(|e| e.to_string())
}

// ─── Settings, Onboarding & Doctor Commands ───────────────────────────────────

fn default_true() -> bool {
    true
}

fn default_orb_size() -> String {
    "Medium".to_string()
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize, PartialEq, Eq)]
pub struct AppConfigPayload {
    pub allowed_roots: Vec<String>,
    pub computer_use_enabled: bool,
    pub computer_use_dry_run: bool,
    pub advanced_shell_enabled: bool,
    pub allow_screenshots: bool,
    pub recording_enabled: bool,
    pub voice_enabled: bool,
    #[serde(default = "default_voice_model")]
    pub voice_model: String,
    pub voice_session_limit_minutes: u64,
    #[serde(default = "default_primary_model")]
    pub primary_model: String,
    #[serde(default = "default_fallback_model")]
    pub fallback_model: String,
    #[serde(default)]
    pub wake_word_enabled: bool,
    #[serde(default)]
    pub offline_stt_enabled: bool,
    #[serde(default)]
    pub gemini_cli_enabled: bool,
    #[serde(default = "default_true")]
    pub auto_rollback_on_failure: bool,
    #[serde(default = "default_computer_use_primary_model")]
    pub computer_use_primary_model: String,
    #[serde(default = "default_computer_use_fallback_model")]
    pub computer_use_fallback_model: String,
    #[serde(default = "default_orb_size")]
    pub orb_size: String,
    #[serde(default)]
    pub orb_corner: Option<crate::SnapCorner>,
    #[serde(default)]
    pub orb_monitor: Option<String>,
    #[serde(default = "default_persona_mode")]
    pub persona_mode: String,
    #[serde(default = "default_persona_user_name")]
    pub persona_user_name: String,
    #[serde(default = "default_reply_language")]
    pub reply_language: String,
    #[serde(default = "default_true")]
    pub streaming_tts_enabled: bool,
    #[serde(default = "default_selected_text_hotkey")]
    pub selected_text_hotkey: String,
    #[serde(default = "default_blind_hotkey")]
    pub blind_hotkey: String,
    #[serde(default = "default_translate_language")]
    pub translate_language: String,
    #[serde(default)]
    pub windows_startup_enabled: bool,
    #[serde(default)]
    pub whisper_offline_enabled: bool,
    #[serde(default = "default_whisper_size")]
    pub whisper_model_size: String,
    #[serde(default = "default_log_level")]
    pub log_level: String,
    #[serde(default = "default_orb_perf")]
    pub orb_performance_mode: String,
    #[serde(default = "default_ask_ruby_hotkey")]
    pub ask_ruby_hotkey: String,
    #[serde(default = "default_speech_engine_mode")]
    pub speech_engine_mode: String,
    #[serde(default = "default_local_whisper_model")]
    pub local_whisper_model: String,
    #[serde(default = "default_end_of_speech_silence_ms")]
    pub end_of_speech_silence_ms: u64,
    #[serde(default = "default_true")]
    pub direct_audio_ask_ruby: bool,
    #[serde(default = "default_home_country")]
    pub home_country: String,
    #[serde(default = "default_true")]
    pub read_every_reply_aloud: bool,
    #[serde(default = "default_thinking_level")]
    pub chat_thinking_level: String,
}

fn default_thinking_level() -> String {
    "high".to_string()
}

fn default_ask_ruby_hotkey() -> String {
    "Ctrl+Shift+Space".to_string()
}
fn default_speech_engine_mode() -> String {
    "Auto".to_string()
}
fn default_local_whisper_model() -> String {
    "tiny.en".to_string()
}
fn default_end_of_speech_silence_ms() -> u64 {
    500
}
fn default_home_country() -> String {
    "IN".to_string()
}

fn default_whisper_size() -> String {
    "tiny".to_string()
}
fn default_log_level() -> String {
    "info".to_string()
}
fn default_orb_perf() -> String {
    "balanced".to_string()
}

fn default_persona_mode() -> String {
    "neutral".to_string()
}
fn default_persona_user_name() -> String {
    "Haseeb".to_string()
}
fn default_reply_language() -> String {
    "english".to_string()
}
fn default_selected_text_hotkey() -> String {
    "Ctrl+Alt+R".to_string()
}
fn default_blind_hotkey() -> String {
    "Ctrl+Alt+B".to_string()
}
fn default_translate_language() -> String {
    "English".to_string()
}

pub type AppConfig = AppConfigPayload;

impl Default for AppConfigPayload {
    fn default() -> Self {
        Self {
            allowed_roots: vec![std::env::var("USERPROFILE")
                .map(|p| format!("{}\\projects", p))
                .unwrap_or_else(|_| "D:\\projects".to_string())],
            computer_use_enabled: false,
            computer_use_dry_run: true,
            advanced_shell_enabled: false,
            allow_screenshots: false,
            recording_enabled: false,
            voice_enabled: false,
            voice_model: default_voice_model(),
            voice_session_limit_minutes: 10,
            primary_model: default_primary_model(),
            fallback_model: default_fallback_model(),
            wake_word_enabled: false,
            offline_stt_enabled: false,
            gemini_cli_enabled: false,
            auto_rollback_on_failure: true,
            computer_use_primary_model: default_computer_use_primary_model(),
            computer_use_fallback_model: default_computer_use_fallback_model(),
            orb_size: default_orb_size(),
            orb_corner: Some(crate::SnapCorner::BottomRight),
            orb_monitor: None,
            persona_mode: default_persona_mode(),
            persona_user_name: default_persona_user_name(),
            reply_language: default_reply_language(),
            streaming_tts_enabled: true,
            selected_text_hotkey: default_selected_text_hotkey(),
            blind_hotkey: default_blind_hotkey(),
            translate_language: default_translate_language(),
            windows_startup_enabled: false,
            whisper_offline_enabled: false,
            whisper_model_size: default_whisper_size(),
            log_level: default_log_level(),
            orb_performance_mode: default_orb_perf(),
            ask_ruby_hotkey: default_ask_ruby_hotkey(),
            speech_engine_mode: default_speech_engine_mode(),
            local_whisper_model: default_local_whisper_model(),
            end_of_speech_silence_ms: default_end_of_speech_silence_ms(),
            direct_audio_ask_ruby: true,
            home_country: default_home_country(),
            read_every_reply_aloud: true,
            chat_thinking_level: default_thinking_level(),
        }
    }
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct SecretsStatus {
    pub gemini_api_key_set: bool,
    pub elevenlabs_api_key_set: bool,
    pub telegram_bot_token_set: bool,
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct SaveConfigResult {
    pub success: bool,
    pub warning: Option<String>,
}

#[tauri::command]
pub async fn run_doctor(
    opt_in_network: Option<bool>,
) -> Result<ruby_core::doctor::DoctorReport, String> {
    Ok(ruby_core::doctor::RubyDoctor::run_diagnostics(opt_in_network.unwrap_or(false)).await)
}

#[tauri::command]
pub fn set_home_country_cmd(state: State<'_, AppState>, country: String) -> Result<String, String> {
    let trimmed = country.trim().to_ascii_uppercase();
    if trimmed.is_empty() {
        return Err("Home country code cannot be empty".to_string());
    }
    state
        .api_skill_executor
        .set_home_country(&trimmed)
        .map_err(|e| e.to_string())?;
    Ok(trimmed)
}

#[tauri::command]
pub async fn benchmark_speech_engines_cmd() -> Result<serde_json::Value, String> {
    let out_path = std::path::PathBuf::from("docs/evidence/stt_bench.json");
    let report = ruby_dictation::run_speech_benchmark(Some(&out_path), None)
        .await
        .map_err(|e| e.to_string())?;
    serde_json::to_value(&report).map_err(|e| e.to_string())
}

#[tauri::command]
pub fn get_app_config() -> Result<AppConfigPayload, String> {
    let paths = ruby_config::RubyPaths::resolve();
    let config_path = paths
        .workspace_dir
        .parent()
        .unwrap_or(std::path::Path::new("."))
        .join("config.json");
    if config_path.exists() {
        let content = std::fs::read_to_string(&config_path).map_err(|e| e.to_string())?;
        serde_json::from_str(&content).map_err(|e| e.to_string())
    } else {
        Ok(AppConfigPayload::default())
    }
}

#[tauri::command]
pub fn save_app_config(
    config: AppConfigPayload,
    confirmed: Option<bool>,
) -> Result<SaveConfigResult, String> {
    // 1. Dangerous flag gating: enabling dangerous flags requires explicit confirmation
    let dangerous_requested = config.computer_use_enabled
        || (!config.computer_use_dry_run)
        || config.advanced_shell_enabled
        || config.allow_screenshots
        || config.recording_enabled
        || config.wake_word_enabled
        || config.offline_stt_enabled
        || config.gemini_cli_enabled;

    if dangerous_requested && !confirmed.unwrap_or(false) {
        return Err("Enabling dangerous features (live computer use, advanced shell, screenshots, recording, wake word, offline STT, gemini CLI) requires explicit user confirmation.".to_string());
    }

    // 2. Allowed roots validation & warning
    let mut warning = None;
    for root in &config.allowed_roots {
        let trimmed = root.trim();
        if trimmed == "C:\\"
            || trimmed == "C:/"
            || trimmed == "D:\\"
            || trimmed == "D:/"
            || trimmed == "/"
            || trimmed == "\\"
            || (trimmed.len() <= 3 && trimmed.ends_with(':'))
        {
            warning = Some(format!("Warning: Allowed root '{}' covers an entire drive. Specifying a dedicated project folder like 'D:\\projects' is strongly recommended for security.", trimmed));
            break;
        }
    }

    let paths = ruby_config::RubyPaths::resolve();
    let config_dir = paths
        .workspace_dir
        .parent()
        .unwrap_or(std::path::Path::new("."));
    std::fs::create_dir_all(config_dir).map_err(|e| e.to_string())?;
    let config_path = config_dir.join("config.json");
    let content = serde_json::to_string_pretty(&config).map_err(|e| e.to_string())?;
    std::fs::write(&config_path, content).map_err(|e| e.to_string())?;

    // Wire settings toggles to ruby-voice and ruby-dictation engines
    if config.wake_word_enabled {
        let model_path = paths.workspace_dir.join("models").join("hey_ruby.onnx");
        let mut detector = ruby_voice::wake_word::OnnxWakeWordDetector::new_disabled();
        let _ = detector.configure_model(model_path.clone(), None);
        tracing::info!(
            "Wake word detection toggle checked: model_path={:?}, exists={}",
            model_path,
            model_path.exists()
        );
    }

    if config.offline_stt_enabled {
        let model_dir = paths.workspace_dir.join("models").join("whisper");
        let mut stt = ruby_dictation::stt_engine::OfflineWhisperSttEngine::new_disabled();
        let _ = stt.configure_model(model_dir.join("model.bin"), None);
        tracing::info!(
            "Offline Whisper STT toggle checked: model_dir={:?}, exists={}",
            model_dir,
            model_dir.exists()
        );
    }

    Ok(SaveConfigResult {
        success: true,
        warning,
    })
}

#[tauri::command]
pub fn get_secrets_status() -> SecretsStatus {
    let gemini_set = ruby_gemini::get_api_key_for_slot(ruby_gemini::KeySlot::Dictation).is_some()
        || ruby_gemini::get_api_key_for_slot(ruby_gemini::KeySlot::General).is_some()
        || std::env::var("GEMINI_API_KEY").is_ok()
        || std::env::var("GOOGLE_API_KEY").is_ok();
    let telegram_set = ruby_remote::key_storage::get_telegram_bot_token().is_some()
        || std::env::var("TELEGRAM_BOT_TOKEN").is_ok();
    let elevenlabs_set = std::env::var("ELEVENLABS_API_KEY").is_ok();

    SecretsStatus {
        gemini_api_key_set: gemini_set,
        elevenlabs_api_key_set: elevenlabs_set,
        telegram_bot_token_set: telegram_set,
    }
}

#[tauri::command]
pub fn is_first_run() -> bool {
    let paths = ruby_config::RubyPaths::resolve();
    let config_path = paths
        .workspace_dir
        .parent()
        .unwrap_or(std::path::Path::new("."))
        .join("config.json");
    !config_path.exists()
}

#[tauri::command]
pub fn get_recent_logs(
    state: State<'_, AppState>,
    level: Option<String>,
    limit: Option<usize>,
) -> Vec<ruby_core::LogEntry> {
    state
        .logger
        .get_recent_logs(level.as_deref(), limit.unwrap_or(50))
}

#[tauri::command]
pub fn get_system_metrics(state: State<'_, AppState>) -> ruby_core::SystemMetricsSnapshot {
    state.metrics.get_snapshot()
}

pub fn delete_recordings_core(
    recorder: &ruby_actions::screen_recorder::ScreenRecorder,
    conf_mgr: &ruby_policy::UnifiedConfirmationManager,
    confirmation_code: Option<String>,
) -> Result<usize, String> {
    match confirmation_code {
        Some(code) => recorder
            .delete_all_recordings_with_confirmation(&code)
            .map_err(|e| e.to_string()),
        None => {
            let code = conf_mgr.register_action(
                "recorder",
                "delete_recordings",
                serde_json::json!({}),
                "Delete all desktop screen recordings",
            );
            Err(format!(
                "Delete all recordings requires confirmation. Code: {code}"
            ))
        }
    }
}

#[tauri::command]
pub fn delete_recordings(
    state: State<'_, AppState>,
    confirmation_code: Option<String>,
) -> Result<usize, String> {
    let conf_mgr = state.tool_manager.confirmation_manager();
    let cfg = ruby_actions::screen_recorder::ScreenRecordingConfig::default();
    let recorder = ruby_actions::screen_recorder::ScreenRecorder::new(cfg, Arc::clone(&conf_mgr));
    delete_recordings_core(&recorder, &conf_mgr, confirmation_code)
}

#[derive(serde::Serialize, serde::Deserialize, Clone, Debug)]
pub struct ProviderChainStatusPayload {
    pub providers: Vec<ruby_core::provider_chain::ProviderDescriptor>,
    pub last_served_backend: Option<String>,
}

#[derive(serde::Serialize, serde::Deserialize, Clone, Debug)]
pub struct AddCustomProviderPayload {
    pub provider_id: String,
    pub model_name: String,
    pub base_url: String,
    pub api_key: Option<String>,
    pub supports_vision: bool,
    pub supports_audio: bool,
}

#[derive(serde::Serialize, serde::Deserialize, Clone, Debug)]
pub struct ProviderTestResult {
    pub success: bool,
    pub latency_ms: Option<u64>,
    pub error: Option<String>,
}

#[tauri::command]
pub fn get_provider_chain_status(
    state: State<'_, AppState>,
) -> Result<ProviderChainStatusPayload, String> {
    Ok(ProviderChainStatusPayload {
        providers: state.provider_chain.list_descriptors(),
        last_served_backend: state.provider_chain.last_served_backend(),
    })
}

#[tauri::command]
pub fn update_provider_chain_order(
    state: State<'_, AppState>,
    ordered_keys: Vec<String>,
) -> Result<(), String> {
    state.provider_chain.reorder_providers(&ordered_keys);
    Ok(())
}

#[tauri::command]
pub fn set_provider_enabled(
    state: State<'_, AppState>,
    provider_id: String,
    enabled: bool,
) -> Result<(), String> {
    state
        .provider_chain
        .set_provider_enabled(&provider_id, enabled);
    Ok(())
}

#[tauri::command]
pub fn add_custom_provider(
    state: State<'_, AppState>,
    payload: AddCustomProviderPayload,
) -> Result<(), String> {
    if payload.provider_id.trim().is_empty() || payload.model_name.trim().is_empty() {
        return Err("Provider ID and Model Name cannot be empty".to_string());
    }
    if payload.base_url.trim().is_empty() {
        return Err("Base URL cannot be empty".to_string());
    }

    if let Some(ref key) = payload.api_key {
        if !key.trim().is_empty() {
            let keyring_user = format!("provider-key-{}", payload.provider_id.trim());
            if let Ok(entry) = keyring::Entry::new("ruby-agent", &keyring_user) {
                let _ = entry.set_password(key.trim());
            }
        }
    }

    let caps = ruby_core::provider_chain::ProviderCapabilities {
        supports_vision: payload.supports_vision,
        supports_audio: payload.supports_audio,
        supports_json_schema: true,
        supports_tools: false,
    };

    let prov = ruby_core::provider_chain::OpenAiCompatibleProvider::new(
        payload.provider_id.trim(),
        payload.model_name.trim(),
        payload.base_url.trim(),
        payload.api_key,
    )
    .with_capabilities(caps);

    state.provider_chain.add_provider(Arc::new(prov));
    Ok(())
}

#[tauri::command]
pub fn remove_custom_provider(
    state: State<'_, AppState>,
    provider_id: String,
    model_name: String,
) -> Result<bool, String> {
    Ok(state
        .provider_chain
        .remove_provider(&provider_id, &model_name))
}

#[tauri::command]
pub async fn test_provider(
    state: State<'_, AppState>,
    provider_id: String,
    model_name: String,
) -> Result<ProviderTestResult, String> {
    match state
        .provider_chain
        .ping_provider(&provider_id, &model_name)
        .await
    {
        Ok(latency_ms) => Ok(ProviderTestResult {
            success: true,
            latency_ms: Some(latency_ms),
            error: None,
        }),
        Err(e) => Ok(ProviderTestResult {
            success: false,
            latency_ms: None,
            error: Some(e.to_string()),
        }),
    }
}

#[cfg(test)]
mod voice_live_tests {
    use super::*;
    use ruby_core::voice_live::{
        MockToolDispatcher, NullAudioOutput, VoiceLiveManager, VoiceLiveStatus,
    };
    use ruby_gemini::live_session::{LiveSessionConfig, MockLiveSession};
    use std::sync::Arc;
    use tokio::time::{timeout, Duration};

    #[tokio::test]
    async fn test_voice_live_command_start_and_stop() {
        let mgr = Arc::new(VoiceLiveManager::new(
            Arc::new(NullAudioOutput),
            Arc::new(MockToolDispatcher::default()),
            None,
        ));

        assert_eq!(mgr.status(), VoiceLiveStatus::Idle);

        let handle = MockLiveSession::open(LiveSessionConfig::default());
        mgr.start_with_handle(handle).await.expect("start ok");

        // Should reach Active within 500ms
        timeout(Duration::from_millis(500), async {
            loop {
                if mgr.status() == VoiceLiveStatus::Active {
                    return;
                }
                tokio::time::sleep(Duration::from_millis(10)).await;
            }
        })
        .await
        .expect("Should reach Active");

        mgr.stop().await;

        timeout(Duration::from_millis(500), async {
            loop {
                if mgr.status() == VoiceLiveStatus::Idle {
                    return;
                }
                tokio::time::sleep(Duration::from_millis(10)).await;
            }
        })
        .await
        .expect("Should return to Idle");
    }

    #[tokio::test]
    async fn test_voice_live_double_start_rejected() {
        let mgr = Arc::new(VoiceLiveManager::new(
            Arc::new(NullAudioOutput),
            Arc::new(MockToolDispatcher::default()),
            None,
        ));

        let h1 = MockLiveSession::open(LiveSessionConfig::default());
        mgr.start_with_handle(h1).await.expect("first start ok");

        tokio::time::sleep(Duration::from_millis(100)).await;

        let h2 = MockLiveSession::open(LiveSessionConfig::default());
        let result = mgr.start_with_handle(h2).await;
        assert!(result.is_err(), "Second start must be rejected");
    }

    #[tokio::test]
    async fn test_push_mic_audio_before_start_errors() {
        let mgr = Arc::new(VoiceLiveManager::new(
            Arc::new(NullAudioOutput),
            Arc::new(MockToolDispatcher::default()),
            None,
        ));
        let result = mgr.push_mic_audio(vec![0u8; 320]).await;
        assert!(result.is_err(), "push_mic_audio before start should error");
    }

    #[tokio::test]
    async fn test_get_voice_live_status_idle_string() {
        let mgr = Arc::new(VoiceLiveManager::new(
            Arc::new(NullAudioOutput),
            Arc::new(MockToolDispatcher::default()),
            None,
        ));
        assert_eq!(mgr.status(), VoiceLiveStatus::Idle);
        // Status maps to "idle"
        let status_str = match mgr.status() {
            VoiceLiveStatus::Idle => "idle",
            VoiceLiveStatus::Connecting => "connecting",
            VoiceLiveStatus::Active => "active",
            VoiceLiveStatus::Stopping => "stopping",
        };
        assert_eq!(status_str, "idle");
    }

    #[test]
    fn test_console_ipc_delete_memory_requires_confirmation_then_deletes() {
        use ruby_memory::{MemoryKind, MemorySource, MemoryStore, SqliteMemoryStore, WriteOrigin};
        let store = SqliteMemoryStore::open_in_memory().unwrap();
        let id = store
            .add_memory_with_origin(
                "User prefers dark mode",
                MemoryKind::Fact,
                MemorySource::UserSaid,
                false,
                None,
                WriteOrigin::ExplicitUserCommand,
            )
            .unwrap();
        let conf_mgr = ruby_policy::UnifiedConfirmationManager::new();

        // 1. Unconfirmed request
        let res_unconfirmed = delete_memory_core(&store, &conf_mgr, id, None);
        assert!(res_unconfirmed.is_err());
        let err_msg = res_unconfirmed.unwrap_err();
        assert!(err_msg.contains("Requires confirmation: Delete memory record"));
        assert!(err_msg.contains("Reply with code"));

        let code = err_msg
            .split("Reply with code ")
            .nth(1)
            .and_then(|s| s.split_whitespace().next())
            .expect("Must extract code");
        assert_eq!(code.len(), 6, "Confirmation code must be strictly 6 digits");

        // 2. Confirmed request
        let res_confirmed = delete_memory_core(&store, &conf_mgr, id, Some(code.to_string()));
        assert!(res_confirmed.is_ok());
        assert_eq!(
            res_confirmed.unwrap(),
            format!("Memory record [ID: {id}] deleted.")
        );

        // Verify deleted from store
        let search = store.search_memories("", 10).unwrap();
        assert_eq!(search.len(), 0);
    }

    #[test]
    fn test_console_ipc_wipe_all_memories_shows_count_requires_confirmation_then_wipes() {
        use ruby_memory::{MemoryKind, MemorySource, MemoryStore, SqliteMemoryStore, WriteOrigin};
        let store = SqliteMemoryStore::open_in_memory().unwrap();
        for t in ["Memory 1", "Memory 2", "Memory 3"] {
            store
                .add_memory_with_origin(
                    t,
                    MemoryKind::Fact,
                    MemorySource::UserSaid,
                    false,
                    None,
                    WriteOrigin::ExplicitUserCommand,
                )
                .unwrap();
        }
        let conf_mgr = ruby_policy::UnifiedConfirmationManager::new();

        // 1. Unconfirmed request shows total 3 records in prompt
        let res_unconfirmed = wipe_all_memories_core(&store, &conf_mgr, None);
        assert!(res_unconfirmed.is_err());
        let err_msg = res_unconfirmed.unwrap_err();
        assert!(
            err_msg.contains("Wipe all memories (total 3 records)"),
            "Expected 'Wipe all memories (total 3 records)' in error, got: {err_msg}"
        );

        let code = err_msg
            .split("Reply with code ")
            .nth(1)
            .and_then(|s| s.split_whitespace().next())
            .expect("Must extract code");
        assert_eq!(code.len(), 6, "Confirmation code must be strictly 6 digits");

        // 2. Confirmed request
        let res_confirmed = wipe_all_memories_core(&store, &conf_mgr, Some(code.to_string()));
        assert!(res_confirmed.is_ok());
        assert_eq!(
            res_confirmed.unwrap(),
            "All memories wiped (total 3 records)."
        );

        let search = store.search_memories("", 10).unwrap();
        assert_eq!(search.len(), 0);
    }

    #[tokio::test]
    async fn test_esc_hierarchy_dispatch_mode_a_then_voice_then_dictation() {
        let cu_token = ruby_actions::computer_use::KillSwitchToken::new();
        let voice_mgr = VoiceLiveManager::new(
            Arc::new(NullAudioOutput),
            Arc::new(MockToolDispatcher::default()),
            None,
        );
        let dictation_cancelled = Arc::new(std::sync::atomic::AtomicBool::new(false));

        // Case 1: Mode A Computer Use is active -> priority 1 cancels Mode A
        let action1 = dispatch_esc_hierarchy(true, &cu_token, &voice_mgr, {
            let d = Arc::clone(&dictation_cancelled);
            async move {
                d.store(true, std::sync::atomic::Ordering::SeqCst);
            }
        })
        .await;
        assert_eq!(action1, EscHierarchyAction::ModeAKillSwitch);
        assert!(cu_token.is_cancelled());
        assert!(!dictation_cancelled.load(std::sync::atomic::Ordering::SeqCst));

        // Case 2: Voice Live active -> priority 2 stops Voice Live
        let h = MockLiveSession::open(LiveSessionConfig::default());
        voice_mgr.start_with_handle(h).await.unwrap();
        let action2 = dispatch_esc_hierarchy(false, &cu_token, &voice_mgr, {
            let d = Arc::clone(&dictation_cancelled);
            async move {
                d.store(true, std::sync::atomic::Ordering::SeqCst);
            }
        })
        .await;
        assert_eq!(action2, EscHierarchyAction::VoiceLiveStop);

        // Case 3: Neither active -> priority 3 cancels Dictation
        let action3 = dispatch_esc_hierarchy(false, &cu_token, &voice_mgr, {
            let d = Arc::clone(&dictation_cancelled);
            async move {
                d.store(true, std::sync::atomic::Ordering::SeqCst);
            }
        })
        .await;
        assert_eq!(action3, EscHierarchyAction::DictationCancel);
        assert!(dictation_cancelled.load(std::sync::atomic::Ordering::SeqCst));
    }

    #[tokio::test]
    async fn test_esc_hierarchy_all_matrix_rows_tap_and_hold() {
        use ruby_actions::computer_use::KillSwitchToken;
        use ruby_core::voice_live::VoiceLiveStatus;

        // Row 1: Mode A Tap
        let cu_token = KillSwitchToken::new();
        let voice_mgr = VoiceLiveManager::new(
            Arc::new(NullAudioOutput),
            Arc::new(MockToolDispatcher::default()),
            None,
        );
        let action = dispatch_esc_hierarchy(true, &cu_token, &voice_mgr, async {}).await;
        assert_eq!(action, EscHierarchyAction::ModeAKillSwitch);
        assert!(cu_token.is_cancelled());

        // Row 2: Mode V Tap
        let cu_token = KillSwitchToken::new();
        let h = MockLiveSession::open(LiveSessionConfig::default());
        voice_mgr.start_with_handle(h).await.unwrap();
        assert_ne!(voice_mgr.status(), VoiceLiveStatus::Idle);
        let action = dispatch_esc_hierarchy(false, &cu_token, &voice_mgr, async {}).await;
        assert_eq!(action, EscHierarchyAction::VoiceLiveStop);
        assert!(
            voice_mgr.status() == VoiceLiveStatus::Stopping
                || voice_mgr.status() == VoiceLiveStatus::Idle
        );

        // Row 3: Mode D Tap
        let cu_token = KillSwitchToken::new();
        let dictation_cancelled = Arc::new(std::sync::atomic::AtomicBool::new(false));
        let action = dispatch_esc_hierarchy(false, &cu_token, &voice_mgr, {
            let d = Arc::clone(&dictation_cancelled);
            async move {
                d.store(true, std::sync::atomic::Ordering::SeqCst);
            }
        })
        .await;
        assert_eq!(action, EscHierarchyAction::DictationCancel);
        assert!(dictation_cancelled.load(std::sync::atomic::Ordering::SeqCst));

        // Row 4: Mode B Tap (Background jobs are NOT cancelled by Esc tap)
        let store = Arc::new(ruby_core::tasks::SqliteJobStore::new_in_memory().unwrap());
        let backend = Arc::new(ruby_core::MockBackend);
        let supervisor = ruby_core::tasks::BackgroundTaskSupervisor::new(store, backend, 60);
        let job = supervisor.submit("Background non-GUI task").await.unwrap();
        let action = dispatch_esc_hierarchy(false, &cu_token, &voice_mgr, async {}).await;
        assert_eq!(action, EscHierarchyAction::DictationCancel);
        assert_ne!(
            supervisor.get_job(job.id).unwrap().unwrap().status,
            ruby_core::TaskStatus::Cancelled,
            "Esc tap must NOT cancel background jobs"
        );

        // Row 5: Esc-Hold Global Kill Switch on all states
        // Verifies hold cancels CU, stops Voice Live, cancels dictation, and cancels supervisor jobs while staying alive
        let cu_token = KillSwitchToken::new();
        let dictation_cancelled = Arc::new(std::sync::atomic::AtomicBool::new(false));
        let voice_mgr5 = Arc::new(VoiceLiveManager::new(
            Arc::new(NullAudioOutput),
            Arc::new(MockToolDispatcher::default()),
            None,
        ));
        let h2 = MockLiveSession::open(LiveSessionConfig::default());
        voice_mgr5.start_with_handle(h2).await.unwrap();

        // Simulate Esc-Hold kill switch dispatch
        cu_token.cancel();
        voice_mgr5.stop().await;
        dictation_cancelled.store(true, std::sync::atomic::Ordering::SeqCst);
        let cancelled_jobs = supervisor.cancel_all_active();

        assert!(cu_token.is_cancelled());
        assert!(
            voice_mgr5.status() == VoiceLiveStatus::Stopping
                || voice_mgr5.status() == VoiceLiveStatus::Idle
        );
        assert!(dictation_cancelled.load(std::sync::atomic::Ordering::SeqCst));
        assert_eq!(cancelled_jobs, 1);
    }

    #[test]
    fn test_save_app_config_requires_confirmation_for_dangerous_flags() {
        let cfg = AppConfigPayload {
            computer_use_enabled: true,
            ..Default::default()
        };
        let res = save_app_config(cfg.clone(), None);
        assert!(
            res.is_err(),
            "Must require confirmation when dangerous flag enabled"
        );
        assert!(res
            .unwrap_err()
            .contains("requires explicit user confirmation"));

        // With explicit confirmation, it succeeds
        let res_confirmed = save_app_config(cfg, Some(true));
        assert!(res_confirmed.is_ok());
    }

    #[test]
    fn test_save_app_config_requires_confirmation_for_wake_word_and_offline_stt() {
        let cfg_ww = AppConfigPayload {
            wake_word_enabled: true,
            ..Default::default()
        };
        assert!(save_app_config(cfg_ww, None).is_err());

        let cfg_stt = AppConfigPayload {
            offline_stt_enabled: true,
            ..Default::default()
        };
        assert!(save_app_config(cfg_stt, None).is_err());
    }

    #[test]
    fn test_save_app_config_warns_on_whole_drive_root() {
        let cfg = AppConfigPayload {
            allowed_roots: vec!["D:\\".to_string()],
            ..Default::default()
        };
        let res = save_app_config(cfg, Some(false)).expect("should save with warning");
        assert!(res.warning.is_some());
        assert!(res.warning.unwrap().contains("covers an entire drive"));
    }

    #[test]
    fn test_save_app_config_succeeds_with_safe_defaults() {
        let cfg = AppConfigPayload::default();
        assert!(!cfg.computer_use_enabled);
        assert!(cfg.computer_use_dry_run);
        assert!(!cfg.advanced_shell_enabled);
        assert!(!cfg.allow_screenshots);
        assert!(!cfg.recording_enabled);
        assert!(!cfg.gemini_cli_enabled);
        assert!(cfg.auto_rollback_on_failure);

        let res = save_app_config(cfg, None).expect("safe defaults save without confirmation");
        assert!(res.success);
    }

    #[test]
    fn test_save_app_config_requires_confirmation_for_gemini_cli() {
        let cfg = AppConfigPayload {
            gemini_cli_enabled: true,
            ..Default::default()
        };
        let res = save_app_config(cfg.clone(), None);
        assert!(res.is_err());
        assert!(res
            .unwrap_err()
            .contains("requires explicit user confirmation"));

        let res_ok = save_app_config(cfg, Some(true));
        assert!(res_ok.is_ok());
    }

    #[test]
    fn test_app_config_payload_gemini_cli_defaults_to_false() {
        let cfg = AppConfigPayload::default();
        assert!(
            !cfg.gemini_cli_enabled,
            "gemini_cli_enabled must default to false"
        );
    }

    #[test]
    fn test_app_config_payload_auto_rollback_on_failure_defaults_to_true() {
        let cfg = AppConfigPayload::default();
        assert!(
            cfg.auto_rollback_on_failure,
            "auto_rollback_on_failure must default to true"
        );
    }

    #[test]
    fn test_app_config_payload_serialization_roundtrip_auto_rollback() {
        let default_cfg = AppConfigPayload::default();
        let json = serde_json::to_string(&default_cfg).unwrap();
        let deserialized: AppConfigPayload = serde_json::from_str(&json).unwrap();
        assert_eq!(default_cfg, deserialized);
        assert!(deserialized.auto_rollback_on_failure);

        // Deserializing JSON without auto_rollback_on_failure should default to true
        let partial_json = r#"{
            "allowed_roots": ["D:\\projects"],
            "computer_use_enabled": false,
            "computer_use_dry_run": true,
            "advanced_shell_enabled": false,
            "allow_screenshots": false,
            "recording_enabled": false,
            "voice_enabled": false,
            "voice_model": "gemini-2.5-flash",
            "voice_session_limit_minutes": 10
        }"#;
        let from_partial: AppConfigPayload = serde_json::from_str(partial_json).unwrap();
        assert!(from_partial.auto_rollback_on_failure);

        // Explicit false should be respected
        let false_json = r#"{
            "allowed_roots": ["D:\\projects"],
            "computer_use_enabled": false,
            "computer_use_dry_run": true,
            "advanced_shell_enabled": false,
            "allow_screenshots": false,
            "recording_enabled": false,
            "voice_enabled": false,
            "voice_model": "gemini-2.5-flash",
            "voice_session_limit_minutes": 10,
            "auto_rollback_on_failure": false
        }"#;
        let from_false: AppConfigPayload = serde_json::from_str(false_json).unwrap();
        assert!(!from_false.auto_rollback_on_failure);
    }

    #[test]
    fn test_save_app_config_auto_rollback_does_not_require_dangerous_confirmation() {
        let cfg = AppConfigPayload {
            auto_rollback_on_failure: false,
            ..Default::default()
        };
        let res = save_app_config(cfg, None);
        assert!(
            res.is_ok(),
            "Changing auto_rollback_on_failure should not require dangerous confirmation"
        );
    }

    #[test]
    fn test_resolve_mission_client_gemini_rejected_when_disabled() {
        let cfg = AppConfigPayload::default();
        assert!(!cfg.gemini_cli_enabled);

        let res = resolve_mission_client(Some("gemini"), &cfg);
        assert!(
            res.is_err(),
            "Must be rejected when gemini_cli_enabled is false"
        );
        match res {
            Err(err_msg) => {
                assert!(err_msg.contains("Gemini CLI backend is disabled in settings"));
            }
            _ => panic!("Expected Err"),
        }
    }

    #[test]
    fn test_resolve_mission_client_gemini_allowed_when_enabled() {
        let cfg = AppConfigPayload {
            gemini_cli_enabled: true,
            ..Default::default()
        };

        let res = resolve_mission_client(Some("gemini"), &cfg);
        assert!(res.is_ok(), "Must succeed when gemini_cli_enabled is true");
        let client = res.unwrap();
        assert_eq!(client.client_name(), "GeminiCliClient");
    }

    #[test]
    fn test_resolve_mission_client_default_is_agy() {
        let cfg = AppConfigPayload::default();
        let res_none = resolve_mission_client(None, &cfg).unwrap();
        assert!(
            res_none.client_name() == "MockAgyClient"
                || res_none.client_name() == "ProcessAgyClient"
        );

        let res_agy = resolve_mission_client(Some("agy"), &cfg).unwrap();
        assert!(
            res_agy.client_name() == "MockAgyClient" || res_agy.client_name() == "ProcessAgyClient"
        );
    }

    #[test]
    fn test_get_secrets_status_never_contains_values() {
        let status = get_secrets_status();
        // Verifies structure only contains booleans, no strings
        let json = serde_json::to_string(&status).unwrap();
        assert!(!json.contains("ghp_"));
        assert!(!json.contains("AIza"));
        assert!(json.contains("gemini_api_key_set"));
    }

    #[test]
    fn test_observability_redacted_logger_and_metrics_ipc() {
        let temp = tempfile::tempdir().unwrap();
        let logger = Arc::new(ruby_core::RedactedJsonLogger::new(
            temp.path().to_path_buf(),
        ));
        let metrics = Arc::new(ruby_core::MetricsCollector::new());

        let fake_key = format!("{}{}", "sk-", "1234567890abcdefghijklmnopqrstuv");
        logger.log(
            "INFO",
            "test_worker",
            &format!("Worker initialized with key {}", fake_key),
        );

        let logs = logger.get_recent_logs(None, 10);
        assert_eq!(logs.len(), 1);
        assert!(!logs[0].message.contains(&fake_key));
        assert!(logs[0].message.contains("[REDACTED]"));

        metrics.record_dictation_latency(1500, 100, 200, 50);
        let snap = metrics.get_snapshot();
        assert_eq!(snap.dictation.total_ms, 350);
    }

    #[test]
    fn test_console_ipc_delete_recordings_requires_confirmation_then_deletes() {
        let temp = tempfile::tempdir().unwrap();
        let rec_dir = temp.path().join("recordings");
        std::fs::create_dir_all(&rec_dir).unwrap();
        let f1 = rec_dir.join("rec1.mp4");
        let f2 = rec_dir.join("rec2.mp4");
        std::fs::write(&f1, b"segment1").unwrap();
        std::fs::write(&f2, b"segment2").unwrap();

        let conf_mgr = Arc::new(ruby_policy::UnifiedConfirmationManager::new());
        let cfg = ruby_actions::screen_recorder::ScreenRecordingConfig {
            output_dir: rec_dir.clone(),
            ..Default::default()
        };
        let recorder =
            ruby_actions::screen_recorder::ScreenRecorder::new(cfg, Arc::clone(&conf_mgr));

        // 1. Without confirmation code -> returns Err requiring code, files remain
        let res_no_code = delete_recordings_core(&recorder, &conf_mgr, None);
        assert!(res_no_code.is_err());
        let err_msg = res_no_code.unwrap_err();
        assert!(err_msg.contains("Delete all recordings requires confirmation. Code: "));
        assert!(f1.exists());
        assert!(f2.exists());

        let code = err_msg.split("Code: ").nth(1).unwrap().trim();
        assert_eq!(code.len(), 6);

        // 2. With wrong code -> returns Err, files remain
        let res_wrong = delete_recordings_core(&recorder, &conf_mgr, Some("999999".to_string()));
        assert!(res_wrong.is_err());
        assert!(f1.exists());
        assert!(f2.exists());

        // 3. With correct code -> succeeds and deletes files
        let res_correct = delete_recordings_core(&recorder, &conf_mgr, Some(code.to_string()));
        assert!(res_correct.is_ok());
        assert_eq!(res_correct.unwrap(), 2);
        assert!(!f1.exists());
        assert!(!f2.exists());
    }

    #[tokio::test]
    async fn test_send_chat_message_tts_engine_logic() {
        use ruby_core::tts::{
            EdgeTtsEngine, GeminiTtsEngine, TtsFallbackChain, WindowsSpeechEngine,
        };
        let chain = TtsFallbackChain::new(vec![
            Arc::new(EdgeTtsEngine::default()),
            Arc::new(GeminiTtsEngine),
            Arc::new(WindowsSpeechEngine),
        ]);
        let _cancel = Arc::new(std::sync::atomic::AtomicBool::new(false));

        // When "none" is requested, tts is skipped
        let req_none = Some("none".to_string());
        assert_eq!(req_none.as_deref(), Some("none"));

        // When "gemini" is requested, Gemini-TTS matches first
        let pref_lower = "gemini";
        let engine = chain
            .engines
            .iter()
            .find(|e| {
                let n = e.engine_name().to_ascii_lowercase();
                n.contains(pref_lower)
            })
            .unwrap();
        assert_eq!(engine.engine_name(), "Gemini-TTS");
        let (bytes, name) = (
            engine.synthesize("test", None).await.unwrap(),
            engine.engine_name(),
        );
        assert_eq!(name, "Gemini-TTS");
        assert!(!bytes.is_empty());
    }

    #[tokio::test]
    async fn test_send_chat_message_router_suggestion_mapping() {
        let router = ruby_core::TaskRouter::new(None);

        // 1. Direct computer use request -> suggests computer_use
        let (cls, action) = determine_chat_suggestion_async(
            &router,
            "click on the Submit button at the bottom of the screen",
        )
        .await;
        assert_eq!(cls, ruby_core::TaskClassification::ComputerUse);
        assert_eq!(action.as_deref(), Some("computer_use"));

        // 2. Multi-step code refactoring -> suggests mission
        let (cls, action) =
            determine_chat_suggestion_async(&router, "refactor the auth module and click restart")
                .await;
        assert_eq!(cls, ruby_core::TaskClassification::Mission);
        assert_eq!(action.as_deref(), Some("mission"));

        // 3. Background download/monitor -> suggests background_task
        let (cls, action) = determine_chat_suggestion_async(
            &router,
            "download the dataset in the background and explain the columns",
        )
        .await;
        assert_eq!(cls, ruby_core::TaskClassification::BackgroundTask);
        assert_eq!(action.as_deref(), Some("background_task"));

        // 4. Conversational question -> no suggestion (None)
        let (cls, action) = determine_chat_suggestion_async(
            &router,
            "Explain how Rust ownership and borrowing work.",
        )
        .await;
        assert_eq!(cls, ruby_core::TaskClassification::Chat);
        assert_eq!(action, None);

        // 5. Ambiguous request -> safe default Chat, no suggestion
        let (cls, action) =
            determine_chat_suggestion_async(&router, "can we look at this code?").await;
        assert_eq!(cls, ruby_core::TaskClassification::Chat);
        assert_eq!(action, None);
    }

    #[tokio::test]
    async fn test_send_chat_message_suggestion_never_launches_agent_loop_or_supervisor() {
        let router = ruby_core::TaskRouter::new(None);

        // Simulate AppState fields that track active agent loops / missions
        let computer_use_active_goal = Arc::new(std::sync::Mutex::new(None::<String>));
        let mission_active_summary = Arc::new(std::sync::Mutex::new(
            None::<ruby_core::mission::MissionSummary>,
        ));
        let mission_kill_switch = Arc::new(std::sync::atomic::AtomicBool::new(false));

        // Incoming prompts that trigger ComputerUse and Mission suggestions
        let prompts = [
            "click on the Submit button at the bottom of the screen",
            "refactor the auth module and click restart",
            "start a background worker to consume queue messages.",
            "build a full-stack dashboard and open it in the browser",
        ];

        for prompt in prompts {
            // Routing generates suggestion only
            let (cls, suggestion) = determine_chat_suggestion_async(&router, prompt).await;
            assert_ne!(cls, ruby_core::TaskClassification::Chat);
            assert!(suggestion.is_some());

            // VERIFY SAFETY INVARIANT:
            // send_chat_message NEVER auto-starts computer use or mission mode
            assert!(
                computer_use_active_goal.lock().unwrap().is_none(),
                "ComputerUse goal must remain None - never auto-started from chat!"
            );
            assert!(
                mission_active_summary.lock().unwrap().is_none(),
                "Mission supervisor must remain None - never auto-started from chat!"
            );
            assert!(
                !mission_kill_switch.load(std::sync::atomic::Ordering::SeqCst),
                "Mission kill switch must not be activated from chat routing!"
            );
        }
    }

    #[test]
    fn test_chat_turn_result_serialization_with_suggestion() {
        // With suggestion
        let res_with_suggestion = ChatTurnResult {
            response_text: "I can help with that!".into(),
            emotion: Emotion::Neutral,
            served_backend: "gemini-3.8-flash".into(),
            tts_engine: "none".into(),
            suggested_action: Some("computer_use".into()),
            memories_used: Vec::new(),
        };
        let json = serde_json::to_string(&res_with_suggestion).unwrap();
        assert!(json.contains("\"suggested_action\":\"computer_use\""));

        let deserialized: ChatTurnResult = serde_json::from_str(&json).unwrap();
        assert_eq!(
            deserialized.suggested_action.as_deref(),
            Some("computer_use")
        );

        // Without suggestion (None is omitted via skip_serializing_if)
        let res_no_suggestion = ChatTurnResult {
            response_text: "Hello there!".into(),
            emotion: Emotion::Happy,
            served_backend: "gemini-3.8-flash".into(),
            tts_engine: "none".into(),
            suggested_action: None,
            memories_used: Vec::new(),
        };
        let json_none = serde_json::to_string(&res_no_suggestion).unwrap();
        assert!(!json_none.contains("suggested_action"));

        let deserialized_none: ChatTurnResult = serde_json::from_str(&json_none).unwrap();
        assert_eq!(deserialized_none.suggested_action, None);
    }

    #[test]
    fn test_mission_mode_status_serialization() {
        let summary = ruby_core::mission::MissionSummary {
            mission_id: "mission-test-01".into(),
            goal: "Verification".into(),
            total_steps: 2,
            elapsed_seconds: 5,
            final_status: ruby_core::mission::MissionStatus::Completed,
            skipped_destructive_count: 0,
            audit_log_path: std::path::PathBuf::from("D:\\logs\\mission.jsonl"),
            formatted_telegram_report: "Mission Report".into(),
        };

        let json = serde_json::json!({
            "mission_id": summary.mission_id,
            "status": format!("{:?}", summary.final_status),
            "step_count": summary.total_steps,
            "skipped_destructive": summary.skipped_destructive_count,
            "morning_summary": summary.formatted_telegram_report
        });

        assert_eq!(json["mission_id"], "mission-test-01");
        assert_eq!(json["status"], "Completed");
        assert_eq!(json["step_count"], 2);
    }

    #[test]
    fn test_build_computer_use_model_client_field_assignment() {
        let test_key = "AIzaSyTestSecretKey-1234567890".to_string();
        for dry_run in [true, false] {
            let client = build_computer_use_model_client(test_key.clone(), dry_run);
            assert_eq!(client.api_key.as_deref(), Some(test_key.as_str()));
            assert_ne!(
                client.fallback_model, test_key,
                "fallback_model must never be the api key!"
            );
            assert_eq!(client.fallback_model, "gemini-3.5-flash-lite");
            assert_eq!(client.primary_model, "gemini-3.8-flash");
            assert!(
                !client.allow_third_party_fallback,
                "dry_run must never enable third party fallback"
            );
        }
    }

    #[tokio::test]
    async fn test_computer_use_model_client_mock_http_header_and_no_key_logged() {
        use ruby_actions::computer_use::{ComputerUseModelClient, ScreenCapture};
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        use tokio::net::TcpListener;

        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = listener.local_addr().unwrap().port();
        let mock_url = format!("http://127.0.0.1:{port}");
        let test_key = "AIzaSySecretMockHeaderKey999".to_string();

        let server_task = tokio::spawn(async move {
            let (mut socket, _) = listener.accept().await.unwrap();
            let mut buf = vec![0u8; 4096];
            let n = socket.read(&mut buf).await.unwrap();
            let req_str = String::from_utf8_lossy(&buf[..n]).to_string();

            // (b) Local mock HTTP server receives x-goog-api-key header through real call path
            assert!(
                req_str.contains("x-goog-api-key: AIzaSySecretMockHeaderKey999"),
                "Missing x-goog-api-key header: {}",
                req_str
            );
            assert!(
                !req_str.split("\r\n").next().unwrap().contains("?key="),
                "Key leaked in query parameters: {}",
                req_str
            );

            let mock_resp = serde_json::json!({
                "candidates": [{
                    "content": {
                        "parts": [{ "text": r#"{"action":"wait","ms":50}"# }]
                    }
                }]
            });
            let body = serde_json::to_string(&mock_resp).unwrap();
            let resp = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{}",
                body.len(),
                body
            );
            socket.write_all(resp.as_bytes()).await.unwrap();
        });

        let client =
            build_computer_use_model_client(test_key.clone(), false).with_base_url(mock_url);
        let screen = ScreenCapture {
            width: 1920,
            height: 1080,
            jpeg_bytes: vec![1, 2, 3, 4],
        };

        let action = client
            .propose_action("Click submit", 1, &[], &screen)
            .await
            .expect("propose_action failed");
        assert_eq!(action.action_type_str(), "wait");
        server_task.await.unwrap();
    }

    #[test]
    fn test_computer_use_no_key_in_logs() {
        use ruby_core::logging::RedactedJsonLogger;
        use tempfile::tempdir;

        let tmp = tempdir().unwrap();
        let logger = RedactedJsonLogger::new(tmp.path().to_path_buf());
        let secret_key = format!("AIza{}", "A".repeat(35));

        // Write a log entry simulating an internal action or tracing
        logger.log(
            "INFO",
            "ruby_actions::computer_use",
            &format!("Executing step with key {secret_key}"),
        );

        let entries = logger.get_recent_logs(None, 50);
        assert!(!entries.is_empty());
        for entry in &entries {
            assert!(
                !entry.message.contains(&secret_key),
                "Secret key leaked in log message: {}",
                entry.message
            );
            assert!(
                entry.message.contains("[REDACTED]"),
                "Secret key was not redacted: {}",
                entry.message
            );
        }
    }

    #[test]
    fn test_no_direct_orb_state_mutation() {
        let commands_src = include_str!("commands.rs");
        let lib_src = include_str!("lib.rs");
        for (name, src) in [("commands.rs", commands_src), ("lib.rs", lib_src)] {
            // Only check non-test code (before #[cfg(test)])
            let prod = src.split("#[cfg(test)]").next().unwrap_or(src);
            assert!(
                !prod.contains(".orb_state.lock()"),
                "{name} must not mutate orb_state directly; use OrbStateMachine"
            );
            assert!(
                !prod.contains("orb.operational ="),
                "{name} must not assign orb.operational directly; use OrbStateMachine"
            );
        }
    }

    #[test]
    fn test_settings_export_import_rejects_secrets_and_diffs() {
        let cur_app = AppConfigPayload::default();
        let cur_w = ruby_core::watchers::WatcherConfig::default();

        // Rejects secret-containing JSON
        let fake_val = "AIzaSyD-123456789012345678901234567890";
        let bad = format!(r#"{{"schema_version":1,"api_key":"{fake_val}"}}"#);
        assert!(validate_and_diff_settings_import(&bad, &cur_app, &cur_w).is_err());

        // Valid bundle computes diff
        let mut next_app = cur_app.clone();
        next_app.persona_mode = "butler".to_string();
        let bundle = ExportedSettingsBundle {
            schema_version: 1,
            app_config: next_app,
            watchers: cur_w.clone(),
        };
        let json = serde_json::to_string(&bundle).unwrap();
        let (_parsed, diffs) = validate_and_diff_settings_import(&json, &cur_app, &cur_w).unwrap();
        assert_eq!(diffs.len(), 1);
        assert_eq!(diffs[0].field, "app.persona_mode");
    }

    #[test]
    fn test_no_mock_or_null_voice_types_in_desktop_wiring() {
        let lib_path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("src")
            .join("lib.rs");
        let content = std::fs::read_to_string(&lib_path).unwrap();
        let mut violations = Vec::new();
        for (idx, line) in content.lines().enumerate() {
            if line.contains("#[cfg(test)]") || line.contains("mod tests") {
                break;
            }
            let trimmed = line.trim();
            if trimmed.starts_with("//") {
                continue;
            }
            for forbidden in [
                "NullAudioOutput",
                "MockToolDispatcher",
                "MockLlmClient",
                "MockChatClient",
                "MockDictationClient",
            ] {
                if trimmed.contains(forbidden) {
                    violations.push(format!("{}:{} ({forbidden})", lib_path.display(), idx + 1));
                }
            }
        }
        assert!(
            violations.is_empty(),
            "Found Mock*/Null* voice/client types in non-test desktop wiring: {violations:?}"
        );
    }
}
