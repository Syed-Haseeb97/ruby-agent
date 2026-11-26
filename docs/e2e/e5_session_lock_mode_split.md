# E2E Scenario E5: Session Lock Mode Split (Mode A Paused vs Mode B Continued)

**Execution Timestamp**: 1795682669
**Session Event**: `WTS_SESSION_LOCK` (Workstation locked)
**Mode A Task**: `task-abeca85f` (GUI Autonomous)
**Mode B Task**: `b2c604cd-abf8-465c-9c93-217c1d7a57cb` (Background Non-GUI Job)

## Transcript Exchange
1. **[System Event]**: Windows Session locked by user (`Win+L`).
2. **[Mode A Safety Interceptor]**: Mode A requires interactive GUI desktop. Autonomous actions halted immediately.
3. **[Ruby -> Phone]**: `Desktop session locked: Mode A autonomous task paused for security. Mode B background tasks continue running.`
4. **[State Split Verification]**:
- Mode A Task (`task-abeca85f`): Status = `needs_input` (PAUSED)
- Mode B Job (`b2c604cd-abf8-465c-9c93-217c1d7a57cb`): Status = `Completed` (CONTINUED EXECUTION)
5. **[Background Supervisor]**: Mode B Job `b2c604cd-abf8-465c-9c93-217c1d7a57cb` completed in background.
6. **[Ruby -> Phone]**: `Background Job b2c604cd-abf8-465c-9c93-217c1d7a57cb completed successfully.`
