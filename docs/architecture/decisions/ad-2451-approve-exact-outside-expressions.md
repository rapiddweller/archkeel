# AD-2451: Approve measured runtime operations

A runtime approval names the kind, path, caller and typed operation. It also states the number
of sites that share that key. The collector keeps one window for each site.

A comment or a moved line does not change a group key. An added identical operation changes the
count and reopens every site with that key. Two approvals for one key are a contract error.
A window without a typed operation stays open.

An in-scope Python import-system window states a token-normalized operation and statement.
Outside import-system sites remain coverage gaps under AD-2426.

A Python module writer uses its exact site ID from AD-2471. Its witness also states the
token-normalized statement and the affected modules. A writer approval accepts one site.

TypeScript outside-script approval
requires the sorted names of the globals written by the script. It stays open when that evidence
is absent.

The approval fields on `trojan_horse_reach` are retired. The contract loader refuses them and
points to `window_patterns`. A reach declaration without approval fields remains a reach
declaration. A window kind without a typed witness remains open; it cannot yet be migrated.
The loader refuses `dynamic_import`, `python_runtime`, `typescript_runtime`, `dart_mirror` and
`dart_isolate` patterns until their collectors provide typed witnesses. It also refuses legacy
digest witnesses. The existing Rust entries are not approved.

A Rust approval binds the site, not the set of callees; a target-bound witness is required before
any Rust window approval is accepted.
