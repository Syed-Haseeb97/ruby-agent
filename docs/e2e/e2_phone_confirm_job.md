# E2E Scenario E2: Phone Command Requiring Confirmation -> Background Job Lifecycle

**Execution Timestamp**: 1795598060
**User Identity**: Paired Telegram Client (ID: 888777)
**Requested Action**: `Run database migration and cluster index rebuild`
**Generated Confirmation Code**: `171854`

## Transcript Exchange
1. **[Phone -> Ruby]**: `/shell cargo run --bin migrate`
2. **[Ruby -> Phone]**: `Action requires confirmation: Run database migration and cluster index rebuild. Reply /yes <code> to execute.`
3. **[Phone -> Ruby]**: `/yes 000000`
4. **[Ruby -> Phone]**: `Invalid or expired confirmation code. Action not executed.`
5. **[Phone -> Ruby]**: `/yes 171854`
6. **[Ruby -> Phone]**: `Confirmation accepted. Submitting background job e0b91d7c-28ae-4e83-9542-6766a61ffcd1...`
7. **[Background Supervisor]**: Job e0b91d7c-28ae-4e83-9542-6766a61ffcd1 transitioned: Queued -> Running -> Completed.
8. **[Ruby -> Phone]**: `Job e0b91d7c-28ae-4e83-9542-6766a61ffcd1 completed successfully in 120ms. Output: [MOCK_STDOUT_CLEAN]`
