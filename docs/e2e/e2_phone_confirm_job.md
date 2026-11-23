# E2E Scenario E2: Phone Command Requiring Confirmation -> Background Job Lifecycle

**Execution Timestamp**: 1795473910
**User Identity**: Paired Telegram Client (ID: 888777)
**Requested Action**: `Run database migration and cluster index rebuild`
**Generated Confirmation Code**: `598398`

## Transcript Exchange
1. **[Phone -> Ruby]**: `/shell cargo run --bin migrate`
2. **[Ruby -> Phone]**: `Action requires confirmation: Run database migration and cluster index rebuild. Reply /yes <code> to execute.`
3. **[Phone -> Ruby]**: `/yes 000000`
4. **[Ruby -> Phone]**: `Invalid or expired confirmation code. Action not executed.`
5. **[Phone -> Ruby]**: `/yes 598398`
6. **[Ruby -> Phone]**: `Confirmation accepted. Submitting background job 0a07e43f-bf5c-4d1c-b67d-b784824b8ed7...`
7. **[Background Supervisor]**: Job 0a07e43f-bf5c-4d1c-b67d-b784824b8ed7 transitioned: Queued -> Running -> Completed.
8. **[Ruby -> Phone]**: `Job 0a07e43f-bf5c-4d1c-b67d-b784824b8ed7 completed successfully in 120ms. Output: [MOCK_STDOUT_CLEAN]`
