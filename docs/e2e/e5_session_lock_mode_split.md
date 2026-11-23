# E2E Scenario E5: Session Lock Mode Split (Mode A Paused vs Mode B Continued)

**Execution Timestamp**: 1795473910
**Session Event**: `WTS_SESSION_LOCK` (Workstation locked)
**Mode A Task**: `task-44777c2a` (GUI Autonomous)
**Mode B Task**: `a4c19828-f69c-40f2-9a16-0cf13f621b48` (Background Non-GUI Job)

## Transcript Exchange
1. **[System Event]**: Windows Session locked by user (`Win+L`).
2. **[Mode A Safety Interceptor]**: Mode A requires interactive GUI desktop. Autonomous actions halted immediately.
3. **[Ruby -> Phone]**: `Desktop session locked: Mode A autonomous task paused for security. Mode B background tasks continue running.`
4. **[State Split Verification]**:
- Mode A Task (`task-44777c2a`): Status = `needs_input` (PAUSED)
- Mode B Job (`a4c19828-f69c-40f2-9a16-0cf13f621b48`): Status = `Completed` (CONTINUED EXECUTION)
5. **[Background Supervisor]**: Mode B Job `a4c19828-f69c-40f2-9a16-0cf13f621b48` completed in background.
6. **[Ruby -> Phone]**: `Background Job a4c19828-f69c-40f2-9a16-0cf13f621b48 completed successfully.`
