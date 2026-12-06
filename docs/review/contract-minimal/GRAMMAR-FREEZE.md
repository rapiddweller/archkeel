# GRAMMAR-FREEZE: statement for explicit owner approval

REVIEW ONLY. Not for merge. Revision 3: **the corrected grammar, prepared for explicit owner approval.** Approved by the owner: A11, A13, A14, A15. Accepted with named coverage gaps: A16. For approval here: A12 corrected, A17 `obligation`, A18 `through` required (`REMAINING-DECISIONS.md`). A1 to A10 stay except where A12 and A18 change them. PR #2473 is closed; the evidence stays on the branch. Nothing is implemented. The earlier freeze statement (`aff4bb11b`) is superseded by this one if the owner approves. This statement takes effect **only when the owner approves it explicitly**.

## 1. What is frozen

- **Marker:** `archkeel-contract-6` (nodes) and `archkeel-layout-1` (layout files). A breaking change: Core refuses marker 6 today.
- **Grammar:** the field inventory of `CONTRACT-MINIMAL.md` section 1 and `PROPOSAL-FOR-APPROVAL.md` section 2, with `omittable`, without `required_interfaces` (it restated the grant), with `lifecycle` and `obligation` on a grant and a required `through` (no default), and the error model of `MAP-PAGE.md` section 4; methods reuse the operation model; a type-only grant is `through: []`; a grant authorizes no member unless `uses` lists it; a module port never bypasses a restricted `through`; `lifecycle: planned` replaces `planned`; `async`; variants with typed fields; typed rules and declarations of today's crate; one reader for marker 6 and no marker-5 path.
- **Layout:** the file `.archkeel.layout.json` is part of the logical contract. It is **outside the authorization identity** and **inside the complete document revision** (stale-edit check).
- **Authorization identity:** canonical content + relative paths + directory ownership. **Document revision:** every byte of every file, layout included.
- **Rule for every consumer:** the Rust types are the authority; the schema is generated from them; a pattern in the schema is a hint and never rejects what the reader accepts.

## 2. The files and hashes that define it (sha256)

Manifest: `FREEZE-HASHES.txt`. Verify: `python3 evidence/scripts/freeze_hashes.py docs/review/contract-minimal --check docs/review/contract-minimal/FREEZE-HASHES.txt` (result for this preparation: `freeze check: OK`). A tree line is the sha256 over the sorted (relative path, bytes) pairs of the folder. These hashes **replace** the earlier ones of `aff4bb11b`: the grammar changed (section 5).

| File | sha256 |
|---|---|
| `contract.schema.json` | `fbb5a0da37d0452c028c0deb3856c92c8f7a1df80680805ad1bce16915441dfb` |
| `evidence/grammar-v6/src/main.rs` | `e235d3c5cde1c25d847fb479d18635881dcbcb88b49bb667fd06ba2044b51380` |
| `evidence/grammar-v6/Cargo.toml` | `4d68959245aba09e5d22ceaab9dd0b921cc7dc24bb33043c55a96725957d94f0` |
| `evidence/generated-v6.json` | `6b4fdbc306941663e819f066144ac189baec00e0163c02346c634ddfd85e4298` |
| `evidence/node-existing.json` | `e9808da6aabd39cca705c18c858af7f4f45012a157abde7826cbf4d8ce592b14` |
| `evidence/parity.json` | `3bf95faebe7ea4f09ed4b2192e1b7241182288d049f32136f3a5bfce0d439dc6` |
| `evidence/parity-table.md` | `ce198d24f11ef27bae2782f142de78efb73ca27faf9737ca5868aca5e7eea9ba` |
| `evidence/parity-extra.json` | `9a69c6a333acd2b18c58641c87826a066d226ddcc47ec9b255233b0a312d16bb` |
| `evidence/public-forms.json` | `ecee2610f1e020b4964de6328b43c25c54a007cc60c4942ebf24a93d76f6149b` |
| `evidence/sigcheck.json` | `c60a3719d0d2f596fe5d50913f89f08380a747fc9defc6b31629f1ffb28ee9a9` |
| `evidence/layout-digest.json` | `820c7608cb93c9eeca73502037ee86ece5de633f142dc88edb7678eaa2da71b0` |
| `evidence/eval-methods.json` | `5d7b2ef8791f0c504a10076ebc3b0ca68113fa05ee90f4266594311848f8efab` |
| `evidence/compat-check.json` | `4564b7135eeafc01c921a80843606f4ede813a7695b192680138c3b0850a7c8f` |
| `evidence/spot-check.json` | `4033154a53c426252f01e574b34342d0fcba4b558afb045325ecafea816d5814` |
| `evidence/reachability.json` | `e61532c36ab8e84199b2724d111570f7c3a6400ceff7cbb6f7f8eebe78dd2f07` |
| `evidence/map-page-fields.json` | `4f374946a4cdcde6f221ffe74c74b32cf4083615f825274d7581f5ecd6f0465d` |
| `examples/map-page/RESULTS.json` | `f7e6c2cf22f499d9c5410fc0a496e19f6b6582a6b46d10458246982275c70823` |
| `examples/RESULTS.json` | `1c68087c2ca044c5d4f77bd5d25feb16d57c2246b9c708f85a86a17737847408` |
| `examples/CORE-PROOF.json` | `e8cefe1d3a9441cd475ecd429101ac9ef69e3ebb3b4330aeb1a43fb534506000` |
| `CONTRACT-MINIMAL.md` | `87b16396fe9de63a6e45e5d25c2b7e7753beff3ae82c5e0f5ba98a0bc6100a88` |
| `SCHEMA-AUTHORITY.md` | `5ff7721af9b39efa07df661c8a1fae501dd34e59f8e09a03a798e4a7cbaf22f8` |
| `examples/minimal/ (tree)` | `b3e4babf9af4c4853d43dfaab370e6a8bb0ccf2b010c121fdc6962ea0a6d5aaf` |
| `examples/studio/ (tree)` | `369187c9704734160f91bc00037ef017d8c3773afcd5daac00855b7351506075` |
| `examples/slice/ (tree)` | `10aaaa25c7b200ed8c4f9b8ac4484963ed3cd52ef380e94001bb18c5625c61c1` |
| `examples/slice-studio/ (tree)` | `669d864c9ae4890ca5866ea5b2e1ae37260fde575e3a5385740660673d6af2be` |
| `examples/map-page/ (tree)` | `7bda8429505a5db7d4d95f9e4f2eb5a9a85dc22b79ea3d383109d8eb40f8870b` |

Meaning: `contract.schema.json` = the generated schema; `evidence/grammar-v6/` = the Rust reader types (scratch crate, the definition to port); `parity.json`, `parity-table.md` = the 97-case parity with today's reader (97 cases: 88 equal, 8 deliberate differences, 0 unexplained); `examples/*` = 38 valid files, 52 structural and 29 semantic violations; `reachability.json` = a provider gains an operation and no narrow grant widens; `compat-check.json` = the 36 valid files of the earlier freeze, minus the removed key, accepted; `sigcheck.json` = example against source (52 exact, 10 GAP, 0 mismatch).

## 3. What changes after the freeze, and how

| Change | Allowed? |
|---|---|
| Any change to a hashed file | **Only by a recorded decision**: a numbered decision record (AD or `REMAINING-DECISIONS.md` entry) that names the defect or need, the evidence, the new hashes and the owner who approved it. The manifest changes in the same commit. |
| A defect in the frozen grammar | Allowed **only with a demonstrated defect**: a failing example, a parity case or a source mismatch, named in the record. I found no such defect in this preparation. |
| Wider marker (a new key, a new kind) | A new marker (`archkeel-contract-7`). Marker 6 never gains a key silently. |
| Porting the scratch crate into `native/contract` | Allowed and expected (slice S1). It must keep the same keys, the same constraints and the same schema bytes (S1 test: the generated schema equals the frozen one). |
| Deliberate differences to today's parser | The 8 listed in `SCHEMA-AUTHORITY.md` section 3 only. A new difference needs a record. |
| Examples and evidence scripts | May gain cases. They may not lose one or change a verdict without a record. |
| Prose in documents not listed above | Free. |

## 4. Not frozen (open, outside the grammar)

The Eval API (`verify`), ownership option O1 or O2, the cross-part check, repository settings, C1 to C7, the supersession of AD-1810, AD-2405, AD-2665, and the Frame protocol. See `IMPLEMENTATION-PLAN.md`.

## 5. What changed against the earlier freeze, and the marker

`omittable`, `obligation` and `lifecycle` on a grant (additive); `required_interfaces` removed and `through` required (breaking: the file `compat-check.json` shows 26 of 36 earlier files accepted after the first, 36 after adding explicit lists); the examples use `errors` for a rejection, `Error` for the TypeScript rejection, and keep the source type `string` for `view`. **No new marker** if the owner approves before any production use: no file with marker 6 exists outside review artifacts (the only `.archkeel.json` files in the repository are marker-5 fixtures and the examples under `docs/review/`), Core refuses marker 6, and no marker-6 reader or writer exists. **Marker 7 is required** if a production reader, a writer or a committed contract uses marker 6 before the approval.
