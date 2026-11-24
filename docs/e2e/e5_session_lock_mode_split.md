# E2E Scenario E5: Session Lock Mode Split (Mode A Paused vs Mode B Continued)

**Execution Timestamp**: 1795525680
**Session Event**: `WTS_SESSION_LOCK` (Workstation locked)
**Mode A Task**: `task-6425e58b` (GUI Autonomous)
**Mode B Task**: `afdbca51-8389-409d-90ea-104ad8d4f323` (Background Non-GUI Job)

## Transcript Exchange
1. **[System Event]**: Windows Session locked by user (`Win+L`).
2. **[Mode A Safety Interceptor]**: Mode A requires interactive GUI desktop. Autonomous actions halted immediately.
3. **[Ruby -> Phone]**: `Desktop session locked: Mode A autonomous task paused for security. Mode B background tasks continue running.`
4. **[State Split Verification]**:
- Mode A Task (`task-6425e58b`): Status = `needs_input` (PAUSED)
- Mode B Job (`afdbca51-8389-409d-90ea-104ad8d4f323`): Status = `Completed` (CONTINUED EXECUTION)
5. **[Background Supervisor]**: Mode B Job `afdbca51-8389-409d-90ea-104ad8d4f323` completed in background.
6. **[Ruby -> Phone]**: `Background Job afdbca51-8389-409d-90ea-104ad8d4f323 completed successfully.`
