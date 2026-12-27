# AD-4112 Verify static component boundaries

Status: Approved by the architect, December 2026. This amends AD-4111 only for roots that explicitly
choose `contract_mode: static_structure`. The existing `structural` mode and
roots without a mode retain their previous commitments.

## What a PASS means

Each selected rule holds for the measured static structure. The root still owns
the list of allowed dependencies, the layers and the cycle and ownership rules.
Providers publish ports and projections. Consumers choose those ports. Merely
transporting a type never authorizes a named member. A required dependency must
have an observed user. Eval checks each resolved field or method against the
corresponding grant, including accesses behind a same-owner re-export.

The compiler identifies an owner independently of its public spelling. Eval
can use a unique published binding of that owner within the provider. A local
alias adds no component. A foreign facade, an ambiguous grant, an unresolved
written entry and a missing field still need proof. Evidence about an inferred
call with no identified target remains in the access audit. Such a call cannot
establish an obligation. Partial target evidence still holds the rule.

**Amendment, December 2026 (approved by the owner, 27 December 2026).** Pyrefly reports which classes a Python value can
have. A type member is restricted when a contract keeps it from the reader. The list of classes decides
an access in both modes:

| Classes of the value | Result |
|---|---|
| Complete, one class | Check the grant: PASS or FAIL. |
| Complete, several classes | PASS when the grants cover the member of each class, else UNKNOWN with the member. |
| Not complete, or no entry | UNKNOWN with file and line when a class with restricted members declares a member with this name. Else the access stays in the audit and holds no rule. |

The type report also lists the members that a class has without a declaration, for example a field that only
`__init__` sets, or a `cached_property`. They count like declared members, also when a base class of the
project has them. A member that neither the source records nor the report has gives UNKNOWN for a known class. Known limit: when the class has a base outside the project, that base can
have the member, so the read gives PASS (see `docs/known-limits.md`).
Several classes that inherit one and the same member are one access: the grant of that member decides, PASS
or FAIL. When Pyrefly gives no type report, no access has an entry. A missing list of members is not an empty
list: when a restricted class has none, each access without a complete list of classes gives UNKNOWN. A class
of the project without a definition in the report is not a class outside the project. The collector delivers the classes and does not
infer them. Eval decides. The second Pyrefly process starts only when a `complete_requires` rule and a
restricted member are in the contract.
Limits: the report does not list a name that is only in `__slots__`, or a member that code outside the class
adds.

The written type wins (decided by the owner, 27 December 2026). After an assignment that breaks it
(`s: Session`, then `s = Hidden()`), Pyrefly reports a type error and keeps `Session`. A forbidden member
of `Hidden` can then give PASS. The collector does not follow assignments. Strict xfail cases keep this
limit visible.

The contract selects the signature comparison with an explicit
`signature_conformity` rule. The static check alone promises no annotation or
ABI compatibility. A contract with no applicable rule cannot pass. Runtime
windows remain open in the inventory. Inventory completeness, loader evidence
and individual rule holds remain independent. This verdict makes no guarantee
about possible runtime dispatch. The CLI and verification document identify the
selected scope.

The claim in [AD-4107](ad-4107-govern-structural-boundaries.md#amendment-what-a-pass-states) applies to
this mode too. A PASS covers the written imports, calls and type uses in the scanned source files.

## Changes to ArchKeel's own contract

* Replace redundant internal parameter lists with named operations and explicit
  type transport. Keep the grants for existing members. Expand the provider
  contracts in this draft for previously undeclared operations and data views.
  This changes permissions and requires architecture review before adoption.
* FACTS separates declaration identity, signatures, source records, calls and
  import evidence. Consumers have distinct views. Record mutation stays selected
  separately. Graph assembly belongs to Core, graph queries to Eval and topology
  presentation to Report. No grant names an entire native crate.
* Collect publishes the discovery plan, result and project error. Graph's
  implemented part queries and assembly operation now have active lifecycle.
* Studio's shared model owns the JSON value type. Design needs no dependency on
  editing commands. The old export remains available to editing clients.
* File length and unused-public policy are no longer architecture obligations
  in this root. These rule kinds remain available to explicit contracts.
  Automatic construct inventories remain engineering observations.

## Counterexamples and limits

Run the static-structure cases in tests/test_cli_python_defaults.py and the
field matrix in requires_written_uses_tests.rs. The tests distinguish a local
write, a denied port, a missing rule, explicit compatibility, a private field
and incomplete field evidence. Run make self-check-run on a clean revision.
A green result alone cannot establish least privilege or functional correctness.

AD-3614 also accepts the public class export `pathlib:Path` for Python 3.11–3.14.
The public import is stable across changes to its private defining module.
The interpreter matrix checks its public export and class identity. The linked
scan still needs the exact import and must exclude local shadowing.
