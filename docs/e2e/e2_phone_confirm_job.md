# E2E Scenario E2: Phone Command Requiring Confirmation -> Background Job Lifecycle

**Execution Timestamp**: 1795700392
**User Identity**: Paired Telegram Client (ID: 888777)
**Requested Action**: `Run database migration and cluster index rebuild`
**Generated Confirmation Code**: `838714`

## Transcript Exchange
1. **[Phone -> Ruby]**: `/shell cargo run --bin migrate`
2. **[Ruby -> Phone]**: `Action requires confirmation: Run database migration and cluster index rebuild. Reply /yes <code> to execute.`
3. **[Phone -> Ruby]**: `/yes 000000`
4. **[Ruby -> Phone]**: `Invalid or expired confirmation code. Action not executed.`
5. **[Phone -> Ruby]**: `/yes 838714`
6. **[Ruby -> Phone]**: `Confirmation accepted. Submitting background job 9ca46d5a-fe50-44db-b3c9-8828ab726417...`
7. **[Background Supervisor]**: Job 9ca46d5a-fe50-44db-b3c9-8828ab726417 transitioned: Queued -> Running -> Completed.
8. **[Ruby -> Phone]**: `Job 9ca46d5a-fe50-44db-b3c9-8828ab726417 completed successfully in 120ms. Output: [MOCK_STDOUT_CLEAN]`
