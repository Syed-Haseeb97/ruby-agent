# E2E Scenario E2: Phone Command Requiring Confirmation -> Background Job Lifecycle

**Execution Timestamp**: 1795510709
**User Identity**: Paired Telegram Client (ID: 888777)
**Requested Action**: `Run database migration and cluster index rebuild`
**Generated Confirmation Code**: `331887`

## Transcript Exchange
1. **[Phone -> Ruby]**: `/shell cargo run --bin migrate`
2. **[Ruby -> Phone]**: `Action requires confirmation: Run database migration and cluster index rebuild. Reply /yes <code> to execute.`
3. **[Phone -> Ruby]**: `/yes 000000`
4. **[Ruby -> Phone]**: `Invalid or expired confirmation code. Action not executed.`
5. **[Phone -> Ruby]**: `/yes 331887`
6. **[Ruby -> Phone]**: `Confirmation accepted. Submitting background job 0309ade3-4070-4f0e-8048-85af5e1de5ea...`
7. **[Background Supervisor]**: Job 0309ade3-4070-4f0e-8048-85af5e1de5ea transitioned: Queued -> Running -> Completed.
8. **[Ruby -> Phone]**: `Job 0309ade3-4070-4f0e-8048-85af5e1de5ea completed successfully in 120ms. Output: [MOCK_STDOUT_CLEAN]`
