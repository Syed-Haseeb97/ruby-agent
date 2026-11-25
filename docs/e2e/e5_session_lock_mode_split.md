# E2E Scenario E5: Session Lock Mode Split (Mode A Paused vs Mode B Continued)

**Execution Timestamp**: 1795636066
**Session Event**: `WTS_SESSION_LOCK` (Workstation locked)
**Mode A Task**: `task-a0df7217` (GUI Autonomous)
**Mode B Task**: `b5f3fae3-0c7f-4fbc-9f4b-113765fe04f7` (Background Non-GUI Job)

## Transcript Exchange
1. **[System Event]**: Windows Session locked by user (`Win+L`).
2. **[Mode A Safety Interceptor]**: Mode A requires interactive GUI desktop. Autonomous actions halted immediately.
3. **[Ruby -> Phone]**: `Desktop session locked: Mode A autonomous task paused for security. Mode B background tasks continue running.`
4. **[State Split Verification]**:
- Mode A Task (`task-a0df7217`): Status = `needs_input` (PAUSED)
- Mode B Job (`b5f3fae3-0c7f-4fbc-9f4b-113765fe04f7`): Status = `Completed` (CONTINUED EXECUTION)
5. **[Background Supervisor]**: Mode B Job `b5f3fae3-0c7f-4fbc-9f4b-113765fe04f7` completed in background.
6. **[Ruby -> Phone]**: `Background Job b5f3fae3-0c7f-4fbc-9f4b-113765fe04f7 completed successfully.`
