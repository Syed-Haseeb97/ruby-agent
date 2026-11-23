# E2E Scenario E5: Session Lock Mode Split (Mode A Paused vs Mode B Continued)

**Execution Timestamp**: 1795425133
**Session Event**: `WTS_SESSION_LOCK` (Workstation locked)
**Mode A Task**: `task-c71b552f` (GUI Autonomous)
**Mode B Task**: `1a3e0897-c5fc-43b6-ab98-3fe9f8f69a26` (Background Non-GUI Job)

## Transcript Exchange
1. **[System Event]**: Windows Session locked by user (`Win+L`).
2. **[Mode A Safety Interceptor]**: Mode A requires interactive GUI desktop. Autonomous actions halted immediately.
3. **[Ruby -> Phone]**: `Desktop session locked: Mode A autonomous task paused for security. Mode B background tasks continue running.`
4. **[State Split Verification]**:
- Mode A Task (`task-c71b552f`): Status = `needs_input` (PAUSED)
- Mode B Job (`1a3e0897-c5fc-43b6-ab98-3fe9f8f69a26`): Status = `Completed` (CONTINUED EXECUTION)
5. **[Background Supervisor]**: Mode B Job `1a3e0897-c5fc-43b6-ab98-3fe9f8f69a26` completed in background.
6. **[Ruby -> Phone]**: `Background Job 1a3e0897-c5fc-43b6-ab98-3fe9f8f69a26 completed successfully.`
