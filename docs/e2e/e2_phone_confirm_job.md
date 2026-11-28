# E2E Scenario E2: Phone Command Requiring Confirmation -> Background Job Lifecycle

**Execution Timestamp**: 1795851158
**User Identity**: Paired Telegram Client (ID: 888777)
**Requested Action**: `Run database migration and cluster index rebuild`
**Generated Confirmation Code**: `430228`

## Transcript Exchange
1. **[Phone -> Ruby]**: `/shell cargo run --bin migrate`
2. **[Ruby -> Phone]**: `Action requires confirmation: Run database migration and cluster index rebuild. Reply /yes <code> to execute.`
3. **[Phone -> Ruby]**: `/yes 000000`
4. **[Ruby -> Phone]**: `Invalid or expired confirmation code. Action not executed.`
5. **[Phone -> Ruby]**: `/yes 430228`
6. **[Ruby -> Phone]**: `Confirmation accepted. Submitting background job cd7cc85b-8b4a-433f-a3d9-03b8836ebf6e...`
7. **[Background Supervisor]**: Job cd7cc85b-8b4a-433f-a3d9-03b8836ebf6e transitioned: Queued -> Running -> Completed.
8. **[Ruby -> Phone]**: `Job cd7cc85b-8b4a-433f-a3d9-03b8836ebf6e completed successfully in 120ms. Output: [MOCK_STDOUT_CLEAN]`
