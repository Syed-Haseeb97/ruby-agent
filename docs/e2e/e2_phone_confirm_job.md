# E2E Scenario E2: Phone Command Requiring Confirmation -> Background Job Lifecycle

**Execution Timestamp**: 1795429804
**User Identity**: Paired Telegram Client (ID: 888777)
**Requested Action**: `Run database migration and cluster index rebuild`
**Generated Confirmation Code**: `538549`

## Transcript Exchange
1. **[Phone -> Ruby]**: `/shell cargo run --bin migrate`
2. **[Ruby -> Phone]**: `Action requires confirmation: Run database migration and cluster index rebuild. Reply /yes <code> to execute.`
3. **[Phone -> Ruby]**: `/yes 000000`
4. **[Ruby -> Phone]**: `Invalid or expired confirmation code. Action not executed.`
5. **[Phone -> Ruby]**: `/yes 538549`
6. **[Ruby -> Phone]**: `Confirmation accepted. Submitting background job cae5268c-7604-4684-8e3f-b5fd40018aab...`
7. **[Background Supervisor]**: Job cae5268c-7604-4684-8e3f-b5fd40018aab transitioned: Queued -> Running -> Completed.
8. **[Ruby -> Phone]**: `Job cae5268c-7604-4684-8e3f-b5fd40018aab completed successfully in 120ms. Output: [MOCK_STDOUT_CLEAN]`
