# AD-3458 Verify the pinned CE release frame

The final 5.0.0 build requires a full DATAMIMIC CE commit in
`ARCHKEEL_5_CE_COMMIT`. The candidate wheel runs once on that clean checkout.
The release job saves stdout byte for byte before decoding and checks the process exit, verdict, source,
contract, rule set and bundled Core. It accepts PASS or CONDITIONAL PASS
with the native approval evidence for every conditional rule.

A printed summary previously let publication continue after a failed or missing
scan. CE now uses the existing frame reader, exit table and release evidence
checks. The same candidate Core reads the Contract revision and node inventory of
the pinned checkout. The frame must attest every node. The check covers the selected CE commit. It establishes no approval
for another revision. `tests/test_cli_release_system.py` exercises both accepted
verdicts, mismatched identities and the failure paths.
