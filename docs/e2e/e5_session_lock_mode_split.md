# E2E Scenario E5: Session Lock Mode Split (Mode A Paused vs Mode B Continued)

**Execution Timestamp**: 1795598060
**Session Event**: `WTS_SESSION_LOCK` (Workstation locked)
**Mode A Task**: `task-17e6a0a4` (GUI Autonomous)
**Mode B Task**: `9296143e-2c73-4342-b79f-a3ac1e68aedb` (Background Non-GUI Job)

## Transcript Exchange
1. **[System Event]**: Windows Session locked by user (`Win+L`).
2. **[Mode A Safety Interceptor]**: Mode A requires interactive GUI desktop. Autonomous actions halted immediately.
3. **[Ruby -> Phone]**: `Desktop session locked: Mode A autonomous task paused for security. Mode B background tasks continue running.`
4. **[State Split Verification]**:
- Mode A Task (`task-17e6a0a4`): Status = `needs_input` (PAUSED)
- Mode B Job (`9296143e-2c73-4342-b79f-a3ac1e68aedb`): Status = `Completed` (CONTINUED EXECUTION)
5. **[Background Supervisor]**: Mode B Job `9296143e-2c73-4342-b79f-a3ac1e68aedb` completed in background.
6. **[Ruby -> Phone]**: `Background Job 9296143e-2c73-4342-b79f-a3ac1e68aedb completed successfully.`
