# E2E Scenario E2: Phone Command Requiring Confirmation -> Background Job Lifecycle

**Execution Timestamp**: 1795423086
**User Identity**: Paired Telegram Client (ID: 888777)
**Requested Action**: `Run database migration and cluster index rebuild`
**Generated Confirmation Code**: `750721`

## Transcript Exchange
1. **[Phone -> Ruby]**: `/shell cargo run --bin migrate`
2. **[Ruby -> Phone]**: `Action requires confirmation: Run database migration and cluster index rebuild. Reply /yes <code> to execute.`
3. **[Phone -> Ruby]**: `/yes 000000`
4. **[Ruby -> Phone]**: `Invalid or expired confirmation code. Action not executed.`
5. **[Phone -> Ruby]**: `/yes 750721`
6. **[Ruby -> Phone]**: `Confirmation accepted. Submitting background job ef27174d-366e-418e-9bf3-a20fe377da69...`
7. **[Background Supervisor]**: Job ef27174d-366e-418e-9bf3-a20fe377da69 transitioned: Queued -> Running -> Completed.
8. **[Ruby -> Phone]**: `Job ef27174d-366e-418e-9bf3-a20fe377da69 completed successfully in 120ms. Output: [MOCK_STDOUT_CLEAN]`
