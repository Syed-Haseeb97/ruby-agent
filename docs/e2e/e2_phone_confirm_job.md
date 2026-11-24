# E2E Scenario E2: Phone Command Requiring Confirmation -> Background Job Lifecycle

**Execution Timestamp**: 1795536346
**User Identity**: Paired Telegram Client (ID: 888777)
**Requested Action**: `Run database migration and cluster index rebuild`
**Generated Confirmation Code**: `733319`

## Transcript Exchange
1. **[Phone -> Ruby]**: `/shell cargo run --bin migrate`
2. **[Ruby -> Phone]**: `Action requires confirmation: Run database migration and cluster index rebuild. Reply /yes <code> to execute.`
3. **[Phone -> Ruby]**: `/yes 000000`
4. **[Ruby -> Phone]**: `Invalid or expired confirmation code. Action not executed.`
5. **[Phone -> Ruby]**: `/yes 733319`
6. **[Ruby -> Phone]**: `Confirmation accepted. Submitting background job d7c2ab6b-d3d2-4025-ba51-0bc9ebf8ebff...`
7. **[Background Supervisor]**: Job d7c2ab6b-d3d2-4025-ba51-0bc9ebf8ebff transitioned: Queued -> Running -> Completed.
8. **[Ruby -> Phone]**: `Job d7c2ab6b-d3d2-4025-ba51-0bc9ebf8ebff completed successfully in 120ms. Output: [MOCK_STDOUT_CLEAN]`
