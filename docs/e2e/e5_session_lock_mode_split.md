# E2E Scenario E5: Session Lock Mode Split (Mode A Paused vs Mode B Continued)

**Execution Timestamp**: 1795536346
**Session Event**: `WTS_SESSION_LOCK` (Workstation locked)
**Mode A Task**: `task-d6908b5f` (GUI Autonomous)
**Mode B Task**: `5918f52f-266b-49f1-890b-422f8961b1e5` (Background Non-GUI Job)

## Transcript Exchange
1. **[System Event]**: Windows Session locked by user (`Win+L`).
2. **[Mode A Safety Interceptor]**: Mode A requires interactive GUI desktop. Autonomous actions halted immediately.
3. **[Ruby -> Phone]**: `Desktop session locked: Mode A autonomous task paused for security. Mode B background tasks continue running.`
4. **[State Split Verification]**:
- Mode A Task (`task-d6908b5f`): Status = `needs_input` (PAUSED)
- Mode B Job (`5918f52f-266b-49f1-890b-422f8961b1e5`): Status = `Completed` (CONTINUED EXECUTION)
5. **[Background Supervisor]**: Mode B Job `5918f52f-266b-49f1-890b-422f8961b1e5` completed in background.
6. **[Ruby -> Phone]**: `Background Job 5918f52f-266b-49f1-890b-422f8961b1e5 completed successfully.`
