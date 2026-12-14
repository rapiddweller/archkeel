# AD-3995: A 4.x repository gets refusals that it can act on

Status: accepted with the change. Amends AD-776 for an explicit `--root`.

## Context

A run of 5.0 on a real 4.x repository (`datamimic-ee`, with `scan.contract` in `archkeel.toml`)
showed three defects in the onboarding path:

1. The migration hint said `see docs/migration-4-to-5.md section 7`. The user's repository has no
   such file.
2. `archkeel studio --root REPO --config /outside/archkeel.toml` refused with
   `an Explorer snapshot path leaves the project root` and the fix `run again; report it`. This
   reads as an internal fault. `validate` refused the same input in the core with
   `--config must be a safe POSIX relative path` and the wrong fix `correct that key of [scan]`.
3. `archkeel init --help` sent a user with a scan configuration to `studio --discovery`. A 4.x
   configuration is refused there too, because the core has one configuration reader for all modes.

## Decision

1. The hint (`collect::migration::MIGRATION_HINT`) names the absolute GitHub address of section 7
   of the migration guide.
2. When `--root` is given, `ProjectRoot.of` refuses a `--config` whose resolved path is not below
   the root (`invalid_input`). The message says that the file must be below the root. The core
   reads the configuration below the root (`safe_config`), and the Explorer snapshot keys the
   file by that relative path. So an outside file stays refused. `ProjectRoot` already owns the
   binding of root and configuration (AD-776). Its other path refuses an outside file in the same
   way. The core keeps its own check for the other unsafe forms.
3. Discovery keeps the refusal of `scan.contract`. A second rule that ignores the key only in
   discovery would be a second reader and a silent fallback. The `init --help` and `validate --help`
   texts say that a 4.x configuration must lose the key first. The fix line of a retired `[scan]`
   key says `delete that retired key from [scan], then run again.`, not `archkeel init`, which
   replaces no file.

## Rejected

- Key an outside configuration by its content digest. The core refuses the path anyway, so the
  Explorer would only fail later.
- Accept an absolute `--config` inside the root and make it relative. No user asked for it.

## Proof

- `tests/test_cli_config_root.py::test_an_explicit_root_refuses_a_config_outside_it_by_name`
  (`validate` and `studio`; it fails before the change with `core_error`).
- `tests/test_cli_refused_part.py::test_a_config_refusal_names_the_fix_of_its_cause`.
- `tests/test_cli_text_output_refusals.py::test_a_missing_root_node_names_the_setting_that_points_at_it`
  and the Rust test `the_removed_contract_key_is_refused_by_name_and_its_absence_is_fine`.
