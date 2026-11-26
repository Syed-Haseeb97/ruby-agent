# E2E Scenario E5: Session Lock Mode Split (Mode A Paused vs Mode B Continued)

**Execution Timestamp**: 1795673729
**Session Event**: `WTS_SESSION_LOCK` (Workstation locked)
**Mode A Task**: `task-c485ebee` (GUI Autonomous)
**Mode B Task**: `b8d6c25f-34c9-4452-b125-dfd788f956a6` (Background Non-GUI Job)

## Transcript Exchange
1. **[System Event]**: Windows Session locked by user (`Win+L`).
2. **[Mode A Safety Interceptor]**: Mode A requires interactive GUI desktop. Autonomous actions halted immediately.
3. **[Ruby -> Phone]**: `Desktop session locked: Mode A autonomous task paused for security. Mode B background tasks continue running.`
4. **[State Split Verification]**:
- Mode A Task (`task-c485ebee`): Status = `needs_input` (PAUSED)
- Mode B Job (`b8d6c25f-34c9-4452-b125-dfd788f956a6`): Status = `Completed` (CONTINUED EXECUTION)
5. **[Background Supervisor]**: Mode B Job `b8d6c25f-34c9-4452-b125-dfd788f956a6` completed in background.
6. **[Ruby -> Phone]**: `Background Job b8d6c25f-34c9-4452-b125-dfd788f956a6 completed successfully.`
