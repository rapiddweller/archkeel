# Dropped rules of the flat self-contracts: ledger

The flat contracts `native/architecture-contract.json` (31 rules), `studio/architecture-contract.json` (6 rules)
and `docs/architecture/target/shell-contract.json` (16 rules) are deleted. Disposition of each rule.
RETIRED = guarantee no longer applies (decision named). REPLACED = enforced by a named rule or node.
OPEN = a finding for the owner; nothing replaces it yet.

## Shell (16 rules)

| Old rule | Guarantee | Disposition |
|---|---|---|
| SHELL-ASSIGNMENT-COMPLETE, SHELL-EXTERNAL-COMPLETE, SHELL-ONLY-* (7), SHELL-PUBLIC-HAS-A-USER, SHELL-FILE-SIZE | each module has an owner; no module cycle; external imports are named; one module owns each dangerous stdlib use; a public name has a user; 500 lines | REPLACED: same ids in the root `.archkeel.json`, rules unchanged. |
| SHELL-NO-MODULE-CYCLES, SHELL-NO-COMPONENT-CYCLES, SHELL-REQUIRES-COMPLETE | no cycle between components; each import is granted | REPLACED: root rules `NATIVE-NO-MODULE-CYCLES` (it reads the whole tree; a second shell copy repeated every native cycle), `CYCLES` and `REQUIRES`. |
| SHELL-LAYER-ORDER | a shell layer uses only lower layers (foundation, decoding, frame, process, present, commands ...) | OPEN: the shell is one node `src/archkeel/.archkeel.json`; its 25 layered components were not carried over. The layers hold no check now. Finding for the shell owner: split the node by directory and declare the layers, or decide that the layering is retired. |
| SHELL-INTERFACE-BOUNDARY | other components use only the public names of a shell component | OPEN: the shell node declares no `provides` yet, so `interface_boundary` (root, not ported for the shell) has no interface to check. Finding for the shell owner: declare the intentional operations of the shell parts. |

## Native (31 rules)

| Old rule | Guarantee | Disposition |
|---|---|---|
| NATIVE-ASSIGNMENT-COMPLETE, NATIVE-NO-MODULE-CYCLES, NATIVE-PUBLIC-HAS-A-USER, NATIVE-FILE-SIZE, 5 x NATIVE-NEUTRAL-*-NO-PROFILE | ownership, no module cycle, public has a user, 500 lines, five crates do not name `Profile` | REPLACED: same ids in the root. |
| NATIVE-REQUIRES-COMPLETE, NATIVE-NO-COMPONENT-CYCLES | grants and no component cycle | REPLACED: `REQUIRES`, `CYCLES`. |
| NATIVE-LAYER-ORDER | crate layers (foundation .. core) | REPLACED: `LAYERS` (draft); the layer `collector-entry` is merged into `collector`, one layer per crate node. |
| NATIVE-INTERFACE-BOUNDARY | other crates use only the public list | OPEN: not ported. The v6 interface is `provides`; most crates declare none, so the rule would give 8629 violations that are findings, not decisions. Needs the architect decision per crate. |
| 17 x NATIVE-EXTERNAL-* and NATIVE-EXTERNAL-COMPLETE | a dependency is used only by named modules (196 `allowed_sources`) | REPLACED, weaker (draft, `decided_by: agent`): one rule per dependency, allowed set = crates whose `Cargo.toml` declares it. Manifest lists more than the old rules allowed for `schemars` in `contract`, `serde` in `collect` and in the Rust collector. |

## Studio (6 rules)

| Old rule | Disposition |
|---|---|
| STUDIO complete_assignment, complete_requires, no_component_cycles, file_size | REPLACED by the root rules over the tree. |
| STUDIO layer_order, interface_boundary | OPEN for the Studio owner, as for the shell. |
