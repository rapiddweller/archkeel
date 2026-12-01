# AD-2060: Studio checks the written build and page launch

Status: proposed

## Decision

Studio builds with the pinned `tsc` and starts a browser page that uses the shipped assets.
The build does not run the scripts of a separate application or inherit Node preload settings.
The Nest fixture is a separate application. Its package scripts are outside this launch scope.

Use the [AD-1820](ad-1820-a-window-pattern-accepts-a-finite-set-of-sites.md) approval and expiry
mechanism for the typed `typescript_node_launch` pattern in the root contract. Its payload names
the entry and its SHA-256 input digests. It binds a scope before collection and has no window members.
Rules that use the scope cite its premise. Follow preloads to their targets outside the source roots.

The worker checks the input bytes it uses. The model checks expiry with the existing input
receipt, as it does for the browser pattern. If approval or an input changes, hold the rules
and use repository discovery.
An unreviewed preload configuration beside a pinned file or in a parent directory also
holds the rules and restores repository discovery. For example, npm reads a local `.npmrc`
before it runs a package script.
Projects without a launch declaration continue to use repository discovery. Source selection,
component ownership, and browser writer discovery are independent of Node preload scope.
Check the launch again before changing its digests. Include each input that can start a preload.
Pin `studio/build.mk`, which owns the install and compile recipes.
Run the reviewed check directly with `make -f studio/build.mk UV=uv studio-ui-check`.
The root Makefile includes those recipes for convenience. An override of those recipes is
outside the reviewed launch.
Two of the last 60 first-parent commits through `b9b35ea11` changed Makefile. Neither changed these
recipes. None changed the launcher, TSConfig, package manifest, or lockfile.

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
