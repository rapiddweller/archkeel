// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

use super::written_uses_tests::{evaluate_reply, order_reply};
use super::*;

fn order_field(reply: &mut Reply) -> Option<&mut AttributeDeclaration> {
    let Section::Symbols(symbols) = reply
        .facts
        .sections
        .iter_mut()
        .find(|s| matches!(s, Section::Symbols(_)))?
    else {
        return None;
    };
    let SymbolFact::Class(order) = &mut symbols.first_mut()?.data else {
        return None;
    };
    order.attribute_declarations.first_mut()
}

#[test]
fn an_exact_operation_does_not_grant_the_interfaces_projection() {
    let out = evaluate_provider(
        Profile::Python,
        json!([{"component":"provider","rationale":"Ping.","through":["api.ping"]}]),
        true,
        |provider| {
            provider["types"][0] = json!({"kind":"record","name":"Order","binding":"app.provider:Order","projection":[]});
            provider["provides"].as_array_mut().unwrap().truncate(1);
            provider["provides"][0]["uses"] = json!([{"type":"Order","projection":true}]);
        },
        |reply| {
            push_python_provider_symbols(reply);
            push_ref_edge(
                reply,
                "REF-new",
                Some("app.provider.Order.total"),
                Status::Resolved,
            );
        },
    );
    assert_eq!(verdict(&out, "REQ").0, "FAIL");
}

#[test]
fn projection_on_symbol_sites_requires_a_public_field_of_the_granted_owner() {
    let projected = json!({"type":"Order","projection":true});
    for (grant, visibility, target, expected) in [
        (projected.clone(), "public", "Order.total", "PASS"),
        (projected.clone(), "private", "Order.total", "FAIL"),
        (projected.clone(), "unknown", "Order.total", "UNKNOWN"),
        (projected.clone(), "public", "Token.raw", "FAIL"),
        (
            json!({"type":"Order","members":[]}),
            "public",
            "Order.total",
            "FAIL",
        ),
        (
            json!({"type":"Order","members":["total"]}),
            "public",
            "Order.total",
            "FAIL",
        ),
    ] {
        let out = evaluate_provider(
            Profile::Python,
            json!([{"component":"provider","rationale":"Use orders.","through":[],"uses":[grant]}]),
            true,
            |p| {
                p["types"][0] = json!({"kind":"record","name":"Order","binding":"app.provider:Order",
                    "projection":["Token"],"methods":[{"name":"total"}]});
                p["provides"][1]["uses"] = json!([projected]);
            },
            |reply| {
                push_python_provider_symbols(reply);
                order_field(reply).expect("Order.total").visibility = vis(visibility, "total");
                push_ref_edge(
                    reply,
                    "REF-new",
                    Some(&format!("app.provider.{target}")),
                    Status::Resolved,
                );
            },
        );
        assert_eq!(
            verdict(&out, "REQ").0,
            expected,
            "{visibility} {target} {grant}"
        );
        if expected == "PASS" {
            assert!(out.iter().flat_map(|r| r.access_decisions()).any(|row| row
                .fact_id
                .as_deref()
                == Some("REF-new")
                && row.granted_operation.as_deref() == Some("app.provider:Order")
                && row.observed_binding.as_deref() == Some("app.provider:Order.total")));
        }
    }
}

#[derive(Debug, Clone, Copy)]
enum SiteProof {
    Field(Option<bool>),
    Method,
    Ambiguous,
    OtherOwner,
    Nested,
    IndependentFailure,
}

fn projection_provider() -> Value {
    let mut provider = node("provider");
    provider["types"] = json!([
        {"kind":"record","name":"Order","binding":"native.provider:Order",
         "projection":["Child"],"methods":[{"name":"added"}]},
        {"kind":"record","name":"Child","binding":"native.provider:Child","projection":[]},
        {"kind":"record","name":"Other","binding":"native.provider:Other","projection":[]}
    ]);
    provider
}

#[test]
fn projection_on_written_sites_never_grants_a_method_or_nested_field() -> Result<(), &'static str> {
    use SiteProof::*;
    let projection = json!({"uses":[{"type":"Order","projection":true}]});
    for (proof, rights, expected) in [
        (Field(Some(true)), projection.clone(), "PASS"),
        (Field(Some(false)), projection.clone(), "FAIL"),
        (Field(None), projection.clone(), "UNKNOWN"),
        (Method, projection.clone(), "FAIL"),
        (
            Method,
            json!({"uses":[{"type":"Order","projection":true,"members":["added"]}]}),
            "PASS",
        ),
        (Ambiguous, projection.clone(), "UNKNOWN"),
        (OtherOwner, projection.clone(), "FAIL"),
        (Nested, projection.clone(), "FAIL"),
        (IndependentFailure, projection, "FAIL"),
        (Field(Some(true)), json!({"types":["Order"]}), "FAIL"),
        (
            Field(Some(true)),
            json!({"uses":[{"type":"Order","members":[]}]}),
            "FAIL",
        ),
    ] {
        let mut root = node("sys");
        root["contract_mode"] = json!("static_structure");
        root["rules"] = json!([rule("REQ", "complete_requires", json!({}))]);
        let mut consumer = node("consumer");
        let mut grant = rights;
        grant["component"] = json!("provider");
        grant["through"] = json!([]);
        grant["rationale"] = json!("Use orders.");
        consumer["requires"] = json!([grant]);
        let mut reply = order_reply("EVD-entry", true);
        let cfg = &mut reply.facts.written_sites.as_mut().unwrap().configurations[0];
        cfg.sites.truncate(1);
        let Use::Operation {
            name,
            member,
            field,
            field_public,
            ..
        } = &mut cfg.sites[0].used
        else {
            return Err("expected the Order operation site");
        };
        *member = Some("added".into());
        *field = !matches!(proof, Method);
        *field_public = match proof {
            Field(value) => value,
            Method | IndependentFailure => None,
            _ => Some(true),
        };
        match proof {
            Nested | OtherOwner => {
                *name = if matches!(proof, Nested) {
                    "Child"
                } else {
                    "Other"
                }
                .into();
                cfg.bindings[0].name.clone_from(name);
            }
            Ambiguous => {
                let mut other = cfg.bindings[0].clone();
                other.name = "Other".into();
                cfg.bindings.push(other);
            }
            IndependentFailure => {
                let mut private = cfg.sites[0].clone();
                if let Use::Operation { field_public, .. } = &mut private.used {
                    *field_public = Some(false);
                }
                private.evidence = "EVD-entry".into();
                cfg.sites.push(private);
            }
            _ => {}
        }
        let out = evaluate_reply(root, projection_provider(), consumer, reply);
        assert_eq!(verdict(&out, "REQ").0, expected, "{proof:?} {grant}");
        if matches!(proof, Field(None)) {
            assert!(out.iter().flat_map(|r| r.access_decisions()).any(|row| row
                .reason
                .as_deref()
                .is_some_and(|reason| reason.contains("field visibility"))
                && row.granted_operation.is_none()));
        }
        if expected == "PASS" {
            assert!(out.iter().flat_map(|r| r.access_decisions()).any(|row| row
                .observed_binding
                .as_deref()
                == Some("native.provider:uses:Order.added")
                && row.evidence == ["EVD-field"]));
        }
    }
    Ok(())
}
