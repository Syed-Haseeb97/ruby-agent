# E2E Scenario E5: Session Lock Mode Split (Mode A Paused vs Mode B Continued)

**Execution Timestamp**: 1795645618
**Session Event**: `WTS_SESSION_LOCK` (Workstation locked)
**Mode A Task**: `task-232e70cb` (GUI Autonomous)
**Mode B Task**: `e443ce94-4327-4db9-8865-99333ed53569` (Background Non-GUI Job)

## Transcript Exchange
1. **[System Event]**: Windows Session locked by user (`Win+L`).
2. **[Mode A Safety Interceptor]**: Mode A requires interactive GUI desktop. Autonomous actions halted immediately.
3. **[Ruby -> Phone]**: `Desktop session locked: Mode A autonomous task paused for security. Mode B background tasks continue running.`
4. **[State Split Verification]**:
- Mode A Task (`task-232e70cb`): Status = `needs_input` (PAUSED)
- Mode B Job (`e443ce94-4327-4db9-8865-99333ed53569`): Status = `Completed` (CONTINUED EXECUTION)
5. **[Background Supervisor]**: Mode B Job `e443ce94-4327-4db9-8865-99333ed53569` completed in background.
6. **[Ruby -> Phone]**: `Background Job e443ce94-4327-4db9-8865-99333ed53569 completed successfully.`
