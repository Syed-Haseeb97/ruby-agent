# E2E Scenario E2: Phone Command Requiring Confirmation -> Background Job Lifecycle

**Execution Timestamp**: 1795688826
**User Identity**: Paired Telegram Client (ID: 888777)
**Requested Action**: `Run database migration and cluster index rebuild`
**Generated Confirmation Code**: `628116`

## Transcript Exchange
1. **[Phone -> Ruby]**: `/shell cargo run --bin migrate`
2. **[Ruby -> Phone]**: `Action requires confirmation: Run database migration and cluster index rebuild. Reply /yes <code> to execute.`
3. **[Phone -> Ruby]**: `/yes 000000`
4. **[Ruby -> Phone]**: `Invalid or expired confirmation code. Action not executed.`
5. **[Phone -> Ruby]**: `/yes 628116`
6. **[Ruby -> Phone]**: `Confirmation accepted. Submitting background job b6fd0bab-b16c-4ee0-87a0-c6c871096994...`
7. **[Background Supervisor]**: Job b6fd0bab-b16c-4ee0-87a0-c6c871096994 transitioned: Queued -> Running -> Completed.
8. **[Ruby -> Phone]**: `Job b6fd0bab-b16c-4ee0-87a0-c6c871096994 completed successfully in 120ms. Output: [MOCK_STDOUT_CLEAN]`
