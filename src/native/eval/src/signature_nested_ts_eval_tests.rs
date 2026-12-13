// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

// Counter-examples of issue #2655: a function nested in `outer()` is not the module-level `ping`.

use archkeel_contract::testing::node;
use archkeel_facts::data::CallableData;
use archkeel_facts::ids::FactId;
use archkeel_facts::{Record, SymbolFact};
use serde_json::json;

use super::eval_tests::{fn_rec, header, params_of, sym_rec, ts_eval};
use crate::tree_tests::verdict;

const MODULE: &str = "shop.src.api_x2e_ts";

fn provider() -> serde_json::Value {
    let mut provider = node("provider");
    provider["provides"] = json!([{
        "id": "api",
        "operations": [{
            "name": "ping",
            "binding": "shop.src.api_x2e_ts:ping",
            "signature": {"parameters": [{"name": "x", "type": "text"}], "returns": "text"}
        }]
    }]);
    provider
}

fn nested_ping(id: &str, owner: &str, param: &str) -> Record<SymbolFact> {
    let qualified = format!("{MODULE}.outer.ping");
    let mut header = header("ping", &qualified);
    header.parent = Some(format!("{MODULE}.outer"));
    header.lexical_parent_id = Some(FactId::new(owner));
    let mut data = CallableData::declared(header, None);
    data.signature_complete = Some(true);
    data.parameters = params_of(&[("x", Some(param))]);
    data.returns = Some(param.to_owned());
    sym_rec(id, qualified, SymbolFact::Function(data))
}

#[test]
fn a_nested_function_does_not_satisfy_the_module_binding() {
    let outcomes = ts_eval(provider(), |symbols| {
        symbols.push(fn_rec("F0", "outer", false, &[], Some("void")));
        symbols.push(nested_ping("F1", "F0", "string"));
    });
    // Counter-example: the nested `ping` has the exact signature, and the module has no `ping`.
    assert_ne!(verdict(&outcomes, "SIG").0, "PASS");
}

#[test]
fn a_nested_function_does_not_make_the_module_function_ambiguous() {
    let outcomes = ts_eval(provider(), |symbols| {
        symbols.push(fn_rec("F0", "outer", false, &[], Some("void")));
        symbols.push(fn_rec(
            "F2",
            "ping",
            false,
            &[("x", Some("string"))],
            Some("string"),
        ));
        symbols.push(nested_ping("F1", "F0", "number"));
    });
    assert_eq!(verdict(&outcomes, "SIG").0, "PASS");
}
