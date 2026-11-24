# E2E Scenario E2: Phone Command Requiring Confirmation -> Background Job Lifecycle

**Execution Timestamp**: 1795504681
**User Identity**: Paired Telegram Client (ID: 888777)
**Requested Action**: `Run database migration and cluster index rebuild`
**Generated Confirmation Code**: `969662`

## Transcript Exchange
1. **[Phone -> Ruby]**: `/shell cargo run --bin migrate`
2. **[Ruby -> Phone]**: `Action requires confirmation: Run database migration and cluster index rebuild. Reply /yes <code> to execute.`
3. **[Phone -> Ruby]**: `/yes 000000`
4. **[Ruby -> Phone]**: `Invalid or expired confirmation code. Action not executed.`
5. **[Phone -> Ruby]**: `/yes 969662`
6. **[Ruby -> Phone]**: `Confirmation accepted. Submitting background job 6468ebf1-1a83-450f-9ad6-59bd48323bda...`
7. **[Background Supervisor]**: Job 6468ebf1-1a83-450f-9ad6-59bd48323bda transitioned: Queued -> Running -> Completed.
8. **[Ruby -> Phone]**: `Job 6468ebf1-1a83-450f-9ad6-59bd48323bda completed successfully in 120ms. Output: [MOCK_STDOUT_CLEAN]`
