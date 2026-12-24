# AD-359 The Rust core after the collector: crates and boundaries

**Status.** Accepted. Epic #880, WP6 slice 0c-1 (design WP6-0, section B).

**Decision.**
1. The owner approved this on 2026-11-11: one Rust process runs everything after the collector.
   It has seven crates: one binary (`archkeel-core`) and six libraries (`report`, `eval`, `model`,
   `contract`, `store`, `facts`). The shell sends the contract bytes and gets one Report frame.
   Milestone M1 is Cut A of the design.
2. The dependency graph points down only. `core` uses the libraries. `report` uses `eval`. `eval`
   uses `model` and `contract`. `model` uses `contract`, `store` and `facts` (amended by AD-363). `store` uses `facts`.
   `contract` uses only the value types `Ecosystem` and `Language` of `facts` (amended
   2026-12-24, #3055). A rule names the ecosystem of a library with the type of the library
   identity. Neither type holds an id, so a Target id can never be a source id.
   Cargo makes all public items of `facts` visible to `contract`. The contract tree limits
   the use to these two types, and the self-check enforces the limit.
3. The shell reads the root contract and each inside contract (it owns Git and the file system).
   It sends the bytes. The core reads no file.
4. Design intent, not decided here: a rule gives PASS only with a `ScopeComplete` value that only
   the scope proof of `model` can make, and a closed (rule kind, capability) table gives UNKNOWN
   outside it. Slices 0b and S4 decide these in their own records.
5. This slice adds `native/contract` (`archkeel-contract`). It parses contract bytes into typed and
   closed values: components, `requires`, the 12 structural rule kinds, the digest of the bytes and
   the canonical bytes of Python `contract_bytes`. The fields are private to the crate, so a
   `Contract` comes only from `parse`. It runs the checks in the order of `parse_contract`, so the
   first error has the same kind: `Invalid` (`ValueError`), `Version` (`ContractVersionError`) or
   `Input` (`ContractInputError`).
6. Slice 0c-1 stopped with `Unsupported` at the rest of the grammar. Slice 0c-2 parses it and
   removes that error kind ([AD-364](ad-364-the-rust-contract-parser-reads-the-whole-grammar.md)).

**Reason.** The model and the evaluator (64 000 lines of `ir/` and `check/`) need the contract in
Rust. A crate boundary checks "no source id in the contract" without a review. The parity with the
Python parser lets the dual run compare verdicts, because both engines read one contract.

**Rejected.**
- A serde derive that parses the contract structs. The grammar must tell an absent key from `null`
  and must keep the Python check order. A derive cannot give both. Serde only writes the canonical
  bytes (AD-364) and reads the words of the closed enums.
- A contract parser inside `store`. Then `contract` would see `facts`.
- A binary of the contract crate. The core is the only binary; the parity probe is an example.

**Limit.** The inside contract tree is not in Rust (AD-364). Rust is stricter than Python in
these cases:
- A repeated JSON key is `DuplicateKey` (as #982). Python keeps the last value.
- A lone surrogate escape: Python parses it, then `contract_bytes` fails with
  `UnicodeEncodeError`. Rust refuses it as invalid JSON.
- An integer above 2^64: `serde_json` reads it as a float, so the integer check of its field refuses
  it (in 0c-1 only `line`: "must be a positive integer"). Python accepts it.
- The XID tables of `unicode-ident` and of the Python release can differ for a new character.

**Tests.** `tests/test_rust_contract_parity.py`: `test_the_rust_parser_decides_each_contract_as_python_does`,
`test_a_repeated_key_is_refused_in_rust_and_kept_last_in_python`,
`test_a_declarations_object_and_a_python_only_rule_parse_as_in_python`;
`native/contract/src/contract_tests.rs`.
