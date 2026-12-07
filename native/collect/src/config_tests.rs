// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

// The checks of `cli/config.py::parse_config` that decide a field of the request (AD-406).

use super::*;

fn parsed(text: &str) -> Result<Config, Refused> {
    parse(text.as_bytes(), "archkeel.toml", true).map_err(|error| error.reason)
}

const BASE: &str = "[scan]\nroots = [\"src\"]\nnamespace = \"app\"\ncontract = \"c.json\"\n";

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
            contract: Some("c.json".to_owned()),
            tsconfig: "tsconfig.json".to_owned(),
            bundler: false,
            assembly_manifest: None,
            assembly_page: None,
            exclude_test_sources: false,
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
fn roots_and_contract_take_the_form_of_pure_posix_path() {
    let text = "[scan]\nroots = [\"./src/\", \"lib//a\", \".\"]\nnamespace = \"a\"\n\
                contract = \"./x//c.json\"\nlanguage = \"typescript\"\n";
    // "." overlaps every other root.
    assert_eq!(
        parsed(text),
        Err(Refused::Invalid("scan.roots must not overlap".to_owned()))
    );
    let text = "[scan]\nroots = [\"./src/\", \"lib//a\"]\nnamespace = \"a\"\n\
                contract = \"./x//c.json\"\nlanguage = \"typescript\"\n";
    let config = parsed(text).unwrap();
    assert_eq!(config.roots, ["src", "lib/a"]);
    assert_eq!(config.contract.as_deref(), Some("x/c.json"));
    assert_eq!(posix("."), ".");
}

#[test]
fn discovery_does_not_require_a_contract_path() {
    let text = b"[scan]\nroots = [\"src\"]\nnamespace = \"app\"\n";
    assert!(parse(text, "archkeel.toml", true).is_err());
    assert_eq!(parse(text, "archkeel.toml", false).unwrap().contract, None);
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
fn roots_namespace_and_contract_are_checked() {
    let scan = |roots: &str, namespace: &str, contract: &str| {
        parsed(&format!(
            "[scan]\nroots = {roots}\nnamespace = {namespace}\ncontract = {contract}\n\
             language = \"typescript\"\n"
        ))
    };
    let cases = [
        scan("[]", "\"a\"", "\"c\""),
        scan("[\"src\", \"src/\"]", "\"a\"", "\"c\""),
        scan("[\"src\", \"src/a\"]", "\"a\"", "\"c\""),
        scan("[\"a:b\"]", "\"a\"", "\"c\""),
        scan("[\"src\"]", "\"a-b\"", "\"c\""),
        scan("[\"src\"]", "\"1a\"", "\"c\""),
        scan("[\"src\"]", "\"a.\"", "\"c\""),
        scan("[\"src\"]", "\"a\"", "\".\""),
        scan("[\"src\"]", "\"a\"", "\"../c\""),
    ];
    for case in cases {
        assert!(matches!(case, Err(Refused::Invalid(_))), "{case:?}");
    }
    assert!(scan("[\"src\", \"srcx\"]", "\"a_b.c1\"", "\"c\"").is_ok());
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
    // AD-3426: the contract derives the compiler need; the operator allows the build. No key asks for it.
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

// --- `scan_namespace`: the one key that the system run reads of the configuration of another part ---------------

#[test]
fn scan_namespace_reads_the_text_and_accepts_the_empty_namespace_of_a_python_part() {
    assert_eq!(
        scan_namespace(b"[scan]\nroots = [\"src\"]\nnamespace = \"app\"\n"),
        Ok("app".to_owned())
    );
    assert_eq!(
        scan_namespace(b"[scan]\nnamespace = \"\"\n"),
        Ok(String::new())
    );
}

#[test]
fn scan_namespace_refuses_a_configuration_that_names_no_namespace_text() {
    for bad in [
        b"[scan]\nroots = [\"src\"]\n".as_slice(),
        b"[scan]\nnamespace = 3\n".as_slice(),
        b"[other]\nnamespace = \"app\"\n".as_slice(),
        b"not toml = = =".as_slice(),
        &[0xff, 0xfe],
    ] {
        assert!(scan_namespace(bad).is_err(), "{bad:?}");
    }
}
