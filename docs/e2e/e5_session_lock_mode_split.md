# E2E Scenario E5: Session Lock Mode Split (Mode A Paused vs Mode B Continued)

**Execution Timestamp**: 1795688826
**Session Event**: `WTS_SESSION_LOCK` (Workstation locked)
**Mode A Task**: `task-37931ed8` (GUI Autonomous)
**Mode B Task**: `d64b97dc-1700-4258-8177-a1a49b73779f` (Background Non-GUI Job)

## Transcript Exchange
1. **[System Event]**: Windows Session locked by user (`Win+L`).
2. **[Mode A Safety Interceptor]**: Mode A requires interactive GUI desktop. Autonomous actions halted immediately.
3. **[Ruby -> Phone]**: `Desktop session locked: Mode A autonomous task paused for security. Mode B background tasks continue running.`
4. **[State Split Verification]**:
- Mode A Task (`task-37931ed8`): Status = `needs_input` (PAUSED)
- Mode B Job (`d64b97dc-1700-4258-8177-a1a49b73779f`): Status = `Completed` (CONTINUED EXECUTION)
5. **[Background Supervisor]**: Mode B Job `d64b97dc-1700-4258-8177-a1a49b73779f` completed in background.
6. **[Ruby -> Phone]**: `Background Job d64b97dc-1700-4258-8177-a1a49b73779f completed successfully.`
