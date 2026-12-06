# GRAMMAR-FREEZE: statement for explicit owner approval

REVIEW ONLY. Not for merge. Revision 2: **the corrected grammar, prepared for explicit owner approval** (decisions A11 to A16 of `REMAINING-DECISIONS.md`; A1 to A10 were recommended at `de88a5a9a` and stay, except where A12 changes them). Nothing is implemented. The earlier freeze statement (`aff4bb11b`) is superseded by this one if the owner approves. This statement takes effect **only when the owner approves it explicitly**.

## 1. What is frozen

- **Marker:** `archkeel-contract-6` (nodes) and `archkeel-layout-1` (layout files). A breaking change: Core refuses marker 6 today.
- **Grammar:** the field inventory of `CONTRACT-MINIMAL.md` section 1 and `PROPOSAL-FOR-APPROVAL.md` section 2, with `omittable`, without `required_interfaces`, with `lifecycle` on a grant, and the error model of `MAP-PAGE.md` section 4; methods reuse the operation model; a type-only grant is `through: []`; a grant authorizes no member unless `uses` lists it; a module port never bypasses a restricted `through`; `lifecycle: planned` replaces `planned`; `async`; variants with typed fields; typed rules and declarations of today's crate; one reader for marker 6 and no marker-5 path.
- **Layout:** the file `.archkeel.layout.json` is part of the logical contract. It is **outside the authorization identity** and **inside the complete document revision** (stale-edit check).
- **Authorization identity:** canonical content + relative paths + directory ownership. **Document revision:** every byte of every file, layout included.
- **Rule for every consumer:** the Rust types are the authority; the schema is generated from them; a pattern in the schema is a hint and never rejects what the reader accepts.

## 2. The files and hashes that define it (sha256)

Manifest: `FREEZE-HASHES.txt`. Verify: `python3 evidence/scripts/freeze_hashes.py docs/review/contract-minimal --check docs/review/contract-minimal/FREEZE-HASHES.txt` (result for this preparation: `freeze check: OK`). A tree line is the sha256 over the sorted (relative path, bytes) pairs of the folder. These hashes **replace** the earlier ones of `aff4bb11b`: the grammar changed (section 5).

| File | sha256 |
|---|---|
| `contract.schema.json` | `90037465a902fe03ea282aad190c09992bf3cc3661cd37f95aa89f3acebdf7f9` |
| `evidence/grammar-v6/src/main.rs` | `748a34ec8b1db1b687e4cf063144a4a645691c289e35aed77a2a16e0fee8064e` |
| `evidence/grammar-v6/Cargo.toml` | `4d68959245aba09e5d22ceaab9dd0b921cc7dc24bb33043c55a96725957d94f0` |
| `evidence/generated-v6.json` | `f7c584c37da9a3de4f08600bb441f160b63b3fd327075036feb76121c9e306d7` |
| `evidence/node-existing.json` | `e9808da6aabd39cca705c18c858af7f4f45012a157abde7826cbf4d8ce592b14` |
| `evidence/parity.json` | `edfb5c887a38df4a2eefe855dac36b679dcd975da93f51275c5ec2dc193e0ce1` |
| `evidence/parity-table.md` | `b6509bd2adb9625bd5eed1700bc19b10510b22d3163945b369735e8ab9dfabec` |
| `evidence/parity-extra.json` | `9a69c6a333acd2b18c58641c87826a066d226ddcc47ec9b255233b0a312d16bb` |
| `evidence/public-forms.json` | `ecee2610f1e020b4964de6328b43c25c54a007cc60c4942ebf24a93d76f6149b` |
| `evidence/sigcheck.json` | `c60a3719d0d2f596fe5d50913f89f08380a747fc9defc6b31629f1ffb28ee9a9` |
| `evidence/layout-digest.json` | `470cbf96291c99dd6b681f5b78fcded313b9109a9df688e2b39cce06dca8e913` |
| `evidence/eval-methods.json` | `5d7b2ef8791f0c504a10076ebc3b0ca68113fa05ee90f4266594311848f8efab` |
| `evidence/compat-check.json` | `77079c5ec05c143172035dcd8104ec143f5c18b1d5f37a774b09055f04b66744` |
| `evidence/spot-check.json` | `4033154a53c426252f01e574b34342d0fcba4b558afb045325ecafea816d5814` |
| `evidence/map-page-fields.json` | `4f374946a4cdcde6f221ffe74c74b32cf4083615f825274d7581f5ecd6f0465d` |
| `examples/map-page/RESULTS.json` | `ce7f031e79483ff44176f1ab1e7c6fa40e3150f8f4749d1491375051034413ab` |
| `examples/RESULTS.json` | `1f02ac62ba5a059acb25a18fa944c4dbd53dfca646d91fe0e713512841dca126` |
| `examples/CORE-PROOF.json` | `e8cefe1d3a9441cd475ecd429101ac9ef69e3ebb3b4330aeb1a43fb534506000` |
| `CONTRACT-MINIMAL.md` | `638e3cb540d6fbae59189b5c23ae1d0915aaeeab393e5c468f2227ca547afaeb` |
| `SCHEMA-AUTHORITY.md` | `c04c5bacb339db8a54dab89f6ceeb24fdcc33d1bf5b1c239cd6db8417aef53b5` |
| `examples/minimal/ (tree)` | `a5d1b2ef4d1f23f4039fa9f1fd67dc36d0b7e4da6d461b9bf08f59171246a893` |
| `examples/studio/ (tree)` | `5dbbebd4d35491cb373e802cda5f20a9f083ff97afc8c18387eedd3a38116767` |
| `examples/slice/ (tree)` | `463a944febf81219c80169a49412bc1a27b0ee95f4f29f11c4bedda021edd4a1` |
| `examples/slice-studio/ (tree)` | `3f4de7c4bc9d5b9e565d73566b9b91f8dae038a49d57bc5f96beda0bdbaf13cd` |
| `examples/map-page/ (tree)` | `18b421152df349a9a39da224c36d2a1f84190d5382799fe2df22d83da37c8df0` |

Meaning: `contract.schema.json` = the generated schema; `evidence/grammar-v6/` = the Rust reader types (scratch crate, the definition to port); `parity.json`, `parity-table.md` = the 96-case parity with today's reader (88 equal, 7 deliberate differences, 0 unexplained; unchanged for the old forms); `examples/*` = 38 valid files, 49 structural and 28 semantic violations; `compat-check.json` = the 36 valid files of the earlier freeze, minus the removed key, accepted; `sigcheck.json` = example against source (52 exact, 10 GAP, 0 mismatch).

## 3. What changes after the freeze, and how

| Change | Allowed? |
|---|---|
| Any change to a hashed file | **Only by a recorded decision**: a numbered decision record (AD or `REMAINING-DECISIONS.md` entry) that names the defect or need, the evidence, the new hashes and the owner who approved it. The manifest changes in the same commit. |
| A defect in the frozen grammar | Allowed **only with a demonstrated defect**: a failing example, a parity case or a source mismatch, named in the record. I found no such defect in this preparation. |
| Wider marker (a new key, a new kind) | A new marker (`archkeel-contract-7`). Marker 6 never gains a key silently. |
| Porting the scratch crate into `native/contract` | Allowed and expected (slice S1). It must keep the same keys, the same constraints and the same schema bytes (S1 test: the generated schema equals the frozen one). |
| Deliberate differences to today's parser | The 7 listed in `SCHEMA-AUTHORITY.md` section 3 only. A new difference needs a record. |
| Examples and evidence scripts | May gain cases. They may not lose one or change a verdict without a record. |
| Prose in documents not listed above | Free. |

## 4. Not frozen (open, outside the grammar)

The Eval API (`verify`), ownership option O1 or O2, the cross-part check, repository settings, C1 to C7, the supersession of AD-1810, AD-2405, AD-2665, and the Frame protocol. See `IMPLEMENTATION-PLAN.md`.

## 5. What changed against the earlier freeze, and the marker

`omittable` (additive); `required_interfaces` removed and `lifecycle` added on a grant; the examples now use `errors` for a rejection. **No new marker** if the owner approves before any production use: no file with marker 6 exists outside review artifacts (the only `.archkeel.json` files in the repository are marker-5 fixtures and the examples under `docs/review/`), Core refuses marker 6, and no marker-6 reader or writer exists. **Marker 7 is required** if a production reader, a writer or a committed contract uses marker 6 before the approval.
