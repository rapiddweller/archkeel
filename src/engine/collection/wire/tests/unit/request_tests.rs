// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

// Consumer: the collector binary reads exactly what `facts_codec.encode_request` writes.

use serde_json::{json, Value};

use super::*;
use archkeel_facts::envelope::{Dirty, UnknownDirty};
use archkeel_facts::protocol::{reply_version, Version};
use archkeel_facts::request::Request;
use archkeel_facts::request::{PythonPhase, PythonRequest};

fn request(version: &str) -> Value {
    json!({
        "protocol_version": version,
        "source": {"root": "/repository", "git_head": "a".repeat(40), "dirty": false},
        "scope": {"roots": ["src"], "namespace": "shop"},
        "resolver": {"language": "typescript", "tsconfig": "tsconfig.json"},
    })
}

fn decoded(value: &Value) -> Result<TypeScriptRequest, String> {
    decode(&serde_json::to_vec(value).unwrap())
}

#[test]
fn a_request_encodes_back_to_the_value_it_was_decoded_from() {
    let mut bundler = request("17.0.0");
    bundler["resolver"]["bundler"] = json!(true);
    let mut unknown = request("17.0.0");
    unknown["source"]["dirty"] = json!("unknown");
    let mut v9 = request("18.0.0");
    v9["scope"]["exclude_test_sources"] = json!(false);
    let mut rust = request("17.0.0");
    rust["resolver"] = json!({"language": "rust"});
    for value in [request("17.0.0"), bundler, unknown, v9, rust] {
        let typed: Request = serde_json::from_value(value.clone()).unwrap();
        assert_eq!(serde_json::to_value(&typed).unwrap(), value);
    }
}

#[test]
fn a_field_that_the_request_does_not_know_or_a_wrong_type_is_refused() {
    let mut value = request("17.0.0");
    value["extra"] = json!(1);
    assert!(decoded(&value)
        .unwrap_err()
        .contains("unknown field `extra`"));
    for (pointer, replacement, text) in [
        ("/source/git_head", json!(1), "invalid type: integer"),
        ("/scope/roots", json!("src"), "invalid type: string"),
        ("/resolver/tsconfig", json!(null), "invalid type: null"),
        (
            "/resolver/language",
            json!("kotlin"),
            "unknown variant `kotlin`",
        ),
    ] {
        let mut value = request("17.0.0");
        *value.pointer_mut(pointer).unwrap() = replacement;
        let error = decoded(&value).unwrap_err();
        assert!(error.starts_with("invalid collection request: "), "{error}");
        assert!(error.contains(text), "{pointer}: {error}");
    }
    let mut value = request("17.0.0");
    value["source"].as_object_mut().unwrap().remove("dirty");
    assert!(decoded(&value)
        .unwrap_err()
        .contains("missing field `dirty`"));
}

#[test]
fn decodes_the_requests_the_host_sends_to_typescript() {
    let request = decoded(&request("17.0.0")).unwrap();
    assert_eq!(request.protocol_version, Version::V17);
    assert_eq!(request.scope.roots, ["src"]);
    assert_eq!(request.scope.namespace, "shop");
    assert_eq!(request.resolver.tsconfig, "tsconfig.json");
    assert!(!request.resolver.bundler && !request.excludes_test_sources());
}

#[test]
fn version_18_carries_the_test_scope_and_older_versions_refuse_it() {
    let mut value = request("18.0.0");
    assert_eq!(decoded(&value).unwrap_err(), "scope fields mismatch");
    value["scope"]["exclude_test_sources"] = json!(true);
    let request_v9 = decoded(&value).unwrap();
    assert!(request_v9.excludes_test_sources());
    assert_eq!(request_v9.protocol_version, Version::V18);
    value["protocol_version"] = json!("17.0.0");
    assert_eq!(decoded(&value).unwrap_err(), "scope fields mismatch");
}

#[test]
fn the_reply_version_is_the_version_the_host_accepts() {
    assert_eq!(reply_version(Version::V17), Version::V17);
    assert_eq!(reply_version(Version::V18), Version::V18);
    assert_eq!(reply_version(Version::V19), Version::V19);
}

#[test]
fn refuses_versions_the_typescript_host_never_sends() {
    for version in ["1.0.0", "7.0.0", "11.0.0", "16.0.0", ""] {
        let error = decoded(&request(version)).unwrap_err();
        assert!(
            error.contains(
                "unsupported collection protocol version, expected one of 17.0.0, 18.0.0, 19.0.0"
            ),
            "{error}"
        );
    }
}

#[test]
fn bundler_is_present_only_when_true() {
    let mut value = request("17.0.0");
    value["resolver"]["bundler"] = json!(true);
    assert!(decoded(&value).unwrap().resolver.bundler);
    value["resolver"]["bundler"] = json!(false);
    let error = decoded(&value).unwrap_err();
    assert!(
        error.contains("resolver.bundler must be true when present"),
        "{error}"
    );
}

#[test]
fn refuses_other_languages_and_unsafe_paths() {
    let mut value = request("17.0.0");
    value["resolver"] = json!({"language": "kotlin"});
    assert!(decoded(&value)
        .unwrap_err()
        .contains("unknown variant `kotlin`"));
    let cases = [
        (
            "/source/root",
            json!("relative/root"),
            "source.root must be an absolute path",
        ),
        (
            "/scope/roots",
            json!(["../src"]),
            "scope.roots must stay inside the source tree",
        ),
        (
            "/scope/roots",
            json!(["src", "src/a"]),
            "scope.roots must not overlap",
        ),
        (
            "/scope/roots",
            json!(["src", "src"]),
            "scope.roots must not repeat",
        ),
        (
            "/scope/roots",
            json!([]),
            "scope.roots must be a nonempty array",
        ),
        (
            "/scope/namespace",
            json!("shop-x"),
            "scope.namespace must be a dotted namespace",
        ),
        (
            "/source/dirty",
            json!("yes"),
            "source.dirty must be a boolean or unknown",
        ),
    ];
    for (pointer, replacement, message) in cases {
        let mut value = request("17.0.0");
        *value.pointer_mut(pointer).unwrap() = replacement;
        let error = decoded(&value).unwrap_err();
        assert!(error.contains(message), "{pointer}: {error}");
    }
}

#[test]
fn accepts_windows_roots_and_the_unknown_dirty_state() {
    let mut value = request("17.0.0");
    value["source"]["root"] = json!(concat!("C", ":\\work\\repository"));
    value["source"]["dirty"] = json!("unknown");
    let request = decoded(&value).unwrap();
    assert_eq!(request.source.dirty, Dirty::Unknown(UnknownDirty::Unknown));
    value["source"]["root"] = json!(concat!("C", ":\\work/repository"));
    assert!(decoded(&value).is_err());
}

#[test]
fn selecting_rust_transfers_the_prepared_workspace_inventory() -> Result<(), &'static str> {
    use archkeel_facts::request::{
        CargoMetadataSnapshot, CargoMetadataState, CargoWorkspace, Resolver,
    };

    let mut value = request("17.0.0");
    value["resolver"] = json!({"language": "rust"});
    let mut input: Request = serde_json::from_value(value).unwrap();
    let Resolver::Rust(settings) = &mut input.resolver else {
        return Err("expected Rust settings");
    };
    let workspaces = vec![CargoWorkspace::default()];
    let allocation = workspaces.as_ptr();
    settings.cargo_metadata = CargoMetadataState::Available(CargoMetadataSnapshot {
        workspaces,
        ..Default::default()
    });
    let typed = input.rust().unwrap();
    let CargoMetadataState::Available(metadata) = typed.resolver.cargo_metadata else {
        return Err("lost prepared Cargo metadata");
    };
    assert_eq!(metadata.workspaces.as_ptr(), allocation);
    Ok(())
}

#[test]
fn a_rust_request_has_a_resolver_with_one_field() {
    let mut value = request("17.0.0");
    value["resolver"] = json!({"language": "rust"});
    let rust = decode_rust(&serde_json::to_vec(&value).unwrap()).unwrap();
    assert_eq!(
        rust.resolver,
        archkeel_facts::request::RustSettings::default()
    );
    value["resolver"] = json!({"language": "rust", "tsconfig": "tsconfig.json"});
    let refused = decode_rust(&serde_json::to_vec(&value).unwrap());
    assert!(refused.unwrap_err().contains("unknown field `tsconfig`"));
    value["resolver"] = json!({"language": "typescript", "tsconfig": "tsconfig.json"});
    let refused = decode_rust(&serde_json::to_vec(&value).unwrap());
    assert_eq!(
        refused.unwrap_err(),
        "Rust collector requires the Rust resolver"
    );
    value["resolver"] = json!({"language": "rust"});
    assert_eq!(
        decoded(&value).unwrap_err(),
        "TypeScript collector requires the TypeScript resolver"
    );
}

fn python(version: &str) -> Value {
    let mut value = request(version);
    value["scope"]["exclude_test_sources"] = json!(false);
    value["resolver"] = json!({
        "language": "python",
        "phase": "imports",
        "interpreter": {
            "version": "3.11.12",
            "stdlib_module_names": ["abc", "os"],
            "builtin_module_names": ["sys"],
        },
    });
    value
}

fn decoded_python(value: &Value) -> Result<PythonRequest, String> {
    decode_python(&serde_json::to_vec(value).unwrap())
}

#[test]
fn a_python_request_is_version_19_and_carries_the_interpreter_block() {
    let value = python("19.0.0");
    let typed = decoded_python(&value).unwrap();
    assert_eq!(typed.protocol_version, Version::V19);
    assert_eq!(typed.resolver.phase, PythonPhase::Imports);
    assert_eq!(
        typed
            .resolver
            .interpreter
            .as_ref()
            .unwrap()
            .version
            .as_str(),
        "3.11.12"
    );
    let whole: Request = serde_json::from_value(value.clone()).unwrap();
    assert_eq!(serde_json::to_value(&whole).unwrap(), value);
    assert_eq!(
        decoded(&value).unwrap_err(),
        "TypeScript collector requires the TypeScript resolver"
    );
}

#[test]
fn the_python_resolver_and_version_19_need_each_other() {
    let mut old = python("18.0.0");
    assert_eq!(
        decoded_python(&old).unwrap_err(),
        "the Python resolver requires protocol 19.0.0"
    );
    old["protocol_version"] = json!("17.0.0");
    old["scope"]
        .as_object_mut()
        .unwrap()
        .remove("exclude_test_sources");
    assert!(decoded_python(&old).is_err());
    let mut typescript = request("19.0.0");
    typescript["scope"]["exclude_test_sources"] = json!(false);
    assert_eq!(
        decoded(&typescript).unwrap_err(),
        "protocol 19.0.0 requires the Python resolver"
    );
}

#[test]
fn the_interpreter_block_is_closed_and_checked() {
    let cases = [
        (
            "/resolver/interpreter/extra",
            json!(1),
            "unknown field `extra`",
        ),
        (
            "/resolver/phase",
            json!("providers"),
            "unknown variant `providers`",
        ),
        (
            "/resolver/interpreter/version",
            json!("3.10.4"),
            "Python 3.11 to 3.14",
        ),
        (
            "/resolver/interpreter/version",
            json!("3.15.0"),
            "Python 3.11 to 3.14",
        ),
        (
            "/resolver/interpreter/version",
            json!("3.11"),
            "a full Python version",
        ),
        (
            "/resolver/interpreter/version",
            json!("2.7.18"),
            "a full Python version",
        ),
        (
            "/resolver/interpreter/stdlib_module_names",
            json!(["os", "abc"]),
            "stdlib_module_names must be sorted and unique",
        ),
        (
            "/resolver/interpreter/builtin_module_names",
            json!(["sys", "sys"]),
            "builtin_module_names must be sorted and unique",
        ),
        (
            "/resolver/interpreter/builtin_module_names",
            json!(["no-name"]),
            "builtin_module_names must hold module names",
        ),
    ];
    for (pointer, replacement, message) in cases {
        let mut value = python("19.0.0");
        let (parent, key) = pointer.rsplit_once('/').unwrap();
        value.pointer_mut(parent).unwrap()[key] = replacement;
        let error = decoded_python(&value).unwrap_err();
        assert!(error.contains(message), "{pointer}: {error}");
    }
    let hostile = [
        "3.11.1\u{0}",
        "3.11.1 junk",
        "+3.11.1",
        "03.11.1",
        "3.11.1.4",
        "3.011.1",
        "3.11.01",
        "3.11.1rc",
        "3.11.1x1",
        "3.11.1++",
        "3.11.",
        "3.11.1+rc1",
    ];
    for version in hostile {
        let mut value = python("19.0.0");
        value["resolver"]["interpreter"]["version"] = json!(version);
        let error = decoded_python(&value).unwrap_err();
        assert!(
            error.contains("a full Python version"),
            "{version:?}: {error}"
        );
    }
    for version in [
        "3.14.0rc1",
        "3.13.0a2",
        "3.12.0b4",
        "3.12.10+",
        "3.13.0rc2+",
        "3.11.0",
    ] {
        let mut value = python("19.0.0");
        value["resolver"]["interpreter"]["version"] = json!(version);
        assert!(decoded_python(&value).is_ok(), "{version}");
    }
}

#[test]
fn a_duplicate_key_is_refused_because_the_request_is_ambiguous() {
    let text = r#"{"protocol_version":"17.0.0","source":{"root":"/r","git_head":"a","dirty":false},
        "scope":{"roots":["src"],"namespace":"shop","namespace":"other"},
        "resolver":{"language":"typescript","tsconfig":"tsconfig.json"}}"#;
    let error = decode(text.as_bytes()).unwrap_err();
    assert!(error.contains("duplicate field `namespace`"), "{error}");
}

// Consumer: the native Dart collector (#880, PR 8 slice 2). The host writes the Dart resolver
// `{"language": "dart"}` with protocol 3.0.0, 8.0.0 or 9.0.0; protocol 19.0.0 stays Python only.

fn dart(version: &str) -> Value {
    let mut value = request(version);
    value["resolver"] = json!({"language": "dart"});
    if matches!(version, "18.0.0" | "19.0.0") {
        value["scope"]["exclude_test_sources"] = json!(true);
    }
    value
}

fn decoded_dart(value: &Value) -> Result<archkeel_facts::request::DartRequest, String> {
    decode_dart(&serde_json::to_vec(value).unwrap())
}

#[test]
fn a_dart_request_decodes_with_each_protocol_that_the_host_sends_for_dart() {
    for version in ["17.0.0", "18.0.0"] {
        let value = dart(version);
        let typed = decoded_dart(&value).unwrap();
        assert_eq!(typed.scope.namespace, "shop", "{version}");
        let wire: Request = serde_json::from_value(value.clone()).unwrap();
        assert_eq!(serde_json::to_value(&wire).unwrap(), value, "{version}");
    }
    assert!(decoded_dart(&dart("18.0.0"))
        .unwrap()
        .excludes_test_sources());
}

#[test]
fn protocol_19_stays_python_only_and_each_collector_refuses_another_language() {
    assert_eq!(
        decoded_dart(&dart("19.0.0")).unwrap_err(),
        "protocol 19.0.0 requires the Python resolver"
    );
    assert_eq!(
        decoded_dart(&request("17.0.0")).unwrap_err(),
        "Dart collector requires the Dart resolver"
    );
    assert_eq!(
        decoded(&dart("17.0.0")).unwrap_err(),
        "TypeScript collector requires the TypeScript resolver"
    );
    let mut extra = dart("17.0.0");
    extra["resolver"]["tsconfig"] = json!("tsconfig.json");
    assert!(decoded_dart(&extra)
        .unwrap_err()
        .contains("unknown field `tsconfig`"));
}

#[test]
fn a_request_with_a_retired_version_is_refused_with_the_version_to_send() {
    for (retired, current) in [
        ("3.0.0", "17.0.0"),
        ("8.0.0", "17.0.0"),
        ("9.0.0", "18.0.0"),
        ("10.0.0", "19.0.0"),
    ] {
        // The old frame names the source `snapshot`, and the key comes before the version.
        let frame = format!(
            r#"{{"snapshot":{{"root":"/r","git_head":"a","dirty":false}},"protocol_version":"{retired}","scope":{{"roots":["src"],"namespace":"shop"}},"resolver":{{"language":"typescript","tsconfig":"tsconfig.json"}}}}"#
        );
        let error = decode(frame.as_bytes()).unwrap_err();
        assert!(
            error.contains(&format!("protocol {retired} is retired"))
                && error.contains(&format!("send {current}")),
            "{error}"
        );
        assert!(decoded(&request(retired))
            .unwrap_err()
            .contains("is retired"));
    }
}

#[test]
fn a_current_version_with_the_old_field_name_is_refused() {
    let mut value = request("17.0.0");
    let source = value["source"].take();
    value.as_object_mut().unwrap().remove("source");
    value["snapshot"] = source;
    let error = decoded(&value).unwrap_err();
    assert!(error.contains("unknown field `snapshot`"), "{error}");
}
