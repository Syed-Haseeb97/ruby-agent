# E2E Scenario E2: Phone Command Requiring Confirmation -> Background Job Lifecycle

**Execution Timestamp**: 1795595449
**User Identity**: Paired Telegram Client (ID: 888777)
**Requested Action**: `Run database migration and cluster index rebuild`
**Generated Confirmation Code**: `363853`

## Transcript Exchange
1. **[Phone -> Ruby]**: `/shell cargo run --bin migrate`
2. **[Ruby -> Phone]**: `Action requires confirmation: Run database migration and cluster index rebuild. Reply /yes <code> to execute.`
3. **[Phone -> Ruby]**: `/yes 000000`
4. **[Ruby -> Phone]**: `Invalid or expired confirmation code. Action not executed.`
5. **[Phone -> Ruby]**: `/yes 363853`
6. **[Ruby -> Phone]**: `Confirmation accepted. Submitting background job a88a9aec-bd07-47cc-8991-a9c3db0ab5ed...`
7. **[Background Supervisor]**: Job a88a9aec-bd07-47cc-8991-a9c3db0ab5ed transitioned: Queued -> Running -> Completed.
8. **[Ruby -> Phone]**: `Job a88a9aec-bd07-47cc-8991-a9c3db0ab5ed completed successfully in 120ms. Output: [MOCK_STDOUT_CLEAN]`
