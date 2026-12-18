// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Admission refuses empty and colliding attribute `definition_id` values on both doors.

use std::io::{Read, Write};

use archkeel_admission::{ingest_reply, ingest_typed};
use archkeel_facts::envelope::Reply;
use flate2::read::GzDecoder;
use flate2::write::ZlibEncoder;
use flate2::Compression;
use serde_json::{json, Value};

const LIMIT: u64 = 1 << 30;

fn golden_reply() -> Result<Value, String> {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../../tests/golden/typescript/h-typescript.json.gz");
    let file = std::fs::File::open(path).map_err(|e| e.to_string())?;
    let mut text = String::new();
    GzDecoder::new(file)
        .read_to_string(&mut text)
        .map_err(|e| e.to_string())?;
    let mut value: Value = serde_json::from_str(&text).map_err(|e| e.to_string())?;
    value["facts"]["adapter"]["version"] = json!("0");
    value["facts"]["adapter"]["code_digest"] = json!("0".repeat(64));
    value["facts"]["runtime"] = json!({
        "name": "rust",
        "version": "1.88.0",
        "required": null,
        "requirement_state": "declared"
    });
    value["facts"]["source"]["git_head"] = json!("a");
    value["facts"]["source"]["dirty"] = json!(false);
    value["facts"]["provider_bindings"] = json!([]);
    value["protocol_version"] = json!("15.0.0");
    value["facts"]["validation"] = serde_json::from_str(include_str!(
        "../../../../tests/golden/typescript/validation.json"
    ))
    .map_err(|e| e.to_string())?;
    value["provider_sources"] = json!([]);
    Ok(value)
}

fn compressed(value: &Value) -> Result<Vec<u8>, String> {
    let mut encoder = ZlibEncoder::new(Vec::new(), Compression::fast());
    encoder
        .write_all(value.to_string().as_bytes())
        .map_err(|e| e.to_string())?;
    encoder.finish().map_err(|e| e.to_string())
}

fn both_doors(value: &Value) -> Result<(), String> {
    let byte_res = ingest_reply(&compressed(value)?, LIMIT).map(|_| ());
    let typed: Reply = serde_json::from_value(value.clone()).map_err(|e| e.to_string())?;
    let typed_res = ingest_typed(typed).map(|_| ());
    assert_eq!(byte_res, typed_res, "the two front doors differ");
    byte_res
}

fn symbols_mut(value: &mut Value) -> Result<&mut Vec<Value>, String> {
    value["facts"]["sections"]
        .as_array_mut()
        .ok_or_else(|| "sections missing".to_owned())?
        .iter_mut()
        .find(|section| section["name"] == "symbols")
        .ok_or_else(|| "symbols section missing".to_owned())?["records"]
        .as_array_mut()
        .ok_or_else(|| "symbol records missing".to_owned())
}

fn set_attribute_inventory(class_record: &mut Value, ids: Vec<Value>) -> Result<(), String> {
    let inventories = class_record["data"]["member_inventories"]
        .as_array_mut()
        .ok_or_else(|| "member_inventories missing".to_owned())?;
    for inventory in inventories {
        if inventory["kind"] == "attribute" {
            inventory["definition_ids"] = Value::Array(ids.clone());
        }
    }
    Ok(())
}

fn push_attribute(class_record: &mut Value, attr: Value) -> Result<(), String> {
    class_record["data"]["attribute_declarations"]
        .as_array_mut()
        .ok_or_else(|| "attribute_declarations missing".to_owned())?
        .push(attr);
    Ok(())
}

#[test]
fn valid_sibling_attributes_on_one_class_and_across_classes_are_admitted() -> Result<(), String> {
    let mut value = golden_reply()?;
    let sample_attr = symbols_mut(&mut value)?[0]["data"]["attribute_declarations"][0].clone();
    {
        let class0 = &mut symbols_mut(&mut value)?[0];
        let mut sibling = sample_attr.clone();
        sibling["name"] = json!("siblingField");
        sibling["definition_id"] = json!("TSATTR-sibling-1");
        push_attribute(class0, sibling)?;
        let existing_id = sample_attr["definition_id"].clone();
        set_attribute_inventory(class0, vec![existing_id, json!("TSATTR-sibling-1")])?;
    }
    {
        let class1 = &mut symbols_mut(&mut value)?[1];
        let mut other_attr = sample_attr;
        other_attr["name"] = json!("otherClassField");
        other_attr["definition_id"] = json!("TSATTR-other-class-1");
        push_attribute(class1, other_attr)?;
        set_attribute_inventory(class1, vec![json!("TSATTR-other-class-1")])?;
    }
    both_doors(&value)
}

#[test]
fn empty_attribute_definition_id_is_refused() -> Result<(), String> {
    let mut value = golden_reply()?;
    {
        let class0 = &mut symbols_mut(&mut value)?[0];
        class0["data"]["attribute_declarations"][0]["definition_id"] = json!("");
        set_attribute_inventory(class0, vec![json!("")])?;
    }
    let Err(err) = both_doors(&value) else {
        return Err("empty attribute definition_id must fail".to_owned());
    };
    assert!(err.contains("empty attribute definition id"), "{err}");

    let mut without_inventories = golden_reply()?;
    {
        let class0 = &mut symbols_mut(&mut without_inventories)?[0];
        class0["data"]["attribute_declarations"][0]["definition_id"] = json!("");
        class0["data"]["member_inventories"] = json!([]);
    }
    let Err(err) = both_doors(&without_inventories) else {
        return Err("empty attribute definition_id without inventories must fail".to_owned());
    };
    assert!(err.contains("empty attribute definition id"), "{err}");
    Ok(())
}

#[test]
fn attribute_definition_id_colliding_with_record_or_file_id_is_refused() -> Result<(), String> {
    // 1. Collides with its own owning class id.
    let mut own_class = golden_reply()?;
    let class0_id = symbols_mut(&mut own_class)?[0]["id"].clone();
    {
        let class0 = &mut symbols_mut(&mut own_class)?[0];
        class0["data"]["attribute_declarations"][0]["definition_id"] = class0_id.clone();
        set_attribute_inventory(class0, vec![class0_id])?;
    }
    let Err(err) = both_doors(&own_class) else {
        return Err("attr id == own class id must fail".to_owned());
    };
    assert!(err.contains("collides with source record id"), "{err}");

    // 2. Collides with a later function record id in the same section.
    let mut later_fn = golden_reply()?;
    let fn_id = symbols_mut(&mut later_fn)?[3]["id"].clone();
    {
        let class0 = &mut symbols_mut(&mut later_fn)?[0];
        class0["data"]["attribute_declarations"][0]["definition_id"] = fn_id.clone();
        set_attribute_inventory(class0, vec![fn_id])?;
    }
    let Err(err) = both_doors(&later_fn) else {
        return Err("attr id == later function id must fail".to_owned());
    };
    assert!(err.contains("collides with source record id"), "{err}");

    // 3. Attribute on a later class collides with an earlier class record id.
    let mut earlier_class = golden_reply()?;
    let sample_attr =
        symbols_mut(&mut earlier_class)?[0]["data"]["attribute_declarations"][0].clone();
    let earlier_id = symbols_mut(&mut earlier_class)?[0]["id"].clone();
    {
        let class1 = &mut symbols_mut(&mut earlier_class)?[1];
        let mut attr = sample_attr;
        attr["definition_id"] = earlier_id.clone();
        push_attribute(class1, attr)?;
        set_attribute_inventory(class1, vec![earlier_id])?;
    }
    let Err(err) = both_doors(&earlier_class) else {
        return Err("attr id == earlier class id must fail".to_owned());
    };
    assert!(err.contains("collides with source record id"), "{err}");

    // 4. Collides with a file id.
    let mut file_collision = golden_reply()?;
    let file_id = file_collision["facts"]["files"][0]["id"].clone();
    {
        let class0 = &mut symbols_mut(&mut file_collision)?[0];
        class0["data"]["attribute_declarations"][0]["definition_id"] = file_id.clone();
        set_attribute_inventory(class0, vec![file_id])?;
    }
    let Err(err) = both_doors(&file_collision) else {
        return Err("attr id == file id must fail".to_owned());
    };
    assert!(
        err.contains("file and attribute definition ids collide"),
        "{err}"
    );
    Ok(())
}

#[test]
fn duplicate_attribute_definition_ids_within_or_across_classes_are_refused() -> Result<(), String> {
    // 1. Two attributes on the same class sharing one definition_id.
    let mut same_class = golden_reply()?;
    let sample_attr = symbols_mut(&mut same_class)?[0]["data"]["attribute_declarations"][0].clone();
    let shared_id = sample_attr["definition_id"].clone();
    {
        let class0 = &mut symbols_mut(&mut same_class)?[0];
        let mut dup = sample_attr.clone();
        dup["name"] = json!("duplicateField");
        push_attribute(class0, dup)?;
        set_attribute_inventory(class0, vec![shared_id.clone()])?;
    }
    let Err(err) = both_doors(&same_class) else {
        return Err("duplicate attr id on one class must fail".to_owned());
    };
    assert!(err.contains("duplicate attribute definition id"), "{err}");

    // 2. Two attributes on different classes sharing one definition_id.
    let mut across_classes = golden_reply()?;
    {
        let class1 = &mut symbols_mut(&mut across_classes)?[1];
        let mut dup = sample_attr;
        dup["name"] = json!("crossClassDup");
        push_attribute(class1, dup)?;
        set_attribute_inventory(class1, vec![shared_id])?;
    }
    let Err(err) = both_doors(&across_classes) else {
        return Err("duplicate attr id across classes must fail".to_owned());
    };
    assert!(err.contains("duplicate attribute definition id"), "{err}");
    Ok(())
}

fn attribute_symbol_record(
    id: &str,
    owner_id: Option<&str>,
    module: &str,
    qualified_name: &str,
    evidence_ids: Vec<Value>,
) -> Value {
    json!({
        "id": id,
        "evidence_class": "FACT",
        "area": "source",
        "kind": "attribute",
        "title": format!("{qualified_name} declaration"),
        "subjects": [qualified_name],
        "evidence_ids": evidence_ids,
        "fact_ids": [],
        "rule_ids": [],
        "provenance": [],
        "data": {
            "annotation": null,
            "lexical_parent_id": owner_id,
            "module": module,
            "name": qualified_name.rsplit('.').next().unwrap_or(qualified_name),
            "package": "demo.src",
            "parent": qualified_name.rsplit_once('.').map(|(p, _)| p),
            "qualified_name": qualified_name,
            "source_binding_unique": true,
            "visibility_detail": {
                "basis": "declared",
                "kind": "public",
                "spelling": "export"
            }
        }
    })
}

#[test]
fn linked_attribute_record_needs_matching_lexical_parent_id() -> Result<(), String> {
    // 1. Valid linked SymbolFact::Attribute with matching lexical_parent_id (before and after class).
    for insert_at_front in [true, false] {
        let mut value = golden_reply()?;
        let class0 = symbols_mut(&mut value)?[0].clone();
        let owner_id = class0["id"]
            .as_str()
            .ok_or_else(|| "class0 id".to_owned())?
            .to_owned();
        let module = class0["data"]["module"]
            .as_str()
            .ok_or_else(|| "class0 module".to_owned())?
            .to_owned();
        let class_qname = class0["data"]["qualified_name"]
            .as_str()
            .ok_or_else(|| "class0 qname".to_owned())?
            .to_owned();
        let attr = &class0["data"]["attribute_declarations"][0];
        let attr_id = attr["definition_id"]
            .as_str()
            .ok_or_else(|| "attr id".to_owned())?
            .to_owned();
        let attr_name = attr["name"]
            .as_str()
            .ok_or_else(|| "attr name".to_owned())?
            .to_owned();
        let evidence_ids = attr["evidence_ids"]
            .as_array()
            .ok_or_else(|| "attr evidence".to_owned())?
            .clone();
        let attr_record = attribute_symbol_record(
            &attr_id,
            Some(&owner_id),
            &module,
            &format!("{class_qname}.{attr_name}"),
            evidence_ids,
        );
        let syms = symbols_mut(&mut value)?;
        if insert_at_front {
            syms.insert(0, attr_record);
        } else {
            syms.push(attr_record);
        }
        both_doors(&value)?;
    }

    // 2. SymbolFact::Attribute with missing or mismatched lexical_parent_id collides.
    for bad_parent in [None, Some("TSDEF-50660e0be335d25b")] {
        for insert_at_front in [true, false] {
            let mut value = golden_reply()?;
            let class0 = symbols_mut(&mut value)?[0].clone();
            let module = class0["data"]["module"]
                .as_str()
                .ok_or_else(|| "class0 module".to_owned())?
                .to_owned();
            let class_qname = class0["data"]["qualified_name"]
                .as_str()
                .ok_or_else(|| "class0 qname".to_owned())?
                .to_owned();
            let attr = &class0["data"]["attribute_declarations"][0];
            let attr_id = attr["definition_id"]
                .as_str()
                .ok_or_else(|| "attr id".to_owned())?
                .to_owned();
            let attr_name = attr["name"]
                .as_str()
                .ok_or_else(|| "attr name".to_owned())?
                .to_owned();
            let evidence_ids = attr["evidence_ids"]
                .as_array()
                .ok_or_else(|| "attr evidence".to_owned())?
                .clone();
            let attr_record = attribute_symbol_record(
                &attr_id,
                bad_parent,
                &module,
                &format!("{class_qname}.{attr_name}"),
                evidence_ids,
            );
            let syms = symbols_mut(&mut value)?;
            if insert_at_front {
                syms.insert(0, attr_record);
            } else {
                syms.push(attr_record);
            }
            let Err(err) = both_doors(&value) else {
                return Err("mismatched attribute record parent must fail".to_owned());
            };
            assert!(err.contains("collides with source record id"), "{err}");
        }
    }
    Ok(())
}
