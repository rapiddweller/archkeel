// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! What an import states about other names of its target (#3088).

use archkeel_facts::data::ImportData;
use archkeel_facts::envelope::{Profile, Target};
use archkeel_facts::ids::{FactId, ModuleName};

use super::{AnalysisCapabilities, Naming, Resolved};
use crate::edges::tests::unresolved;

fn analysis(profile: Profile) -> AnalysisCapabilities {
    let (mut reply, ..) = unresolved().expect("the golden reply");
    reply.facts.profile = profile;
    reply.facts.analysis_capabilities()
}

/// A declared load states one name, so the other written forms of a Node built-in are absent. An
/// empty list says "no other name" and gives a rule on `node:events` a false PASS.
#[test]
fn a_declared_load_does_not_state_that_there_is_no_other_name() {
    let names = |resolved: Resolved, profile: Profile| {
        Naming::declared(&resolved, analysis(profile)).builtin
    };
    let events = || Resolved::External("events".to_owned());
    assert_eq!(names(events(), Profile::TypeScript), None);
    assert_eq!(names(Resolved::Builtin, Profile::TypeScript), None);
    // Controls: a file of the project, and a language with one written form.
    assert_eq!(
        names(Resolved::Local, Profile::TypeScript),
        Some(Vec::new())
    );
    assert_eq!(names(events(), Profile::Python), Some(Vec::new()));
}

/// The module above the target that the source gets, with and without the stated module.
#[test]
fn a_whole_module_import_gives_the_module_that_the_producer_states() {
    let bound = |target: &str, symbol: Option<&str>, binding: &str, stated: Option<&str>| {
        let data = ImportData {
            target_module: ModuleName::new(target),
            symbol: symbol.map(str::to_owned),
            binding: Some(binding.to_owned()),
            bound_module: stated.map(ModuleName::new),
            ..ImportData::statement()
        };
        let target = Target::Builtin {
            import_id: FactId::new("IMP"),
            name: target.to_owned(),
        };
        let python = analysis(Profile::Python);
        Naming::of(&data, Some(&target), python).bound
    };
    let os = || Some("os".to_owned());
    assert_eq!(bound("os.path", None, "os", Some("os")), os());
    // Q20: a reply that lost the statement never says less.
    assert_eq!(bound("os.path", None, "os", None), os());
    assert_eq!(bound("os.path", None, "os", Some("os.path")), None);
    assert_eq!(bound("os.path", None, "q", Some("os.path")), None);
    assert_eq!(bound("os.path", Some("join"), "os", None), None);
    assert_eq!(bound("os", None, "os", Some("os")), None);
    assert_eq!(bound("osx.path", None, "os", Some("os")), None);
}
