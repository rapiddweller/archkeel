# AD-596 The core frame has one generated schema and the shell reads it

**Status.** Proposed. Part of #880. It builds on AD-432 (the core is the only decision path),
AD-390 and AD-422 (the shell reads one frame and fails closed) and AD-592 (the shell contract
names each crossing).

**Reason.** The frame `archkeel-core-frame-1` is the one interface between the core and the shell.
The Rust types of `native/report` and `native/core` wrote it, and `core_frame.py` kept hand-written
lists of its keys. Two sources could drift; a new key in the core would be a refusal in the shell,
and a key that the core dropped would stay accepted.

**Decision.**
1. `native/core/src/frame_schema.rs` generates the schema from the types that write the frame
   (`schemars`, the pinned release of the facts crate): the `Ruling` of the report and `Parts` of
   the core. It joins their properties as `engine_frame::write` joins the keys, adds
   `unsupported.rules` and `html`, and closes each object.
2. The file `schema/archkeel-core-frame-1.schema.json` is committed. A core test fails when it
   differs from the generated text; `cargo test -p archkeel-core -- --ignored
   write_the_frame_schema` writes it. The wheel carries it as `archkeel/schema/`.
3. The new shell part `schema` (`core_schema.py`, standard library only) checks each frame against
   that file before the typed read. It supports only the keywords that the generated schema uses
   and refuses any other keyword, so a schema change that it cannot check fails closed.
4. `core_frame.py` has no list of keys any more. The checks of meaning stay in the shell: the
   premise, the explaining rows, the binding to the request and the `self_test.collect` of a scan.
5. `core_only.py` is split at the seam of the command line: the new part `arguments`
   (`core_arguments.py`) reads the options and refuses by name what this line does not serve. The
   rule `SHELL-ONLY-COMMANDS-PARSE-ARGUMENTS` names it.
6. The 30 private-name crossings of AD-592 are gone. The decoding helpers of `core_json` are
   `as_object`, `as_text`, `as_texts`, `as_count`, `as_fields` and `check_measures`; the readers of
   `core_evidence` are `read_details`, `read_locations` and `read_collection_gaps`. Each is public
   and documented in its part.

**Limits.** `sections` items, `self_test.collect` and the `kind` words of `self_test.contract.rules`
are open in the schema: the core writes them as plain values. The nested decoders of the shell
(`core_evidence`, `core_explain`, `core_topology`, `core_baseline`) still list their own fields
beside the schema; the schema now refuses a wrong shape first. The refusal on stderr
(`archkeel-core-refusal-1`) is a second, separate protocol with its own list in `read_refusal`.

## Amendment (2026-12-16): the tests validate Core output, not the shell

**Status.** Approved by the architect, December 2026 (option A: run-time check in tests only).

**Reason.**
- The core is bound to the source tree of its shell by the build digest. A wheel carries a shell and a core
  from one tree. The shell cannot meet a core that writes another schema.
- `core_schema.py` was a 497-line hand-written copy of a standard algorithm (AD-3245). It lacked
  `if`/`then`/`contains` at first and gave wrong results because of that. A copy that can differ from the
  standard validator is a risk, not a guard.

**Decision.**
1. Point 3 above no longer applies. The shell does not check a frame, a refusal or a contract result against
   the schema at run time. `check_frame`, `check_refusal`, `check_contract`, `check_node6` and the compiler
   are deleted.
2. The tests prove that Core output fits the committed schemas. They use the standard `jsonschema` library
   (Draft 2020-12, a dev dependency) through `tests/schema_oracle.py`: real frame, real contract result,
   refusal, topology and the contract files of the repository. A mutation test shows that the schemas
   refuse an extra or a missing field.
3. `core_schema.py` keeps only the readers of schema data: `schema_file`, `frame_variants`, `budget`,
   `contract_definitions` and `LIVE_SCHEMAS`. They read enum words, limits and definitions. They do not validate.
4. These checks stay at run time, and they fail closed:
   - the answer is one JSON document without a repeated key (`core_frame._document`, `core_json.unique_fields`);
   - the frame has the protocol word `archkeel-core-frame-2` (`core_frame.read_frame`);
   - the core binary matches its digest (`core_binary.confirm`) and the frame names the request and
     the tree that the shell sent (`core_binding`);
   - a missing field or a field of the wrong type stops the run with exit 2 and no verdict: the typed
     readers raise `CoreError`; a direct key read of a frame field ends as an internal error.
5. The typed readers no longer refuse an unknown extra field. The closed schema and its test own that rule.
