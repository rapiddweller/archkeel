# GRAMMAR-FREEZE: statement for explicit owner approval

REVIEW ONLY. Not for merge. Prepared on the commit `de88a5a9abbf3122d0086b1e6ce50f70af4e9033` (the owner recommends approval of A1 to A10 there). Nothing is implemented. This statement takes effect **only when the owner approves it explicitly**.

## 1. What is frozen

- **Marker:** `archkeel-contract-6` (nodes) and `archkeel-layout-1` (layout files). A breaking change: Core refuses marker 6 today.
- **Grammar:** the field inventory of `CONTRACT-MINIMAL.md` section 1, A1 to A10 as in `REMAINING-DECISIONS.md`: methods reuse the operation model; a type-only grant is `through: []`; a grant authorizes no member unless `uses` lists it; a module port never bypasses a restricted `through`; `lifecycle: planned` replaces `planned`; `async`; variants with typed fields; typed rules and declarations of today's crate; one reader for marker 6 and no marker-5 path.
- **Layout:** the file `.archkeel.layout.json` is part of the logical contract. It is **outside the authorization identity** and **inside the complete document revision** (stale-edit check).
- **Authorization identity:** canonical content + relative paths + directory ownership. **Document revision:** every byte of every file, layout included.
- **Rule for every consumer:** the Rust types are the authority; the schema is generated from them; a pattern in the schema is a hint and never rejects what the reader accepts.

## 2. The files and hashes that define it (sha256)

Manifest: `FREEZE-HASHES.txt`. Verify: `python3 evidence/scripts/freeze_hashes.py docs/review/contract-minimal --check docs/review/contract-minimal/FREEZE-HASHES.txt` (result at the freeze commit: `freeze check: OK`). A tree line is the sha256 over the sorted (relative path, bytes) pairs of the folder.

| File | sha256 |
|---|---|
| `contract.schema.json` | `d2a1722875f28a09dcec81dcaedf0464b2c8d993975dd6a07795eda2b0627026` |
| `evidence/grammar-v6/src/main.rs` | `c9edc4d00ae8f710b48d87c8b5e235d246987682e78970e38da240cfc5a7e593` |
| `evidence/grammar-v6/Cargo.toml` | `4d68959245aba09e5d22ceaab9dd0b921cc7dc24bb33043c55a96725957d94f0` |
| `evidence/generated-v6.json` | `620e802d6d761dbdd7e7ccf50613e041e0a9adacfa6468a45ecdafc66011dad6` |
| `evidence/node-existing.json` | `e9808da6aabd39cca705c18c858af7f4f45012a157abde7826cbf4d8ce592b14` |
| `evidence/parity.json` | `edfb5c887a38df4a2eefe855dac36b679dcd975da93f51275c5ec2dc193e0ce1` |
| `evidence/parity-table.md` | `b6509bd2adb9625bd5eed1700bc19b10510b22d3163945b369735e8ab9dfabec` |
| `evidence/parity-extra.json` | `9a69c6a333acd2b18c58641c87826a066d226ddcc47ec9b255233b0a312d16bb` |
| `evidence/public-forms.json` | `ecee2610f1e020b4964de6328b43c25c54a007cc60c4942ebf24a93d76f6149b` |
| `evidence/sigcheck.json` | `61b7d0f0e18d49a258945795631d82d41c6bada407790b245e66e17dbbbe0517` |
| `evidence/layout-digest.json` | `904fd650d12d290ac281afdc0d1ca689ea309c2b9d7fa57c2aba5a256ff57cb1` |
| `evidence/eval-methods.json` | `5d7b2ef8791f0c504a10076ebc3b0ca68113fa05ee90f4266594311848f8efab` |
| `examples/RESULTS.json` | `23b5ea7b0d1baa7f7b8adadc19e8c30304f31b3f5a6b94aec01eeba72749f305` |
| `examples/CORE-PROOF.json` | `e8cefe1d3a9441cd475ecd429101ac9ef69e3ebb3b4330aeb1a43fb534506000` |
| `CONTRACT-MINIMAL.md` | `24de02e440f81ad04fdff4765b539c975783391cd2b3b8bdbfc67b009af17cb6` |
| `SCHEMA-AUTHORITY.md` | `e14c10c71399598644890b2546c83aaf0726921215837bf34a1e12659a223831` |
| `examples/minimal/ (tree)` | `33d8d0316cb33cdb0684c88a1c2f90b8d8fa3003fd193f5d09ad31257dec556b` |
| `examples/studio/ (tree)` | `d288d71375f3339154b556fc1b165056df13eeb3e506cdfac33f86e75a91a9fd` |
| `examples/slice/ (tree)` | `3d2cbfa3d216aaf2781a14da2315b8a956991ba936d4e22e6e7b5e1a6fc9129d` |
| `examples/slice-studio/ (tree)` | `5f08ba8d8702d13a5553413e58764573ee464edcdf6522ddd5a0159d5a41635b` |

Meaning: `contract.schema.json` = the generated schema; `evidence/grammar-v6/` = the Rust reader types (scratch crate, the definition to port); `parity.json`, `parity-table.md` = the 96-case parity with today's reader (88 equal, 7 deliberate differences, 0 unexplained); `examples/*` = 31 valid files, 47 structural and 34 semantic violations; `sigcheck.json` = example against source (52 exact, 10 GAP, 0 mismatch).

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
