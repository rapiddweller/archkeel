# AD-1750: The final wheel check reads compiler facts

Status: accepted. The owner approved this workflow change on 2026-11-29.

## Decision

The final 5.0.0 wheel check uses `make type-reach-setup`, as the dev gate does.
This installs the pinned Rust channel and its components and fetches dependencies for the offline scan.
Restore the compiler facts work from the main cache, as Full verification does.
Grant build permission only to the command that scans the trusted release checkout.

Keep the existing release artifact. Add the wheel and core hashes, commit, compiler version and facts status.
The frame keeps its rule rows, premises and collection gaps.
Report compiler facts as used only when the frame records `rust_type_reach` for a rule.

## Reason

The dev gate grants build permission. Without it, the candidate wheel cannot collect the requested compiler facts.
Installing the toolchain alone does not grant permission. Granting permission to the whole job is unnecessary.
Reuse the main cache because a cold compiler facts run can exceed the core deadline.

## Limits and checks

[AD-991](ad-991-final-5-0-requires-the-complete-system-frame.md) still defines which rule rows pass the release check.
The core still needs operator permission to build. This decision applies only to the trusted self-frame.
The no-permission case in `tests/test_cli_release_system.py` checks the named gap and the retained rule rows.
