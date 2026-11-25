# E2E Scenario E5: Session Lock Mode Split (Mode A Paused vs Mode B Continued)

**Execution Timestamp**: 1795606199
**Session Event**: `WTS_SESSION_LOCK` (Workstation locked)
**Mode A Task**: `task-ed854e10` (GUI Autonomous)
**Mode B Task**: `ccd7b247-c6f4-4784-bac2-6966cd81a652` (Background Non-GUI Job)

## Transcript Exchange
1. **[System Event]**: Windows Session locked by user (`Win+L`).
2. **[Mode A Safety Interceptor]**: Mode A requires interactive GUI desktop. Autonomous actions halted immediately.
3. **[Ruby -> Phone]**: `Desktop session locked: Mode A autonomous task paused for security. Mode B background tasks continue running.`
4. **[State Split Verification]**:
- Mode A Task (`task-ed854e10`): Status = `needs_input` (PAUSED)
- Mode B Job (`ccd7b247-c6f4-4784-bac2-6966cd81a652`): Status = `Completed` (CONTINUED EXECUTION)
5. **[Background Supervisor]**: Mode B Job `ccd7b247-c6f4-4784-bac2-6966cd81a652` completed in background.
6. **[Ruby -> Phone]**: `Background Job ccd7b247-c6f4-4784-bac2-6966cd81a652 completed successfully.`
