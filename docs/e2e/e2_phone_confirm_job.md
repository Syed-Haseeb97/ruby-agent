# E2E Scenario E2: Phone Command Requiring Confirmation -> Background Job Lifecycle

**Execution Timestamp**: 1795559876
**User Identity**: Paired Telegram Client (ID: 888777)
**Requested Action**: `Run database migration and cluster index rebuild`
**Generated Confirmation Code**: `661173`

## Transcript Exchange
1. **[Phone -> Ruby]**: `/shell cargo run --bin migrate`
2. **[Ruby -> Phone]**: `Action requires confirmation: Run database migration and cluster index rebuild. Reply /yes <code> to execute.`
3. **[Phone -> Ruby]**: `/yes 000000`
4. **[Ruby -> Phone]**: `Invalid or expired confirmation code. Action not executed.`
5. **[Phone -> Ruby]**: `/yes 661173`
6. **[Ruby -> Phone]**: `Confirmation accepted. Submitting background job 3d86864e-4431-4c5c-a78e-4fa062212061...`
7. **[Background Supervisor]**: Job 3d86864e-4431-4c5c-a78e-4fa062212061 transitioned: Queued -> Running -> Completed.
8. **[Ruby -> Phone]**: `Job 3d86864e-4431-4c5c-a78e-4fa062212061 completed successfully in 120ms. Output: [MOCK_STDOUT_CLEAN]`
