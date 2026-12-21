// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

// The checks of `cli/config.py::parse_config` that decide a field of the request (AD-406).

use super::*;
use crate::producers::settings::parse;

fn parsed(text: &str) -> Result<Config, Refused> {
    parse(text.as_bytes(), "archkeel.toml", true).map_err(|error| error.reason)
}

const BASE: &str = "[scan]\nroots = [\"src\"]\nnamespace = \"app\"\n";

fn typescript(extra: &str) -> Result<Config, Refused> {
    parsed(&format!("{BASE}language = \"typescript\"\n{extra}"))
}

#[test]
fn a_typescript_scan_gives_its_settings_with_the_python_defaults() {
    assert_eq!(
        typescript(""),
        Ok(Config {
            profile: archkeel_facts::envelope::Profile::TypeScript,
            roots: vec!["src".to_owned()],
            namespace: "app".to_owned(),
            contract: Some(CONTRACT_FILE.to_owned()),
            tsconfig: "tsconfig.json".to_owned(),
            bundler: false,
            assembly_manifest: None,
            assembly_page: None,
            exclude_test_sources: true,
            python: None,
            import_roots_ambiguous: false,
            typescript_declarations: false,
        })
    );
    let set = typescript(
        "tsconfig = \"./tsconfig.app.json\"\nbundler = true\nexclude_test_sources = true\n",
    )
    .unwrap();
    // `_path` keeps the tsconfig text; the roots and the contract take their POSIX form.
    assert_eq!(set.tsconfig, "./tsconfig.app.json");
    assert!(set.bundler && set.exclude_test_sources);
    let inclusive = format!("{BASE}exclude_test_sources = false\n");
    assert!(
        !parse(inclusive.as_bytes(), "archkeel.toml", false)
            .unwrap()
            .exclude_test_sources
    );
}

#[test]
fn assembly_context_requires_both_paths() {
    let set =
        typescript("assembly_manifest = \"assembly.json\"\nassembly_page = \"src/index.html\"\n")
            .unwrap();
    assert_eq!(set.assembly_manifest.as_deref(), Some("assembly.json"));
    assert_eq!(set.assembly_page.as_deref(), Some("src/index.html"));
    assert!(typescript("assembly_manifest = \"assembly.json\"\n").is_err());
    assert!(typescript("assembly_page = \"src/index.html\"\n").is_err());
}

#[test]
fn roots_take_the_form_of_pure_posix_path() {
    let text = "[scan]\nroots = [\"./src/\", \"lib//a\", \".\"]\nnamespace = \"a\"\n\
                language = \"typescript\"\n";
    // "." overlaps every other root.
    assert_eq!(
        parsed(text),
        Err(Refused::Invalid("scan.roots must not overlap".to_owned()))
    );
    let text = "[scan]\nroots = [\"./src/\", \"lib//a\"]\nnamespace = \"a\"\n\
                language = \"typescript\"\n";
    let config = parsed(text).unwrap();
    assert_eq!(config.roots, ["src", "lib/a"]);
    assert_eq!(posix("."), ".");
}

#[test]
fn a_verification_finds_the_contract_from_the_root_and_a_discovery_has_none() {
    let text = b"[scan]\nroots = [\"src\"]\nnamespace = \"app\"\n";
    let verified = parse(text, "archkeel.toml", true).unwrap();
    assert_eq!(verified.contract.as_deref(), Some(CONTRACT_FILE));
    assert_eq!(parse(text, "archkeel.toml", false).unwrap().contract, None);
}

#[test]
fn the_removed_contract_key_is_refused_by_name_and_its_absence_is_fine() {
    for verification in [true, false] {
        for value in ["\"c.json\"", "\".archkeel.json\"", "\"\"", "1"] {
            let text = format!("{BASE}contract = {value}\n");
            let refused = parse(text.as_bytes(), "archkeel.toml", verification).unwrap_err();
            let message = format!("{:?}", refused.reason);
            assert!(
                message.contains("RETIRED FORMAT: scan.contract was removed"),
                "{message}"
            );
            assert!(
                message.contains("removed in 5.0: the contract tree is found from the root"),
                "{message}"
            );
            assert!(
                message.contains(
                    "https://github.com/rapiddweller/archkeel/blob/main/docs/migration-4-to-5.md#7-"
                ),
                "{message}"
            );
        }
        assert!(parse(BASE.as_bytes(), "archkeel.toml", verification).is_ok());
    }
}

#[test]
fn each_language_has_its_profile_and_a_configured_collector_is_unsupported_by_name() {
    for (language, profile) in [
        ("", Profile::Python),
        ("language = \"python\"\n", Profile::Python),
        ("language = \"dart\"\n", Profile::Dart),
    ] {
        assert_eq!(
            parsed(&format!("{BASE}{language}")).unwrap().profile,
            profile
        );
    }
    let refused = typescript("collector_argv = [\"/bin/x\"]\n");
    assert!(
        matches!(&refused, Err(Refused::Unsupported("collector", why)) if why.contains("/bin/x")),
        "{refused:?}"
    );
}

#[test]
fn a_rust_scan_needs_no_typescript_configuration() {
    let config = parsed(&format!(
        "{BASE}language = \"rust\"\nexclude_test_sources = true\n"
    ))
    .expect("the linked Rust collector can run this configuration");
    assert!(config.exclude_test_sources);
    assert_eq!(config.profile, archkeel_facts::envelope::Profile::Rust);
    let refused = parsed(&format!(
        "{BASE}language = \"rust\"\ncollector_argv = [\"/x\"]\n"
    ));
    assert!(matches!(refused, Err(Refused::Unsupported("collector", _))));
}

#[test]
fn an_invalid_configuration_is_refused_as_the_python_parser_refuses_it() {
    let cases = [
        ("[other]\n", "configuration must contain only [scan]"),
        ("[scan]\nroots = [\"src\"]\n", "[scan] requires roots"),
        ("unknown = 1\n", "[scan] requires roots"),
        ("language = \"go\"\n", "scan.language must be"),
        ("tsconfig = \"t.json\"\n", "scan.tsconfig is only valid"),
        ("bundler = true\n", "scan.bundler is only valid"),
    ];
    for (extra, message) in cases {
        let text = if extra.starts_with('[') {
            extra.to_owned()
        } else {
            format!("{BASE}{extra}")
        };
        let refused = parsed(&text);
        assert!(
            matches!(&refused, Err(Refused::Invalid(why)) if why.starts_with(message)),
            "{extra}: {refused:?}"
        );
    }
    let typed = [
        ("bundler = 1\n", "scan.bundler must be a boolean"),
        ("tsconfig = \".\"\n", "scan.tsconfig must be a safe POSIX"),
        (
            "tsconfig = \"../t.json\"\n",
            "scan.tsconfig must be a safe POSIX",
        ),
        (
            "tsconfig = \"/t.json\"\n",
            "scan.tsconfig must be a safe POSIX",
        ),
        (
            "tsconfig = \"t*.json\"\n",
            "scan.tsconfig must be a safe POSIX",
        ),
        (
            "exclude_test_sources = \"yes\"\n",
            "scan.exclude_test_sources",
        ),
        (
            "collector_timeout_seconds = 0\n",
            "scan.collector_timeout_seconds",
        ),
        (
            "collector_output_limit_bytes = true\n",
            "scan.collector_output_limit",
        ),
    ];
    for (extra, message) in typed {
        let refused = typescript(extra);
        assert!(
            matches!(&refused, Err(Refused::Invalid(why)) if why.starts_with(message)),
            "{extra}: {refused:?}"
        );
    }
}

#[test]
fn roots_and_namespace_are_checked() {
    let scan = |roots: &str, namespace: &str| {
        parsed(&format!(
            "[scan]\nroots = {roots}\nnamespace = {namespace}\nlanguage = \"typescript\"\n"
        ))
    };
    let cases = [
        scan("[]", "\"a\""),
        scan("[\"src\", \"src/\"]", "\"a\""),
        scan("[\"src\", \"src/a\"]", "\"a\""),
        scan("[\"a:b\"]", "\"a\""),
        scan("[\"src\"]", "\"a-b\""),
        scan("[\"src\"]", "\"1a\""),
        scan("[\"src\"]", "\"a.\""),
    ];
    for case in cases {
        assert!(matches!(case, Err(Refused::Invalid(_))), "{case:?}");
    }
    assert!(scan("[\"src\", \"srcx\"]", "\"a_b.c1\"").is_ok());
}

/// #749: a leading BOM is one byte order mark and no more; the shell reads it the same way.
#[test]
fn one_leading_byte_order_mark_is_read_and_any_other_is_refused() {
    let one = format!("\u{feff}{BASE}");
    assert!(parsed(&one).is_ok());
    let two = format!("\u{feff}\u{feff}{BASE}");
    assert!(matches!(parsed(&two), Err(Refused::Invalid(_))));
    let middle = BASE.replace("namespace", "\u{feff}namespace");
    assert!(matches!(parsed(&middle), Err(Refused::Invalid(_))));
}

#[test]
fn a_stated_root_is_a_folder_that_holds_the_file_and_changes_no_setting() {
    for root in [".", "..", "../.."] {
        let found = typescript(&format!("root = \"{root}\"\n"));
        assert_eq!(found, typescript(""), "{root}");
    }
    for root in ["", "sub", "../sub", "/abs", "./..", "..\\\\.."] {
        let found = typescript(&format!("root = \"{root}\"\n"));
        assert!(
            matches!(found, Err(Refused::Invalid(_))),
            "{root}: {found:?}"
        );
    }
    assert!(matches!(typescript("root = 1\n"), Err(Refused::Invalid(_))));
}

#[test]
fn the_removed_type_reach_key_is_refused() {
    let rust = |extra: &str| parsed(&format!("{BASE}language = \"rust\"\n{extra}"));
    assert!(rust("").is_ok());
    for bad in [
        rust("rust_type_reach = true\n"),
        rust("rust_type_reach = false\n"),
    ] {
        // The refusal names the removed key and the decision (one list of removed keys).
        let message = format!("{bad:?}");
        assert!(matches!(bad, Err(Refused::Invalid(_))), "{message}");
        assert!(
            message.contains("scan.rust_type_reach was removed"),
            "{message}"
        );
        assert!(message.contains("AD-3426"), "{message}");
        assert!(message.contains("AD-4406"), "{message}");
    }
}

#[test]
fn the_declarations_key_is_a_boolean_of_a_typescript_scan_only() {
    assert!(
        typescript("typescript_declarations = true\n")
            .unwrap()
            .typescript_declarations
    );
    assert!(!typescript("").unwrap().typescript_declarations);
    let rust = |extra: &str| parsed(&format!("{BASE}language = \"rust\"\n{extra}"));
    for bad in [
        typescript("typescript_declarations = \"yes\"\n"),
        rust("typescript_declarations = true\n"),
    ] {
        assert!(matches!(bad, Err(Refused::Invalid(_))));
    }
}

#[test]
fn a_json_system_document_is_refused_as_a_retired_format() {
    for verification in [true, false] {
        let refused = parse(b"{\"system\": {}}", "system.json", verification).unwrap_err();
        let message = format!("{:?}", refused.reason);
        assert!(message.contains("RETIRED FORMAT: system.json"), "{message}");
        assert!(message.contains("archkeel init"), "{message}");
    }
}

#[test]
fn toml_cannot_override_contract_declared_scan_scope() {
    use crate::config_scope::DeclaredScan;
    use crate::producers::settings::parse_with_defaults;

    let py_declared = DeclaredScan {
        language: crate::producers::declared::DeclaredLanguage::Default(
            archkeel_facts::language::Language::Python,
        ),
        roots: vec!["src".to_owned(), "lib".to_owned()],
        namespace: "app".to_owned(),
    };

    // Narrowing roots, dropping a root, changing language, or changing namespace is refused.
    for (toml, expected_field) in [
        (
            "[scan]\nlanguage = \"python\"\nroots = [\"src/clean\"]\nnamespace = \"app\"\n",
            "scan.roots",
        ),
        (
            "[scan]\nlanguage = \"python\"\nroots = [\"src\"]\nnamespace = \"app\"\n",
            "scan.roots",
        ),
        (
            "[scan]\nlanguage = \"rust\"\nroots = [\"src\", \"lib\"]\nnamespace = \"app\"\n",
            "scan.language",
        ),
        (
            "[scan]\nlanguage = \"python\"\nroots = [\"src\", \"lib\"]\nnamespace = \"other\"\n",
            "scan.namespace",
        ),
    ] {
        let err = parse_with_defaults(toml.as_bytes(), "archkeel.toml", true, Some(&py_declared))
            .unwrap_err();
        assert!(
            matches!(
                &err.reason,
                Refused::Invalid(message)
                    if message.contains(expected_field)
                        && message.contains("conflicts with .archkeel.json")
            ),
            "{toml}: {err:?}"
        );
    }

    // TypeScript tsconfig conflict (both explicit and defaulted) is refused.
    for declared_tsconfig in [Some("tsconfig.json".to_owned()), None] {
        let ts_declared = DeclaredScan {
            language: crate::producers::declared::DeclaredLanguage::new(
                archkeel_facts::language::Language::TypeScript,
                declared_tsconfig.as_deref(),
            )
            .unwrap(),
            roots: vec!["src".to_owned()],
            namespace: "shop".to_owned(),
        };
        let toml = "[scan]\nlanguage = \"typescript\"\nroots = [\"src\"]\nnamespace = \"shop\"\ntsconfig = \"tsconfig.clean.json\"\n";
        let err = parse_with_defaults(toml.as_bytes(), "archkeel.toml", true, Some(&ts_declared))
            .unwrap_err();
        assert!(
            matches!(
                &err.reason,
                Refused::Invalid(message)
                    if message.contains("scan.tsconfig")
                        && message.contains("conflicts with .archkeel.json")
            ),
            "{err:?}"
        );
    }

    // Positive controls: technical-only overrides and equivalent canonical scope succeed.
    let tech_only = "[scan]\npython = \"3.11\"\nexclude_test_sources = true\n";
    let merged = parse_with_defaults(
        tech_only.as_bytes(),
        "archkeel.toml",
        true,
        Some(&py_declared),
    )
    .unwrap();
    assert_eq!(merged.roots, ["src", "lib"]);
    assert_eq!(merged.namespace, "app");
    assert_eq!(merged.python.as_deref(), Some("3.11"));
    assert!(merged.exclude_test_sources);

    let equivalent =
        "[scan]\nlanguage = \"python\"\nroots = [\"./lib/\", \"src\"]\nnamespace = \"app\"\n";
    let ok = parse_with_defaults(
        equivalent.as_bytes(),
        "archkeel.toml",
        true,
        Some(&py_declared),
    )
    .unwrap();
    assert_eq!(ok.roots, ["lib", "src"]);
}

#[test]
fn empty_scan_stub_distinguishes_bare_placeholder_from_configured_or_broken_toml() {
    use crate::config_scope::is_empty_scan_stub;

    assert!(is_empty_scan_stub(b"[scan]\n"));
    assert!(is_empty_scan_stub(b"[scan]\nroot = \".\"\n"));
    assert!(!is_empty_scan_stub(b""));
    assert!(!is_empty_scan_stub(b"[scan\nbroken = ["));
    assert!(!is_empty_scan_stub(b"[scan]\nroots_typo = []\n"));
    assert!(!is_empty_scan_stub(
        b"[scan]\nexclude_test_sources = true\n"
    ));
    assert!(!is_empty_scan_stub(
        b"[scan]\nroots = [\"src\"]\nnamespace = \"app\"\n"
    ));
}
