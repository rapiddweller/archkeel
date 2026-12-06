"""The Eval types that `core` and `report` touch: use per consumer, with the code line of the read (commit a2deb2e0b, non-test code).
Use codes: N names it (path `archkeel_eval::X`) | F reads fields or variants | A calls its accessor methods | P passes it on or stores it | T reaches it without naming it.
Prints the markdown table. The rows are hand-checked against the lines named (see the commands in INTERFACE-INVENTORY.md section 4). usage: python eval_types_table.py"""
R = "report/src/"; C = "core/src/"
ROWS = [
 # type, declared form, core, report
 ("Violation", "enumeration, 14 values with fields", "–", f"N F `{R}sections.rs:85-154`, `violation_detail.rs:296-310`"),
 ("Cited", "record, 7 fields", "–", f"N F `{R}sections.rs:225,311,340-341`"),
 ("CycleStep", "record, 7 fields", "–", f"N F `{R}violation_detail.rs:74-83`"),
 ("Cyclic", "record, 7 fields", "–", f"N F `{R}sections.rs:170`"),
 ("Layered", "record, 10 fields", "–", f"N F `{R}sections.rs:283`"),
 ("Published", "record, 5 fields", "–", f"N F `{R}sections.rs:218`"),
 ("ConstructViolation", "record, 9 fields", "–", f"N F `{R}construct.rs:11-20`"),
 ("OversizedFile", "record, 4 fields", "–", f"T F `{R}sections.rs:86-90` (via `Violation::FileSize`)"),
 ("UnusedItem", "record, 7 fields", "–", f"T F `{R}sections.rs:154`, `violation_detail.rs:310` (via `Violation::UnusedPublic`)"),
 ("UmlDiff", "record, 4 fields", "–", f"N F `{R}violation_detail.rs:165-171`"),
 ("UmlResult", "record, 2 fields", "–", f"N F `{R}ruling_rows.rs:293,308`"),
 ("UmlOutcome", "enumeration, 3 values with fields", "–", f"N F `{R}ruling_rows.rs:294-302`"),
 ("RuntimeLoad", "record, 3 fields", "–", f"N F `{R}ruling_rows.rs:136-150`"),
 ("Inventory", "record, 4 fields", "–", f"N F `{R}ruling_rows.rs:164-199`"),
 ("WindowDecision", "record, 2 fields (the two read)", "–", f"N F `{R}ruling_rows.rs:226`, `assumed.rs:40`"),
 ("RulePremise", "enumeration, 2 values with fields", "–", f"N F `{R}assumed.rs:33,38`"),
 ("EvidenceOrigin", "enumeration, 3 values", "–", f"N F `{R}violation_detail.rs:194-196`"),
 ("RunScope", "enumeration, 2 values (one with a field)", "–", f"N F `{R}topology_projection.rs:43-44`; re-exported `lib.rs:119`"),
 ("Shape", "record, 4 fields", "–", f"N F `{R}explain.rs:149` (destructures all four)"),
 ("Conformity", "enumeration, 4 values", f"N F `{C}system.rs:155`", f"N F `{R}ruling.rs:471`; re-exported as `Status` `head.rs:7`"),
 ("WindowKind", "enumeration, 8 values", f"N F `{C}capability.rs:314,322` (builds the values)", "–"),
 ("RunRows", "record, 4 fields", f"N F `{C}hygiene.rs:170,179`, `rules.rs:90,100,101`", f"T F `{R}ruling.rs:323-332` (after `into_parts`)"),
 ("HygieneRows", "record, 3 fields", f"T F `{C}hygiene.rs:114-123`", "–"),
 ("SystemOutcome", "record, 3 fields", f"T F `{C}system.rs:63-67`", "–"),
 ("Outcome", "opaque (accessors go with the type)", f"T A `{C}hygiene.rs:182` (`unused_allowances`)", f"N A `{R}ruling_rows.rs:87-120` (`rule`, `result`, `gap`, `decision`, `violations`, `declared_reach`, `kind`)"),
 ("Decision", "opaque (accessor)", "–", f"N A `{R}ruling_rows.rs:98` (`reason`)"),
 ("RuleResult", "opaque (accessor)", "–", f"N A `{R}ruling_rows.rs:92` (`conformity`)"),
 ("RunOutcome", "opaque (accessors)", "–", f"N A `{R}report.rs:20,25`, `ruling.rs:343-344` (`status`, `pass`, `scope`, `scope_holds`)"),
 ("Evaluated", "opaque (accessor)", f"T P `{C}rules.rs:109-116`", f"N A `{R}ruling.rs:312` (`into_parts`)"),
 ("WindowApprovals", "opaque (accessors)", "–", f"N A `{R}ruling_rows.rs:224`, `rule_publication.rs:57` (`get`, `rejected`)"),
 ("RejectedApproval", "opaque", "–", f"N P `{R}rule_publication.rs:26,57`"),
 ("RunPass", "opaque", "–", f"N P `{R}report.rs:24`"),
 ("RunGap", "opaque", f"T P `{C}rules.rs:117` (printed with `{{:?}}`)", "–"),
 ("Verdict", "not declared", "–", "doc comment only, `report/src/lib.rs:27`; no production use"),
]
print("| Type | Declared form in the example | Core: use and line | Report: use and line | Current API | Proposed status | Coupling change |")
print("|---|---|---|---|---|---|---|")
for t, form, core, rep in ROWS:
    prop = "stays public; not declared (no production coupling)" if t == "Verdict" else "stays public; declared"
    print(f"| `{t}` | {form} | {core} | {rep} | public in `archkeel-eval` | {prop} | unchanged: the code still couples to it |")
named_rep = [r for r in ROWS if " N" in " " + r[3] or r[3].startswith("N ")]
import re
def n(col, code): return sum(1 for r in ROWS if re.match(rf"^{code}\b", r[col].replace("`", "")) or re.match(rf"^[NT] {code}\b", r[col].replace("`", "")))
print()
print("COUNTS (type rows, not functions):")
for name, col in (("core", 2), ("report", 3)):
    cells = [r[col] for r in ROWS if r[col] != "–" and not r[col].startswith("doc comment")]
    names = sum(1 for c in cells if c.startswith("N")); trans = sum(1 for c in cells if c.startswith("T"))
    f = sum(1 for c in cells if re.match(r"^[NT] F", c)); a = sum(1 for c in cells if re.match(r"^[NT] A", c)); p = sum(1 for c in cells if re.match(r"^[NT] P", c))
    print(f"  {name}: touches {len(cells)} types; names {names}; reaches without naming {trans}; reads fields or variants {f}; accessors only {a}; passes or stores only {p}")
