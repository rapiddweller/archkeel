# AD-3500: Distinguish a completed UNKNOWN from a refusal

**Status.** Proposed.

## Context

CI needs to distinguish an UNKNOWN result from a refusal so it can route the repair.
The default exit code 2 also covers refusals and failed delivery.
An exit-code-only CI step cannot distinguish those outcomes.

## Decision

`validate` and `report` accept `--distinct-unknown`. A completed UNKNOWN
verification exits 3. PASS and FAIL keep exits 0 and 1. A refusal, missing
verification or failed delivery exits 2. Text and JSON retain UNKNOWN as the
verdict and state the actual process exit code. Without the option, exits for
consistent results stay unchanged. The frame reader refuses a published status or rule evidence that
contradicts the frame. It does not change the core verdict.

Exit 3 is nonzero. It does not approve an UNKNOWN or replace missing evidence.
A release requires zero FAIL and zero UNKNOWN rules. The option does not change
the core verdict, rules or evidence.

## Alternatives and limits

Changing the default exit codes would break existing scripts. Parsing the JSON
in every consumer duplicates the distinction. A core refusal or a failed file
write is never a completed UNKNOWN.

## Tests

`tests/test_cli_text_output.py` covers PASS, FAIL, UNKNOWN, refusals, a missing
verification result, conflicting PASS/FAIL evidence and failed delivery in text or JSON.
