# E2E Scenario E5: Session Lock Mode Split (Mode A Paused vs Mode B Continued)

**Execution Timestamp**: 1795559876
**Session Event**: `WTS_SESSION_LOCK` (Workstation locked)
**Mode A Task**: `task-27579cd2` (GUI Autonomous)
**Mode B Task**: `adc2cd88-3e30-4778-bfd2-1c90deac6baa` (Background Non-GUI Job)

## Transcript Exchange
1. **[System Event]**: Windows Session locked by user (`Win+L`).
2. **[Mode A Safety Interceptor]**: Mode A requires interactive GUI desktop. Autonomous actions halted immediately.
3. **[Ruby -> Phone]**: `Desktop session locked: Mode A autonomous task paused for security. Mode B background tasks continue running.`
4. **[State Split Verification]**:
- Mode A Task (`task-27579cd2`): Status = `needs_input` (PAUSED)
- Mode B Job (`adc2cd88-3e30-4778-bfd2-1c90deac6baa`): Status = `Completed` (CONTINUED EXECUTION)
5. **[Background Supervisor]**: Mode B Job `adc2cd88-3e30-4778-bfd2-1c90deac6baa` completed in background.
6. **[Ruby -> Phone]**: `Background Job adc2cd88-3e30-4778-bfd2-1c90deac6baa completed successfully.`
