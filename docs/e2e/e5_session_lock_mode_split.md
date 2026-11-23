# E2E Scenario E5: Session Lock Mode Split (Mode A Paused vs Mode B Continued)

**Execution Timestamp**: 1795449134
**Session Event**: `WTS_SESSION_LOCK` (Workstation locked)
**Mode A Task**: `task-cf851b1b` (GUI Autonomous)
**Mode B Task**: `5fab5046-8650-43c8-a31b-71c2f973af48` (Background Non-GUI Job)

## Transcript Exchange
1. **[System Event]**: Windows Session locked by user (`Win+L`).
2. **[Mode A Safety Interceptor]**: Mode A requires interactive GUI desktop. Autonomous actions halted immediately.
3. **[Ruby -> Phone]**: `Desktop session locked: Mode A autonomous task paused for security. Mode B background tasks continue running.`
4. **[State Split Verification]**:
- Mode A Task (`task-cf851b1b`): Status = `needs_input` (PAUSED)
- Mode B Job (`5fab5046-8650-43c8-a31b-71c2f973af48`): Status = `Completed` (CONTINUED EXECUTION)
5. **[Background Supervisor]**: Mode B Job `5fab5046-8650-43c8-a31b-71c2f973af48` completed in background.
6. **[Ruby -> Phone]**: `Background Job 5fab5046-8650-43c8-a31b-71c2f973af48 completed successfully.`
