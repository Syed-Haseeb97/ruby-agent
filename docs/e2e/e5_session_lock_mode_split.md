# E2E Scenario E5: Session Lock Mode Split (Mode A Paused vs Mode B Continued)

**Execution Timestamp**: 1795462612
**Session Event**: `WTS_SESSION_LOCK` (Workstation locked)
**Mode A Task**: `task-27257724` (GUI Autonomous)
**Mode B Task**: `16cb3bb5-5808-497f-a65c-550a3b22817f` (Background Non-GUI Job)

## Transcript Exchange
1. **[System Event]**: Windows Session locked by user (`Win+L`).
2. **[Mode A Safety Interceptor]**: Mode A requires interactive GUI desktop. Autonomous actions halted immediately.
3. **[Ruby -> Phone]**: `Desktop session locked: Mode A autonomous task paused for security. Mode B background tasks continue running.`
4. **[State Split Verification]**:
- Mode A Task (`task-27257724`): Status = `needs_input` (PAUSED)
- Mode B Job (`16cb3bb5-5808-497f-a65c-550a3b22817f`): Status = `Completed` (CONTINUED EXECUTION)
5. **[Background Supervisor]**: Mode B Job `16cb3bb5-5808-497f-a65c-550a3b22817f` completed in background.
6. **[Ruby -> Phone]**: `Background Job 16cb3bb5-5808-497f-a65c-550a3b22817f completed successfully.`
