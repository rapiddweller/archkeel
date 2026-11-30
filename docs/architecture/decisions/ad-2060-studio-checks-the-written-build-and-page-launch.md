# AD-2060: Studio checks the written build and page launch

Status: proposed

## Decision

Studio builds with the pinned `tsc` and starts a browser page that uses the shipped assets.
The build does not run the scripts of a separate application or inherit Node preload settings.
The Nest fixture is a separate application. Its package scripts are outside this launch scope.

A TypeScript project can declare `archkeel-node-launch.json` beside its TSConfig. The declaration
names the supported launch entry and holds the SHA-256 digests of the launch inputs. Check the
digests before using the scope. Read preload configurations in that scope. Follow preloads
to their targets even when a target is outside the source roots.

If a launch input changes or cannot be read, hold the rules and use repository discovery.
Projects without a launch declaration continue to use repository discovery. Source selection,
component ownership, and browser writer discovery are independent of Node preload scope.
Check the launch again before changing its digests. Include each input that can start a preload.

`complete_requires` uses the type publication evidence of [AD-434](ad-434-named-type-publication-needs-a-direct-witness-or-one-same-name-hop.md).
It accepts or rejects the exact named port when the collector proves the binding and publication route.
An unread type binding stays UNKNOWN. This amends only the `complete_requires` limit of AD-434.

## Alternatives and limits

Do not exclude a fixture path from collection. It can supply a preload if a supported launcher
names it. Do not bind launches to the source roots. A build can load a file outside those roots.
The scope covers the declared launch and the pinned tools. It has no claim about other commands
that start Studio sources or altered installations of the toolchain.

## Checks

- Run a Node launch with a preload outside the source roots. Its loader change keeps the rule open.
- Change a bound launch input. The rule must also stay open before the digests are updated.
- Add an unowned source to the TypeScript project. The assignment rule must still fail.
- Check a witnessed type at the correct port, the wrong port, and an unproved alias.
