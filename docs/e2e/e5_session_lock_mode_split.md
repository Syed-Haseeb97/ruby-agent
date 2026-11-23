# E2E Scenario E5: Session Lock Mode Split (Mode A Paused vs Mode B Continued)

**Execution Timestamp**: 1795429804
**Session Event**: `WTS_SESSION_LOCK` (Workstation locked)
**Mode A Task**: `task-112ad5f6` (GUI Autonomous)
**Mode B Task**: `f197c6dc-a1e8-48a9-b4ab-7a8cf584fe6c` (Background Non-GUI Job)

## Transcript Exchange
1. **[System Event]**: Windows Session locked by user (`Win+L`).
2. **[Mode A Safety Interceptor]**: Mode A requires interactive GUI desktop. Autonomous actions halted immediately.
3. **[Ruby -> Phone]**: `Desktop session locked: Mode A autonomous task paused for security. Mode B background tasks continue running.`
4. **[State Split Verification]**:
- Mode A Task (`task-112ad5f6`): Status = `needs_input` (PAUSED)
- Mode B Job (`f197c6dc-a1e8-48a9-b4ab-7a8cf584fe6c`): Status = `Completed` (CONTINUED EXECUTION)
5. **[Background Supervisor]**: Mode B Job `f197c6dc-a1e8-48a9-b4ab-7a8cf584fe6c` completed in background.
6. **[Ruby -> Phone]**: `Background Job f197c6dc-a1e8-48a9-b4ab-7a8cf584fe6c completed successfully.`
