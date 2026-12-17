// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

use super::{form, TrojanHorseForm, DYNAMIC};
use crate::survey::hazards::IMPORT_SYSTEM;

#[test]
fn each_admitted_trojan_horse_has_its_form_and_no_other_site_has_one() {
    let admitted = [
        ("eval", TrojanHorseForm::Eval),
        ("exec", TrojanHorseForm::Exec),
        ("compile", TrojanHorseForm::Compile),
        ("__import__", TrojanHorseForm::DunderImport),
        ("import_module", TrojanHorseForm::Loader),
        ("importlib.import_module", TrojanHorseForm::Loader),
        ("pickle.loads", TrojanHorseForm::Unpickle),
        ("dill.Unpickler", TrojanHorseForm::Unpickle),
    ];
    for (detail, expected) in admitted {
        assert_eq!(form(DYNAMIC, detail), Some(expected), "{detail}");
    }
    let refused = [
        "pickle",
        "pickle.dumps",
        "pickle.Pickler",
        "dill",
        "importlib",
        "__builtins__",
        "globals",
        "code",
        "pkgutil.walk_packages",
        "types.FunctionType",
    ];
    for detail in refused {
        assert_eq!(form(DYNAMIC, detail), None, "{detail}");
    }
    assert_eq!(form(IMPORT_SYSTEM, "eval"), None);
}
