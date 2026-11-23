# E2E Scenario E2: Phone Command Requiring Confirmation -> Background Job Lifecycle

**Execution Timestamp**: 1795464147
**User Identity**: Paired Telegram Client (ID: 888777)
**Requested Action**: `Run database migration and cluster index rebuild`
**Generated Confirmation Code**: `971726`

## Transcript Exchange
1. **[Phone -> Ruby]**: `/shell cargo run --bin migrate`
2. **[Ruby -> Phone]**: `Action requires confirmation: Run database migration and cluster index rebuild. Reply /yes <code> to execute.`
3. **[Phone -> Ruby]**: `/yes 000000`
4. **[Ruby -> Phone]**: `Invalid or expired confirmation code. Action not executed.`
5. **[Phone -> Ruby]**: `/yes 971726`
6. **[Ruby -> Phone]**: `Confirmation accepted. Submitting background job 666b44aa-338a-4955-9125-fddc84356126...`
7. **[Background Supervisor]**: Job 666b44aa-338a-4955-9125-fddc84356126 transitioned: Queued -> Running -> Completed.
8. **[Ruby -> Phone]**: `Job 666b44aa-338a-4955-9125-fddc84356126 completed successfully in 120ms. Output: [MOCK_STDOUT_CLEAN]`
