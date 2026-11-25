# E2E Scenario E2: Phone Command Requiring Confirmation -> Background Job Lifecycle

**Execution Timestamp**: 1795601338
**User Identity**: Paired Telegram Client (ID: 888777)
**Requested Action**: `Run database migration and cluster index rebuild`
**Generated Confirmation Code**: `116220`

## Transcript Exchange
1. **[Phone -> Ruby]**: `/shell cargo run --bin migrate`
2. **[Ruby -> Phone]**: `Action requires confirmation: Run database migration and cluster index rebuild. Reply /yes <code> to execute.`
3. **[Phone -> Ruby]**: `/yes 000000`
4. **[Ruby -> Phone]**: `Invalid or expired confirmation code. Action not executed.`
5. **[Phone -> Ruby]**: `/yes 116220`
6. **[Ruby -> Phone]**: `Confirmation accepted. Submitting background job edf3efc0-ffc6-4023-9579-f4a2469f5746...`
7. **[Background Supervisor]**: Job edf3efc0-ffc6-4023-9579-f4a2469f5746 transitioned: Queued -> Running -> Completed.
8. **[Ruby -> Phone]**: `Job edf3efc0-ffc6-4023-9579-f4a2469f5746 completed successfully in 120ms. Output: [MOCK_STDOUT_CLEAN]`
