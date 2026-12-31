// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

use archkeel_contract::testing::{node, tree};
use archkeel_facts::data::{CallableData, ClassData, Declared, ValueData};
use archkeel_facts::envelope::{Profile, Reply};
use archkeel_facts::ids::{EvidenceId, FactId, ModuleName, PackageName};
use archkeel_facts::nested::{AttributeDeclaration, MemberInventory, Parameter, VisibilityDetail};
use archkeel_facts::nullable::Nullable;
use archkeel_facts::sections::Section;
use archkeel_facts::type_shape::TypeShape;
use archkeel_facts::vocab::{
    Area, ClassKind, EvidenceClass, InventoryStatus, MemberKind, MethodKind, SymbolCategory,
};
use archkeel_facts::{Record, SymbolFact};
use archkeel_model::{Graph, Model, Need, Needs, Producer, Settings, TrojanHorses};
use serde_json::{json, Value};

use crate::evidence_scope_tests::{base_reply, CONTRACT_PATH};
use crate::rule_kind_tests::rule;
use crate::tree_tests::verdict;
use crate::window_approval::WindowApprovals;

pub(super) fn ts_eval(
    provider_json: Value,
    build_symbols: impl FnOnce(&mut Vec<Record<SymbolFact>>),
) -> Vec<crate::Outcome> {
    let mut root = node("sys");
    root["rules"] = json!([rule("SIG", "signature_conformity", json!({}))]);
    let root_bytes = root.to_string().into_bytes();
    let built = tree(&[("", root), ("src", provider_json)]).expect("tree");
    let files = [("FILE-api", "src/api.ts", "shop.src.api_x2e_ts", "shop")];
    let mut reply: Reply = base_reply(Profile::TypeScript, "src", &files);
    let mut symbols = Vec::new();
    build_symbols(&mut symbols);
    if let Some(Section::Symbols(list)) = reply
        .facts
        .sections
        .iter_mut()
        .find(|s| matches!(s, Section::Symbols(_)))
    {
        *list = symbols;
    } else {
        reply.facts.sections.push(Section::Symbols(symbols));
    }
    let ingested = archkeel_admission::ingest_typed(reply).expect("ts reply ingests");
    let settings = Settings::new(
        "shop".to_owned(),
        Some(Profile::TypeScript.analysis_capabilities()),
        Vec::new(),
    )
    .with_roots(vec!["src".to_owned()])
    .with_producer(Producer::Trusted)
    .with_contract_source(CONTRACT_PATH, &root_bytes);
    let graph = Graph::derive_for(
        &ingested,
        settings,
        &Needs::from_reasons([Need::SignatureConformity]),
        TrojanHorses::default(),
    )
    .expect("graph");
    let model = Model::of_directories(built.comparison(), graph, None)
        .map_err(|r| r.1)
        .expect("model");
    let scope = crate::proof::Scope::of(&model);
    crate::evaluate_scanned(&model, None, None, &WindowApprovals::default(), &scope)
}

fn vis(kind: &str, spelling: &str) -> VisibilityDetail {
    VisibilityDetail {
        basis: if kind == "public" {
            "declared"
        } else {
            "language"
        }
        .to_owned(),
        kind: kind.to_owned(),
        spelling: spelling.to_owned(),
    }
}

pub(super) fn header(name: &str, qualified: &str) -> Declared {
    Declared {
        module: ModuleName::new("shop.src.api_x2e_ts"),
        package: PackageName::new("shop"),
        name: name.to_owned(),
        qualified_name: qualified.to_owned(),
        parent: None,
        lexical_parent_id: None,
        unique: true,
        visibility: vis("public", "export"),
    }
}

/// The tree that the collector publishes for each written form that these tests use.
fn shape_of(text: &str) -> TypeShape {
    use super::tests::{array, bound, nothing, prim, union, unproven, user};
    match text {
        "string" => prim("string"),
        "number" => prim("number"),
        "void" => prim("void"),
        "User" | "Props" => user(text),
        "JSX.Element" => bound(text, "Element"),
        "User | null" => union(vec![user("User"), nothing()]),
        "Promise<void>" => prim("void"),
        "Promise<string[]>" => array(prim("string")),
        "Promise<number[]>" => array(prim("number")),
        // A form without a fixture is not mapped: its test then reports UNKNOWN.
        other => unproven(other),
    }
}

pub(super) fn params_of(items: &[(&str, Option<&str>)]) -> Vec<Parameter> {
    items
        .iter()
        .map(|&(name, annotation)| Parameter {
            name: name.to_owned(),
            kind: "positional".to_owned(),
            annotation: annotation.map(str::to_owned),
            annotation_evidence_id: None,
            position_evidence_id: None,
            default: None,
            default_known: true,
            omittable: Some(false),
            shape: annotation.map(shape_of),
        })
        .collect()
}

pub(super) fn sym_rec(id: &str, qualified: String, data: SymbolFact) -> Record<SymbolFact> {
    Record {
        id: FactId::new(id),
        evidence_class: EvidenceClass::Fact,
        area: Area::Source,
        title: qualified.clone(),
        subjects: vec![qualified],
        evidence_ids: vec![EvidenceId::new("EVD-FILE-api")],
        fact_ids: Vec::new(),
        data,
    }
}

pub(super) fn fn_rec(
    id: &str,
    name: &str,
    is_async: bool,
    params: &[(&str, Option<&str>)],
    returns: Option<&str>,
) -> Record<SymbolFact> {
    let qualified = format!("shop.src.api_x2e_ts.{name}");
    let mut data = CallableData::declared(header(name, &qualified), None);
    data.is_async = is_async.then_some(true);
    data.signature_complete = Some(true);
    data.parameters = params_of(params);
    data.returns = returns.map(str::to_owned);
    data.returns_shape = returns.map(shape_of);
    sym_rec(id, qualified, SymbolFact::Function(data))
}

pub(super) fn method_rec(
    id: &str,
    owner: &str,
    name: &str,
    kind: MethodKind,
    is_async: bool,
    params: &[(&str, Option<&str>)],
    returns: Option<&str>,
) -> Record<SymbolFact> {
    let owner = format!("shop.src.api_x2e_ts.{owner}");
    let qualified = format!("{owner}.{name}");
    let method = Declared {
        parent: Some(owner),
        ..header(name, &qualified)
    };
    let mut data = CallableData::declared(method, Some(kind));
    data.is_async = is_async.then_some(true);
    if matches!(kind, MethodKind::Instance | MethodKind::Constructor) {
        data.receiver_parameter = if matches!(params.first(), Some(("this", _))) {
            Nullable::Value("this".to_owned())
        } else {
            Nullable::Null
        };
    }
    data.signature_complete = Some(true);
    data.parameters = params_of(params);
    data.returns = returns.map(str::to_owned);
    data.returns_shape = returns.map(shape_of);
    sym_rec(id, qualified, SymbolFact::Method(data))
}

pub(super) fn attr(
    id: &str,
    name: &str,
    kind: &str,
    annotation: Option<&str>,
) -> AttributeDeclaration {
    AttributeDeclaration {
        annotation: annotation.map(str::to_owned),
        shape: annotation.map(shape_of),
        constant: Nullable::Absent,
        decorator_evidence_ids: None,
        decorators: None,
        definition_id: FactId::new(id),
        evidence_ids: vec![EvidenceId::new("EVD-FILE-api")],
        inferred_builtin_type: None,
        literal_value: None,
        name: name.to_owned(),
        is_static: None,
        visibility: vis(kind, name),
    }
}

pub(super) fn class_rec(
    id: &str,
    name: &str,
    kind: ClassKind,
    attrs: Vec<AttributeDeclaration>,
    enum_members: Option<Vec<String>>,
    attr_status: InventoryStatus,
) -> Record<SymbolFact> {
    let qualified = format!("shop.src.api_x2e_ts.{name}");
    let mut data = ClassData::declared(header(name, &qualified), kind);
    let ids: Vec<FactId> = attrs.iter().map(|a| a.definition_id.clone()).collect();
    data.member_inventories = vec![
        MemberInventory {
            definition_ids: ids,
            kind: MemberKind::Attribute,
            reason: (attr_status == InventoryStatus::Partial)
                .then(|| "Index signatures declare dynamic keys".to_owned()),
            listed: None,
            schema_version: "1.0.0".to_owned(),
            status: attr_status,
        },
        MemberInventory {
            definition_ids: Vec::new(),
            kind: MemberKind::Method,
            reason: None,
            listed: None,
            schema_version: "1.0.0".to_owned(),
            status: InventoryStatus::Complete,
        },
    ];
    data.attribute_declarations = attrs;
    if enum_members.is_some() {
        for field in &mut data.attribute_declarations {
            field.shape = Some(TypeShape::Nothing {});
        }
    }
    data.enum_members = enum_members;
    sym_rec(id, qualified, SymbolFact::Class(data))
}

fn const_rec(id: &str, name: &str, annotation: Option<&str>) -> Record<SymbolFact> {
    let qualified = format!("shop.src.api_x2e_ts.{name}");
    let mut data = ValueData::declared(
        header(name, &qualified),
        Some(SymbolCategory::Constant),
        None,
    );
    if let Some(ann) = annotation {
        data.annotation = Nullable::Value(ann.to_owned());
        data.annotation_shape = Some(shape_of(ann));
    }
    sym_rec(id, qualified, SymbolFact::Constant(data))
}

fn push_user_methods(s: &mut Vec<Record<SymbolFact>>, explicit_this: bool) {
    let run_params: &[(&str, Option<&str>)] = if explicit_this {
        &[("this", Some("User")), ("input", Some("string"))]
    } else {
        &[("input", Some("string"))]
    };
    s.push(method_rec(
        "M1",
        "User",
        "find",
        MethodKind::Instance,
        false,
        &[("query", Some("string"))],
        Some("User | null"),
    ));
    s.push(method_rec(
        "M2",
        "User",
        "run",
        MethodKind::Instance,
        true,
        run_params,
        Some("Promise<void>"),
    ));
    s.push(method_rec(
        "M3",
        "User",
        "create",
        MethodKind::Static,
        false,
        &[("id", Some("string"))],
        Some("User"),
    ));
}

#[test]
fn ts_functions_async_and_react_components_pass_fail_and_unknown() {
    let mut provider = node("provider");
    provider["types"] = json!([
        {"kind": "opaque", "name": "Props"},
        {"kind": "opaque", "name": "Element"}
    ]);
    provider["provides"] = json!([{
        "id": "api",
        "operations": [
            {"name": "greet", "binding": "shop.src.api_x2e_ts:greet", "signature": {"parameters": [{"name": "name", "type": "text"}], "returns": "text"}},
            {"name": "fetchItems", "binding": "shop.src.api_x2e_ts:fetchItems", "async": true, "signature": {"parameters": [{"name": "limit", "type": "number"}], "returns": {"list": "text"}}},
            {"name": "Button", "binding": "shop.src.api_x2e_ts:Button", "signature": {"parameters": [{"name": "props", "type": "Props"}], "returns": "Element"}}
        ]
    }]);

    let run = |fetch_ret: &str, btn_ann: Option<&str>, btn_ret: Option<&str>| {
        ts_eval(provider.clone(), |s| {
            s.push(fn_rec(
                "F1",
                "greet",
                false,
                &[("name", Some("string"))],
                Some("string"),
            ));
            s.push(fn_rec(
                "F2",
                "fetchItems",
                true,
                &[("limit", Some("number"))],
                Some(fetch_ret),
            ));
            s.push(fn_rec(
                "F3",
                "Button",
                false,
                &[("props", btn_ann)],
                btn_ret,
            ));
        })
    };
    assert_eq!(
        verdict(
            &run("Promise<string[]>", Some("Props"), Some("JSX.Element")),
            "SIG"
        )
        .0,
        "PASS"
    );
    assert_eq!(
        verdict(
            &run("Promise<number[]>", Some("Props"), Some("string")),
            "SIG"
        )
        .0,
        "FAIL"
    );
    assert_eq!(
        verdict(&run("Promise<string[]>", None, None), "SIG").0,
        "UNKNOWN"
    );
}

#[test]
fn ts_interfaces_enums_constants_and_class_methods_pass_fail_and_unknown() {
    let mut provider = node("provider");
    provider["types"] = json!([
        {
            "kind": "record",
            "name": "User",
            "binding": "shop.src.api_x2e_ts:User",
            "fields": [{"name": "id", "type": "text"}],
            "methods": [
                {"name": "find", "binding": "shop.src.api_x2e_ts.User:find", "signature": {"parameters": [{"name": "query", "type": "text"}], "returns": {"optional": "User"}}},
                {"name": "run", "binding": "shop.src.api_x2e_ts.User:run", "async": true, "signature": {"parameters": [{"name": "input", "type": "text"}], "returns": "unit"}},
                {"name": "create", "binding": "shop.src.api_x2e_ts.User:create", "signature": {"parameters": [{"name": "id", "type": "text"}], "returns": "User"}}
            ]
        },
        {"kind": "enumeration", "name": "Role", "binding": "shop.src.api_x2e_ts:Role", "values": ["Admin", "Guest"]}
    ]);
    provider["constants"] = json!([{"name": "API_VERSION", "binding": "shop.src.api_x2e_ts:API_VERSION", "type": "text"}]);

    let pass = ts_eval(provider.clone(), |s| {
        s.push(class_rec(
            "T1",
            "User",
            ClassKind::Protocol,
            vec![attr("A1", "id", "public", Some("string"))],
            None,
            InventoryStatus::Complete,
        ));
        push_user_methods(s, true);
        s.push(class_rec(
            "T2",
            "Role",
            ClassKind::Enum,
            vec![
                attr("E1", "Admin", "public", None),
                attr("E2", "Guest", "public", None),
            ],
            Some(vec!["Admin".into(), "Guest".into()]),
            InventoryStatus::Complete,
        ));
        s.push(const_rec("C1", "API_VERSION", Some("string")));
    });
    assert_eq!(verdict(&pass, "SIG").0, "PASS");

    let fail = ts_eval(provider.clone(), |s| {
        s.push(class_rec(
            "T1",
            "User",
            ClassKind::Protocol,
            vec![attr("A1", "id", "public", Some("number"))],
            None,
            InventoryStatus::Complete,
        ));
        push_user_methods(s, false);
        s.push(class_rec(
            "T2",
            "Role",
            ClassKind::Enum,
            vec![attr("E1", "Admin", "public", None)],
            Some(vec!["Admin".into()]),
            InventoryStatus::Complete,
        ));
        s.push(const_rec("C1", "API_VERSION", Some("number")));
    });
    assert_eq!(verdict(&fail, "SIG").0, "FAIL");

    let unknown = ts_eval(provider, |s| {
        s.push(class_rec(
            "T1",
            "User",
            ClassKind::Protocol,
            vec![attr("A1", "id", "public", Some("string"))],
            None,
            InventoryStatus::Partial,
        ));
        push_user_methods(s, false);
        s.push(class_rec(
            "T2",
            "Role",
            ClassKind::Enum,
            vec![
                attr("E1", "Admin", "public", None),
                attr("E2", "Guest", "public", None),
            ],
            Some(vec!["Admin".into(), "Guest".into()]),
            InventoryStatus::Complete,
        ));
        s.push(const_rec("C1", "API_VERSION", None));
    });
    assert_eq!(verdict(&unknown, "SIG").0, "UNKNOWN");
}

#[test]
fn ts_parameter_and_return_reject_numeric_for_integer() {
    let make = |param_contract: &str, ret_contract: &str| {
        let mut provider = node("provider");
        provider["provides"] = json!([{
            "id": "api",
            "operations": [{
                "name": "scale",
                "binding": "shop.src.api_x2e_ts:scale",
                "signature": {
                    "parameters": [{"name": "n", "type": param_contract}],
                    "returns": ret_contract
                }
            }]
        }]);
        ts_eval(provider, |s| {
            s.push(fn_rec(
                "F1",
                "scale",
                false,
                &[("n", Some("number"))],
                Some("number"),
            ));
        })
    };
    assert_eq!(verdict(&make("integer", "number"), "SIG").0, "FAIL");
    assert_eq!(verdict(&make("number", "integer"), "SIG").0, "FAIL");
    assert_eq!(verdict(&make("number", "number"), "SIG").0, "PASS");
}
