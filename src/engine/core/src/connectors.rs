// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Join linked process and HTTP observations under declared deployment bindings.

use std::collections::BTreeMap;

use archkeel_admission::Ingested;
use archkeel_collect::Scanned;
use archkeel_facts::data::entry_points::{EntryBasis, EntryEvidence, EntryKind, EntryPoints};
use archkeel_facts::envelope::{Facts, HttpGet, ProcessLaunch};
use archkeel_facts::ids::{EvidenceId, FactId};
use archkeel_facts::{Section, SymbolFact};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

const BINDINGS_FILE: &str = ".archkeel.connectors.json";
const MAX_BINDINGS_BYTES: u64 = 1 << 20;

#[derive(Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Deployment {
    #[serde(default)]
    processes: Vec<ProcessBinding>,
    #[serde(default)]
    http: Vec<HttpBinding>,
}

pub(crate) fn read_bindings(scanned: &Scanned) -> Result<Deployment, String> {
    let bad = |reason: &str| format!("{BINDINGS_FILE}: {reason}");
    match scanned.read_inside(BINDINGS_FILE, MAX_BINDINGS_BYTES) {
        Ok(Some((path, bytes))) if path == BINDINGS_FILE => {
            serde_json::from_slice::<Deployment>(&bytes).map_err(|why| bad(&why.to_string()))
        }
        Ok(Some(_)) => Err(bad("deployment declaration is an alias")),
        Ok(None) if scanned.absent_input(BINDINGS_FILE) => Ok(Deployment::default()),
        Ok(None) => Err(bad("cannot read the deployment declaration")),
        Err(_) => Err(bad("deployment declaration exceeds 1 MiB")),
    }
}

#[derive(Clone, Deserialize, Serialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct ProcessBinding {
    executable: String,
    part: String,
    manifest: String,
    bin: String,
}

#[derive(Clone, Deserialize, Serialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct HttpBinding {
    origin: String,
    part: String,
    file: String,
    app: String,
}

#[derive(Serialize, JsonSchema)]
pub(crate) struct Connector {
    source_part: String,
    source_definition_id: Option<FactId>,
    call_evidence: EvidenceId,
    import_evidence: EvidenceId,
    #[serde(flatten)]
    kind: Kind,
}

#[derive(Serialize, JsonSchema)]
#[serde(tag = "kind", rename_all = "snake_case")]
enum Kind {
    Process {
        executable: Option<String>,
        #[serde(flatten)]
        outcome: Outcome<ProcessBinding, ProcessTarget>,
    },
    Http {
        method: Method,
        url: Option<String>,
        #[serde(flatten)]
        outcome: Outcome<HttpBinding, HttpTarget>,
    },
}

#[derive(Serialize, JsonSchema)]
#[serde(rename_all = "UPPERCASE")]
enum Method {
    Get,
}

#[derive(Serialize, JsonSchema)]
#[serde(tag = "state", rename_all = "snake_case")]
enum Outcome<B, T> {
    Measured { binding: B, target: T },
    Window,
    Gap { reason: Gap },
}

#[derive(Serialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
enum Gap {
    MissingDeploymentBinding,
    AmbiguousDeploymentBinding,
    UnverifiedEntryPoint,
    UnsupportedRequestUrl,
    UnverifiedRoute,
    AmbiguousRoute,
}

#[derive(Serialize, JsonSchema)]
struct ProcessTarget {
    part: String,
    definition_id: FactId,
    file_id: FactId,
    file_evidence: EvidenceId,
    definition_evidence: EvidenceId,
    manifest_evidence: EntryEvidence,
}

#[derive(Serialize, JsonSchema)]
struct HttpTarget {
    part: String,
    definition_id: FactId,
    file_id: FactId,
    file_evidence: EvidenceId,
    definition_evidence: EvidenceId,
    route_evidence: EvidenceId,
    registration_evidence: [EvidenceId; 2],
}

type Part<'a> = (&'a Facts, Option<&'a EntryPoints>);

pub(crate) fn measure<'a>(
    parts: impl Iterator<Item = (&'a str, &'a Ingested, Option<&'a EntryPoints>)>,
    deployment: &Deployment,
) -> Vec<Connector> {
    let parts: BTreeMap<_, _> = parts
        .filter(|(_, reply, _)| reply.linked())
        .map(|(id, reply, entries)| (id, (reply.facts(), entries)))
        .collect();
    let mut processes = BTreeMap::new();
    for binding in &deployment.processes {
        processes
            .entry(binding.executable.as_str())
            .or_insert_with(Vec::new)
            .push(binding);
    }
    let mut http = BTreeMap::new();
    for binding in &deployment.http {
        http.entry(binding.origin.as_str())
            .or_insert_with(Vec::new)
            .push(binding);
    }
    let mut connectors = Vec::new();
    for (id, (facts, _)) in &parts {
        for launch in &facts.process_launches {
            let candidates = launch
                .executable
                .as_deref()
                .and_then(|path| processes.get(path))
                .map_or(&[][..], Vec::as_slice);
            connectors.push(Connector::process(id, launch, candidates, &parts));
        }
        for request in &facts.http_gets {
            connectors.push(Connector::http(id, request, &http, &parts));
        }
    }
    connectors
}

impl Connector {
    fn process(
        part: &str,
        launch: &ProcessLaunch,
        bindings: &[&ProcessBinding],
        parts: &BTreeMap<&str, Part<'_>>,
    ) -> Self {
        let outcome = match (launch.executable.as_ref(), bindings) {
            (None, _) => Outcome::Window,
            (Some(_), []) => Outcome::Gap {
                reason: Gap::MissingDeploymentBinding,
            },
            (Some(_), [binding]) => match parts
                .get(binding.part.as_str())
                .and_then(|entry| bind_entry(binding, *entry))
            {
                Some(target) => Outcome::Measured {
                    binding: (*binding).clone(),
                    target,
                },
                None => Outcome::Gap {
                    reason: Gap::UnverifiedEntryPoint,
                },
            },
            (Some(_), _) => Outcome::Gap {
                reason: Gap::AmbiguousDeploymentBinding,
            },
        };
        Self {
            kind: Kind::Process {
                executable: launch.executable.clone(),
                outcome,
            },
            source_part: part.to_owned(),
            source_definition_id: launch.source.clone(),
            call_evidence: launch.call.clone(),
            import_evidence: launch.import.clone(),
        }
    }
    fn http(
        part: &str,
        request: &HttpGet,
        http: &BTreeMap<&str, Vec<&HttpBinding>>,
        parts: &BTreeMap<&str, Part<'_>>,
    ) -> Self {
        let outcome = match request.url.as_deref() {
            None => Outcome::Window,
            Some(url) => match http_endpoint(url) {
                Some((origin, route)) => bind_http(origin, route, http, parts)
                    .unwrap_or_else(|reason| Outcome::Gap { reason }),
                None => Outcome::Gap {
                    reason: Gap::UnsupportedRequestUrl,
                },
            },
        };
        Self {
            kind: Kind::Http {
                method: Method::Get,
                url: request.url.clone(),
                outcome,
            },
            source_part: part.to_owned(),
            source_definition_id: Some(request.source.clone()),
            call_evidence: request.call.clone(),
            import_evidence: request.import.clone(),
        }
    }
}

fn bind_entry(binding: &ProcessBinding, (facts, entries): Part<'_>) -> Option<ProcessTarget> {
    // Only the Cargo collector publishes declared Cargo binaries.
    let entries = entries.filter(|entries| entries.unread.is_empty())?;
    let digest = entries.manifest_digests.get(&binding.manifest)?;
    exactly_one(
        facts
            .inputs
            .iter()
            .filter(|input| input.path == binding.manifest),
    )
    .filter(|input| &input.digest == digest)?;
    let entry = exactly_one(entries.entries.iter().filter(|entry| {
        entry.kind == EntryKind::CargoBin
            && entry.basis == EntryBasis::Declared
            && entry.name == binding.bin
            && entry.evidence.path == binding.manifest
    }))?;
    let path = entry.target.as_deref()?;
    let file = exactly_one(facts.files.iter().filter(|file| file.rel_path == path))?;
    let (definition, evidence) = exactly_one(
        facts
            .sections
            .iter()
            .filter_map(|section| match section {
                Section::Symbols(symbols) => Some(symbols),
                _ => None,
            })
            .flatten()
            .filter_map(|record| {
                let SymbolFact::Function(data) = record.payload() else {
                    return None;
                };
                if data.name != "main" || data.parent.is_some() || data.module != file.module {
                    return None;
                }
                let cite = record.evidence_ids.first()?;
                facts
                    .evidence
                    .iter()
                    .any(|evidence| &evidence.id == cite && evidence.file == path)
                    .then_some((record, cite))
            }),
    )?;
    Some(ProcessTarget {
        part: binding.part.clone(),
        definition_id: definition.fact_id().clone(),
        file_id: file.id.clone(),
        file_evidence: file.evidence_id.clone(),
        definition_evidence: evidence.clone(),
        manifest_evidence: entry.evidence.clone(),
    })
}

/// A bounded URL form. Unsupported syntax must not gain a target through canonical guesses.
fn http_endpoint(url: &str) -> Option<(&str, &str)> {
    let (scheme, destination) = url.split_once("://")?;
    let default_port = match scheme {
        "http" => 80,
        "https" => 443,
        _ => return None,
    };
    let (authority, route) = destination.split_once('/')?;
    let host = match authority.split_once(':') {
        Some((host, port)) => {
            let number: u16 = port.parse().ok()?;
            if number == default_port || number.to_string() != port || number == 0 {
                return None;
            }
            host
        }
        None => authority,
    };
    if host.split('.').any(|label| {
        label.is_empty()
            || label.starts_with('-')
            || label.ends_with('-')
            || !label
                .bytes()
                .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == b'-')
    }) || !route
        .bytes()
        .all(|c| c.is_ascii_alphanumeric() || b"/-._~".contains(&c))
        || route
            .split('/')
            .any(|segment| matches!(segment, "." | ".."))
    {
        return None;
    }
    let split = scheme.len() + 3 + authority.len();
    Some(url.split_at(split))
}

fn bind_http(
    origin: &str,
    route: &str,
    http: &BTreeMap<&str, Vec<&HttpBinding>>,
    parts: &BTreeMap<&str, Part<'_>>,
) -> Result<Outcome<HttpBinding, HttpTarget>, Gap> {
    let bindings = http.get(origin).ok_or(Gap::MissingDeploymentBinding)?;
    let [binding] = bindings.as_slice() else {
        return Err(Gap::AmbiguousDeploymentBinding);
    };
    let (facts, _) = parts
        .get(binding.part.as_str())
        .ok_or(Gap::UnverifiedRoute)?;

    let file = exactly_one(
        facts
            .files
            .iter()
            .filter(|file| file.rel_path == binding.file),
    )
    .ok_or(Gap::UnverifiedRoute)?;
    let mut routes = facts.http_get_routes.iter().filter(|row| {
        row.app == binding.app
            && row.route == route
            && facts
                .evidence
                .iter()
                .any(|evidence| evidence.id == row.decorator && evidence.file == binding.file)
    });
    let row = routes.next().ok_or(Gap::UnverifiedRoute)?;
    if routes.next().is_some() {
        return Err(Gap::AmbiguousRoute);
    }
    Ok(Outcome::Measured {
        binding: (*binding).clone(),
        target: HttpTarget {
            part: binding.part.clone(),
            definition_id: row.handler.clone(),
            file_id: file.id.clone(),
            file_evidence: file.evidence_id.clone(),
            definition_evidence: row.definition.clone(),
            route_evidence: row.decorator.clone(),
            registration_evidence: row.registration.clone(),
        },
    })
}

fn exactly_one<T>(mut values: impl Iterator<Item = T>) -> Option<T> {
    let first = values.next()?;
    values.next().is_none().then_some(first)
}

#[cfg(test)]
mod tests {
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
}
