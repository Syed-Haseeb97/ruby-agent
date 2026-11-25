# E2E Scenario E5: Session Lock Mode Split (Mode A Paused vs Mode B Continued)

**Execution Timestamp**: 1795595449
**Session Event**: `WTS_SESSION_LOCK` (Workstation locked)
**Mode A Task**: `task-d412ef77` (GUI Autonomous)
**Mode B Task**: `4e041148-83e1-4165-82bd-6f24755f4a14` (Background Non-GUI Job)

## Transcript Exchange
1. **[System Event]**: Windows Session locked by user (`Win+L`).
2. **[Mode A Safety Interceptor]**: Mode A requires interactive GUI desktop. Autonomous actions halted immediately.
3. **[Ruby -> Phone]**: `Desktop session locked: Mode A autonomous task paused for security. Mode B background tasks continue running.`
4. **[State Split Verification]**:
- Mode A Task (`task-d412ef77`): Status = `needs_input` (PAUSED)
- Mode B Job (`4e041148-83e1-4165-82bd-6f24755f4a14`): Status = `Completed` (CONTINUED EXECUTION)
5. **[Background Supervisor]**: Mode B Job `4e041148-83e1-4165-82bd-6f24755f4a14` completed in background.
6. **[Ruby -> Phone]**: `Background Job 4e041148-83e1-4165-82bd-6f24755f4a14 completed successfully.`
