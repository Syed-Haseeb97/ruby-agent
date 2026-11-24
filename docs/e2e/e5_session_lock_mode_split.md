# E2E Scenario E5: Session Lock Mode Split (Mode A Paused vs Mode B Continued)

**Execution Timestamp**: 1795504681
**Session Event**: `WTS_SESSION_LOCK` (Workstation locked)
**Mode A Task**: `task-c3bb8378` (GUI Autonomous)
**Mode B Task**: `d7a257f8-1a4c-4a75-81bf-9676aa5cca39` (Background Non-GUI Job)

## Transcript Exchange
1. **[System Event]**: Windows Session locked by user (`Win+L`).
2. **[Mode A Safety Interceptor]**: Mode A requires interactive GUI desktop. Autonomous actions halted immediately.
3. **[Ruby -> Phone]**: `Desktop session locked: Mode A autonomous task paused for security. Mode B background tasks continue running.`
4. **[State Split Verification]**:
- Mode A Task (`task-c3bb8378`): Status = `needs_input` (PAUSED)
- Mode B Job (`d7a257f8-1a4c-4a75-81bf-9676aa5cca39`): Status = `Completed` (CONTINUED EXECUTION)
5. **[Background Supervisor]**: Mode B Job `d7a257f8-1a4c-4a75-81bf-9676aa5cca39` completed in background.
6. **[Ruby -> Phone]**: `Background Job d7a257f8-1a4c-4a75-81bf-9676aa5cca39 completed successfully.`
