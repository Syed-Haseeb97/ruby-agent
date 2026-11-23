# E2E Scenario E2: Phone Command Requiring Confirmation -> Background Job Lifecycle

**Execution Timestamp**: 1795470560
**User Identity**: Paired Telegram Client (ID: 888777)
**Requested Action**: `Run database migration and cluster index rebuild`
**Generated Confirmation Code**: `332498`

## Transcript Exchange
1. **[Phone -> Ruby]**: `/shell cargo run --bin migrate`
2. **[Ruby -> Phone]**: `Action requires confirmation: Run database migration and cluster index rebuild. Reply /yes <code> to execute.`
3. **[Phone -> Ruby]**: `/yes 000000`
4. **[Ruby -> Phone]**: `Invalid or expired confirmation code. Action not executed.`
5. **[Phone -> Ruby]**: `/yes 332498`
6. **[Ruby -> Phone]**: `Confirmation accepted. Submitting background job 28f87c7b-fc5e-4088-a747-789799e8c5ff...`
7. **[Background Supervisor]**: Job 28f87c7b-fc5e-4088-a747-789799e8c5ff transitioned: Queued -> Running -> Completed.
8. **[Ruby -> Phone]**: `Job 28f87c7b-fc5e-4088-a747-789799e8c5ff completed successfully in 120ms. Output: [MOCK_STDOUT_CLEAN]`
