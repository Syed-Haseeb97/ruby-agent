# E2E Scenario E2: Phone Command Requiring Confirmation -> Background Job Lifecycle

**Execution Timestamp**: 1795673729
**User Identity**: Paired Telegram Client (ID: 888777)
**Requested Action**: `Run database migration and cluster index rebuild`
**Generated Confirmation Code**: `245133`

## Transcript Exchange
1. **[Phone -> Ruby]**: `/shell cargo run --bin migrate`
2. **[Ruby -> Phone]**: `Action requires confirmation: Run database migration and cluster index rebuild. Reply /yes <code> to execute.`
3. **[Phone -> Ruby]**: `/yes 000000`
4. **[Ruby -> Phone]**: `Invalid or expired confirmation code. Action not executed.`
5. **[Phone -> Ruby]**: `/yes 245133`
6. **[Ruby -> Phone]**: `Confirmation accepted. Submitting background job db287e19-caf3-4a6c-97f4-443caf3311f0...`
7. **[Background Supervisor]**: Job db287e19-caf3-4a6c-97f4-443caf3311f0 transitioned: Queued -> Running -> Completed.
8. **[Ruby -> Phone]**: `Job db287e19-caf3-4a6c-97f4-443caf3311f0 completed successfully in 120ms. Output: [MOCK_STDOUT_CLEAN]`
