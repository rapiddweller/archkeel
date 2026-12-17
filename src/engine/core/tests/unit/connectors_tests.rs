// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

use super::*;

#[test]
fn ambiguous_executable_and_runtime_choice_have_no_target() {
    let program = "/opt/example";
    let binding = ProcessBinding {
        executable: program.to_owned(),
        part: "worker".to_owned(),
        manifest: "worker/Cargo.toml".to_owned(),
        bin: "worker".to_owned(),
    };
    let mut launch = ProcessLaunch {
        source: None,
        call: EvidenceId::new("call"),
        import: EvidenceId::new("import"),
        executable: Some(program.to_owned()),
    };
    let parts = BTreeMap::new();
    let ambiguous = Connector::process("shell", &launch, &[&binding, &binding], &parts);
    assert!(matches!(
        ambiguous.kind,
        Kind::Process {
            outcome: Outcome::Gap {
                reason: Gap::AmbiguousDeploymentBinding,
            },
            ..
        }
    ));
    let missing = Connector::process("shell", &launch, &[&binding], &parts);
    assert!(matches!(
        missing.kind,
        Kind::Process {
            outcome: Outcome::Gap {
                reason: Gap::UnverifiedEntryPoint
            },
            ..
        }
    ));
    launch.executable = None;
    let dynamic = Connector::process("shell", &launch, &[], &parts);
    assert!(matches!(
        dynamic.kind,
        Kind::Process {
            outcome: Outcome::Window,
            ..
        }
    ));
}
