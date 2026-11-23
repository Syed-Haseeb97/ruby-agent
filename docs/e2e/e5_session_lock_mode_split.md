# E2E Scenario E5: Session Lock Mode Split (Mode A Paused vs Mode B Continued)

**Execution Timestamp**: 1795470560
**Session Event**: `WTS_SESSION_LOCK` (Workstation locked)
**Mode A Task**: `task-8905f825` (GUI Autonomous)
**Mode B Task**: `93a590ef-1984-4801-93d4-67fcd2deab08` (Background Non-GUI Job)

## Transcript Exchange
1. **[System Event]**: Windows Session locked by user (`Win+L`).
2. **[Mode A Safety Interceptor]**: Mode A requires interactive GUI desktop. Autonomous actions halted immediately.
3. **[Ruby -> Phone]**: `Desktop session locked: Mode A autonomous task paused for security. Mode B background tasks continue running.`
4. **[State Split Verification]**:
- Mode A Task (`task-8905f825`): Status = `needs_input` (PAUSED)
- Mode B Job (`93a590ef-1984-4801-93d4-67fcd2deab08`): Status = `Completed` (CONTINUED EXECUTION)
5. **[Background Supervisor]**: Mode B Job `93a590ef-1984-4801-93d4-67fcd2deab08` completed in background.
6. **[Ruby -> Phone]**: `Background Job 93a590ef-1984-4801-93d4-67fcd2deab08 completed successfully.`
