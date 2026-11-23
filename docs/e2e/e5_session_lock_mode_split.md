# E2E Scenario E5: Session Lock Mode Split (Mode A Paused vs Mode B Continued)

**Execution Timestamp**: 1795423086
**Session Event**: `WTS_SESSION_LOCK` (Workstation locked)
**Mode A Task**: `task-2fabc9a6` (GUI Autonomous)
**Mode B Task**: `2db3bc54-16f9-4218-a737-a393d0a8285b` (Background Non-GUI Job)

## Transcript Exchange
1. **[System Event]**: Windows Session locked by user (`Win+L`).
2. **[Mode A Safety Interceptor]**: Mode A requires interactive GUI desktop. Autonomous actions halted immediately.
3. **[Ruby -> Phone]**: `Desktop session locked: Mode A autonomous task paused for security. Mode B background tasks continue running.`
4. **[State Split Verification]**:
- Mode A Task (`task-2fabc9a6`): Status = `needs_input` (PAUSED)
- Mode B Job (`2db3bc54-16f9-4218-a737-a393d0a8285b`): Status = `Completed` (CONTINUED EXECUTION)
5. **[Background Supervisor]**: Mode B Job `2db3bc54-16f9-4218-a737-a393d0a8285b` completed in background.
6. **[Ruby -> Phone]**: `Background Job 2db3bc54-16f9-4218-a737-a393d0a8285b completed successfully.`
