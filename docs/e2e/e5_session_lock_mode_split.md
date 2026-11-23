# E2E Scenario E5: Session Lock Mode Split (Mode A Paused vs Mode B Continued)

**Execution Timestamp**: 1795464147
**Session Event**: `WTS_SESSION_LOCK` (Workstation locked)
**Mode A Task**: `task-dc3a6370` (GUI Autonomous)
**Mode B Task**: `aaaa69c8-68cb-4109-a281-ad8c159e4e97` (Background Non-GUI Job)

## Transcript Exchange
1. **[System Event]**: Windows Session locked by user (`Win+L`).
2. **[Mode A Safety Interceptor]**: Mode A requires interactive GUI desktop. Autonomous actions halted immediately.
3. **[Ruby -> Phone]**: `Desktop session locked: Mode A autonomous task paused for security. Mode B background tasks continue running.`
4. **[State Split Verification]**:
- Mode A Task (`task-dc3a6370`): Status = `needs_input` (PAUSED)
- Mode B Job (`aaaa69c8-68cb-4109-a281-ad8c159e4e97`): Status = `Completed` (CONTINUED EXECUTION)
5. **[Background Supervisor]**: Mode B Job `aaaa69c8-68cb-4109-a281-ad8c159e4e97` completed in background.
6. **[Ruby -> Phone]**: `Background Job aaaa69c8-68cb-4109-a281-ad8c159e4e97 completed successfully.`
