# E2E Scenario E5: Session Lock Mode Split (Mode A Paused vs Mode B Continued)

**Execution Timestamp**: 1795461627
**Session Event**: `WTS_SESSION_LOCK` (Workstation locked)
**Mode A Task**: `task-b71ad76b` (GUI Autonomous)
**Mode B Task**: `3f23938f-96fe-4865-a36d-0710ad2d98c3` (Background Non-GUI Job)

## Transcript Exchange
1. **[System Event]**: Windows Session locked by user (`Win+L`).
2. **[Mode A Safety Interceptor]**: Mode A requires interactive GUI desktop. Autonomous actions halted immediately.
3. **[Ruby -> Phone]**: `Desktop session locked: Mode A autonomous task paused for security. Mode B background tasks continue running.`
4. **[State Split Verification]**:
- Mode A Task (`task-b71ad76b`): Status = `needs_input` (PAUSED)
- Mode B Job (`3f23938f-96fe-4865-a36d-0710ad2d98c3`): Status = `Completed` (CONTINUED EXECUTION)
5. **[Background Supervisor]**: Mode B Job `3f23938f-96fe-4865-a36d-0710ad2d98c3` completed in background.
6. **[Ruby -> Phone]**: `Background Job 3f23938f-96fe-4865-a36d-0710ad2d98c3 completed successfully.`
