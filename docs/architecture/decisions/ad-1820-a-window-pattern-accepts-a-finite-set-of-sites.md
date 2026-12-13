# AD-1820: A window pattern accepts a finite set of sites

Status: proposed. Extends [AD-1800](ad-1800-rules-decide-doors-and-the-frame-lists-open-windows.md)
and [AD-1810](ad-1810-independent-approval-closes-one-runtime-window.md).
See [AD-2451](ad-2451-approve-exact-outside-expressions.md) for the linked collector witnesses.

## Decision

Contract 3.25.0 adds `declarations.window_patterns` to the root contract of a linked scan.
Each entry states one premise for one kind
of open runtime window. Use exact module IDs or one component ID and a finite list of members.
A component bound requires one current owner. It does not approve new members of that component.

Each member names its module, path, content anchor and typed witness digest. Only a live producer
can supply a witness. The core also checks that the gap is already a window. A match cannot add
an import edge, override a violation or waive a missing input. Two entries that claim one site
leave it open.

Keep `trojan_horse_reach` separate. That declaration can add possible edges to the model. A
window pattern only accepts an observed gap under a premise. The pattern kinds are typed for
Python, TypeScript, Dart and Rust. This decision implements one witness: TypeScript platform
global rebinding. Other kinds remain open until a collector supplies the required typed facts.

## Content and launch

Each entry includes `id`, `premise_id`, `rationale`, `authored_by`, `decided_by`, `approved_by`
and `entry_digest`. The ID and rationale state the premise within the entry. To compute the digest,
omit `entry_digest`, sort object keys and serialize compact UTF-8 JSON. The sets `bound.modules`,
`browser.globals` and `browser.absent_inputs` use sorted, unique arrays. Omit `absent_inputs` when
empty. Preserve the order of
`members`. The approval binds to content and does not bind to a commit.

The browser pattern names one entry file, its reviewed launch inputs and the closed set of global
names. Input hashes cover the reviewed page, the host policy and the executable inputs. An exact
absence check prevents a new file from shadowing a reviewed fallback. The scanned HTML inventory
binds its paths and bytes. The member witness binds the standard name and all observed candidate
writer files and their digests. It distinguishes a known writer from a file with an unbounded
operation. A known write in a declared launch input prevents approval.

The closure of the executable inputs is a reviewed claim. The scanner checks the named bytes and
does not infer reach from CSP, a file suffix or a missing writer. Treat a new or changed possible
writer as new evidence. A change to a bound launch file also requires review.

An anchor binds the enclosing scope, syntax and the position of the read inside that syntax.
It never uses a file line or the order of equal statements. Equal anchors in one module and path
are ambiguous. A line shift that changes none of the bound facts preserves the approval.

This differs from Class C declarations with `line` and no `scope`. Those declarations require
the exact line. See [datamimic #787, point 5](https://github.com/rapiddweller/datamimic/issues/787).

## Reporting

`WINDOWS-ACCEPTED` keeps the full inventory. The frame groups accepted site IDs by pattern
and shows each count and the expected count. Full text shows each site. Passing rows that use
the decision cite the premise and decision role. Other open windows and missing inputs keep
their existing verdicts.

A future trusted-base check must compare the full inventory, including accepted sites. It must
compare member anchors and witnesses as well as counts. Adding a reviewed member to an entry must
still show it as a new site against the base.

The release probe checks a qualified PASS, a line shift, a duplicate anchor, and a new in-scope
read. It also checks an unlisted name, a new page, changed writer and launch inputs, and a widened
entry with the old digest.
