# E2E Scenario E2: Phone Command Requiring Confirmation -> Background Job Lifecycle

**Execution Timestamp**: 1795451379
**User Identity**: Paired Telegram Client (ID: 888777)
**Requested Action**: `Run database migration and cluster index rebuild`
**Generated Confirmation Code**: `991219`

## Transcript Exchange
1. **[Phone -> Ruby]**: `/shell cargo run --bin migrate`
2. **[Ruby -> Phone]**: `Action requires confirmation: Run database migration and cluster index rebuild. Reply /yes <code> to execute.`
3. **[Phone -> Ruby]**: `/yes 000000`
4. **[Ruby -> Phone]**: `Invalid or expired confirmation code. Action not executed.`
5. **[Phone -> Ruby]**: `/yes 991219`
6. **[Ruby -> Phone]**: `Confirmation accepted. Submitting background job bfcf3d89-1993-4566-9386-1c9a5eb820dc...`
7. **[Background Supervisor]**: Job bfcf3d89-1993-4566-9386-1c9a5eb820dc transitioned: Queued -> Running -> Completed.
8. **[Ruby -> Phone]**: `Job bfcf3d89-1993-4566-9386-1c9a5eb820dc completed successfully in 120ms. Output: [MOCK_STDOUT_CLEAN]`
