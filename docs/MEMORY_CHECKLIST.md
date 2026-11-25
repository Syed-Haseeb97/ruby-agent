# Ruby Memory System — 15-Minute On-Device Checklist

> **Status**: All real hardware, live Gemini embedding/LLM, UI interaction, and Telegram phone items are **UNVERIFIED-ON-DEVICE** until Haseeb executes this checklist and marks PASS/FAIL.

| # | Test Item | Steps on Device | Expected Result | Status |
|---|---|---|---|---|
| 1 | **Proposal card** | Say `"I drink Earl Grey tea"` in Console chat. | Static proposal card appears: `"Remember: I drink Earl Grey tea? Save / Edit / No / Never ask about this"`. | UNVERIFIED-ON-DEVICE |
| 2 | **Accept & meaning recall** | Click **Save**, then ask `"what's my favourite drink?"`. | Ruby answers using `"I drink Earl Grey tea"`. | UNVERIFIED-ON-DEVICE |
| 3 | **Contradiction update proposal** | Tell Ruby `"I live in Chennai"` (save), then `"I live in Trichy"`. | Update proposal appears showing it replaces `"I live in Chennai"`; old version visible in **History**. | UNVERIFIED-ON-DEVICE |
| 4 | **`"forget that"` with confirmation** | Say `"forget that"` or click Delete in Memory screen. | Prompts for confirmation code before deleting. | UNVERIFIED-ON-DEVICE |
| 5 | **`"what do you remember about me"`** | Ask `"what do you remember about me"` in Console. | Lists active matching memories cleanly. | UNVERIFIED-ON-DEVICE |
| 6 | **Private chat blocks proposals** | Toggle **Private chat ON** in Console header and state a preference. | No proposal card is generated and no session summary is stored. | UNVERIFIED-ON-DEVICE |
| 7 | **Memory screen search/edit/delete/pin** | Open **Memory** in Console; test Keyword & Meaning search, filter by kind/source, star Pin, Edit, Delete. | All operations update the SQLite store and stats line accurately. | UNVERIFIED-ON-DEVICE |
| 8 | **`"Memories used (n)"` disclosure** | Expand `"Memories used (n)"` under an assistant reply. | Shows the exact injected memories with an **Open** link to Memory screen. | UNVERIFIED-ON-DEVICE |
| 9 | **Yesterday's summary recalled** | Summarize a session, then ask `"what did we talk about yesterday?"`. | Retrieves stored `chat_summary` memories. | UNVERIFIED-ON-DEVICE |
| 10 | **Export & Import round trip** | Click **Export JSON**, paste into Import, click **Preview Import**, then **Apply Import**. | Preview shows counts & skips duplicates/secrets; import restores missing items. | UNVERIFIED-ON-DEVICE |
| 11 | **Telegram `/wipe` refused & `/yes` saves** | Send `/wipe` from paired Telegram phone; accept a proposal with `/yes`. | `/wipe` is refused as desktop-only; `/yes` saves with confirmation. | UNVERIFIED-ON-DEVICE |
