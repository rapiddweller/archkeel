// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

use super::pinned_names;

#[test]
fn pinned_names_distinguishes_versions_from_absent_owners() {
    assert!(pinned_names("archkeel-python-analyzer@3.12").is_some_and(|n| n.contains(&"os")));
    let older = pinned_names("archkeel-python-analyzer@3.13").unwrap();
    let newer = pinned_names("archkeel-python-analyzer@3.14").unwrap();
    assert!(older.contains(&"os") && newer.contains(&"os"));
    assert!(!older.contains(&"compression"));
    assert!(newer.contains(&"compression"));
    assert!(!older.contains(&"requests") && !newer.contains(&"requests"));
    assert!(pinned_names("archkeel-python-analyzer@3.10").is_none());
}

#[test]
fn linked_syntax_profiles_do_not_replay_or_prove_closure() {
    use crate::envelope::{cycle::proves_cycle_scope, Profile};
    use crate::profile_traits::{Layout, PairGapDrop};

    for profile in [Profile::Java, Profile::Kotlin] {
        assert_eq!(Profile::parse(profile.as_str()), Some(profile));
        let id = serde_json::to_value(profile).unwrap();
        assert_eq!(id, profile.as_str());
        assert!(serde_json::from_value::<Profile>(id).is_err());
        assert!(!proves_cycle_scope(profile));
        assert_eq!(profile.language().layout(), Layout::Other);
        assert_eq!(profile.pair_gap_drop(), PairGapDrop::Never);
        assert!(!profile.language().public_symbols());
    }
}

#[test]
fn discovery_preserves_linked_syntax_request_identity() -> Result<(), &'static str> {
    use crate::envelope::{Dirty, Profile};
    use crate::protocol::Version;
    use crate::request::{JavaSettings, KotlinSettings, Request, Resolver, Scope, SourceInput};

    for (profile, resolver) in [
        (Profile::Java, Resolver::syntax::<JavaSettings>()),
        (Profile::Kotlin, Resolver::syntax::<KotlinSettings>()),
    ] {
        assert_eq!(profile.language_name(), resolver.language().as_str());
        let mut request = Request {
            protocol_version: Version::V18,
            source: SourceInput {
                root: "/repository".to_owned(),
                git_head: "a".repeat(40),
                dirty: Dirty::Known(false),
            },
            scope: Scope {
                roots: vec!["src".to_owned()],
                namespace: "demo".to_owned(),
                exclude_test_sources: Some(false),
            },
            resolver,
        };
        request.validate().unwrap();
        let identity = serde_json::to_value(&request).unwrap();
        assert_eq!(
            identity["resolver"],
            serde_json::json!({"language": profile.language_name()})
        );
        assert!(serde_json::from_value::<Request>(identity.clone()).is_err());
        let Resolver::Syntax(settings) = &mut request.resolver else {
            return Err("this case requires a linked syntax resolver");
        };
        settings.code_index = true;
        assert_eq!(serde_json::to_value(&request).unwrap(), identity);
        assert_eq!(
            request
                .clone()
                .syntax::<JavaSettings>()
                .ok()
                .map(|typed| typed.resolver.code_index),
            (profile == Profile::Java).then_some(true)
        );
        assert_eq!(
            request
                .clone()
                .syntax::<KotlinSettings>()
                .ok()
                .map(|typed| typed.resolver.code_index),
            (profile == Profile::Kotlin).then_some(true)
        );
        request.protocol_version = Version::V19;
        assert!(request.validate().is_err());
    }
    Ok(())
}

#[test]
fn jvm_requests_accept_an_empty_namespace_and_dart_requests_do_not() {
    use crate::envelope::Dirty;
    use crate::protocol::Version;
    use crate::request::{
        DartSettings, JavaSettings, KotlinSettings, Request, Resolver, Scope, SourceInput,
    };

    // JVM source set roots can hold several top packages (AD-4469).
    for (resolver, accepted) in [
        (Resolver::syntax::<JavaSettings>(), true),
        (Resolver::syntax::<KotlinSettings>(), true),
        (Resolver::Dart(DartSettings {}), false),
    ] {
        let request = Request {
            protocol_version: Version::V18,
            source: SourceInput {
                root: "/repository".to_owned(),
                git_head: "a".repeat(40),
                dirty: Dirty::Known(false),
            },
            scope: Scope {
                roots: vec!["src".to_owned()],
                namespace: String::new(),
                exclude_test_sources: Some(false),
            },
            resolver,
        };
        let answer = request.validate();
        assert_eq!(answer.is_ok(), accepted);
        if !accepted {
            assert_eq!(
                answer.unwrap_err(),
                "The namespace is empty. Dart needs the name of its top package, such as `shop`."
            );
        }
    }
}
