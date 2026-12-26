// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The Python collector library: the import survey of one 10.0.0 request (AD-334, AD-450).
//!
//! The core links this library through `archkeel-runner` and takes the typed reply. The binary
//! is a thin caller: it reads a request on stdin and writes the compressed reply of the same
//! survey. Both paths use one survey and one record producer (`reply.rs`).

#![forbid(unsafe_code)]
#![deny(unreachable_pub)]

mod reply;

mod declare;
mod survey;

mod module;

mod discover;
mod inputs;
mod names;
mod parse;
mod requirement;
mod setuptools;
pub use crate::requirement::{python_source, scripts, Script, ScriptTable};

mod claims;
pub use crate::claims::check;

mod source;

use archkeel_facts::envelope::CollectorFailure;
use archkeel_facts::envelope::{CollectionState, LimitSupport, ProfileLimits, Reply};
use archkeel_facts::request::PythonRequest;
use archkeel_facts::sections::SignalFact;

use crate::reply::Build;
pub(crate) use crate::requirement::Prepared;

/// Test features read planted inputs. The composition refuses a build with one.
pub const TEST_FEATURES: &[&str] = &[];

/// The version and the code digest of this build (`archkeel-build-support`).
const BUILD: Build<'static> = Build {
    version: env!("ARCHKEEL_VERSION"),
    code_digest: env!("ARCHKEEL_CODE_DIGEST"),
};

/// The assumption that the proofs of the survey rest on (AD-530, AD-540, AD-770). The report
/// states it with the verdict. The survey reads the code of the repository outside the scan roots
/// for a visible write (`survey/outside.rs`); a test file, a name built at run time and code outside
/// the repository are this premise.
const PREMISE: &str = "Code outside the scan roots, including test code, hands in no module object of the scan and writes no binding of a module or class of the scan.";

/// The assumption of a run that reports a forbidden `Any` annotation (AD-880): the name `Any` was
/// proven to be the one of the standard module `typing`, and code outside the scan roots (a test
/// file, a name built at run time, the interpreter itself) leaves that module unchanged.
const TYPING_PREMISE: &str = " The Python module typing is the one of the standard library, and code outside the scan roots leaves typing.Any unchanged.";

/// Whether this path identifies a Python test source candidate.
pub fn is_test_source(path: &str) -> bool {
    path.ends_with(".py") && discover::is_test_source(path)
}

/// The compressed reply of the subprocess path.
pub fn compressed_reply(request: &PythonRequest) -> Result<Vec<u8>, String> {
    let prepared = Prepared::of(request)?;
    let result = reply::reply(&prepared, survey::survey(&prepared)?, &BUILD)?;
    verify(&prepared)?;
    Ok(result)
}

/// Collect the reply, written call-link coverage, and apply explicit `scan.exclude` rules.
pub fn typed_reply_with_navigation(
    request: &PythonRequest,
    (navigation, verification, member_types): (bool, bool, bool),
    excluded: &[String],
    manifest: Option<&str>,
    scope: archkeel_source::ReadScope,
) -> Result<(Reply, CollectionState, Vec<String>), CollectorFailure> {
    let mut prepared = Prepared::at(request, manifest, scope).map_err(CollectorFailure::Project)?;
    prepared.navigation = navigation;
    prepared.verification = verification && !request.resolver.code_index;
    prepared.member_types = prepared.verification && member_types;
    prepared.excluded = excluded.to_vec();
    let mut survey = survey::survey(&prepared)?;
    let limits = std::mem::take(&mut survey.coverage.source_call_limitations);
    let navigation_coverage = survey.source_call_coverage;
    let any = survey
        .signals
        .iter()
        .any(|record| matches!(record.payload(), SignalFact::AnyAnnotation(_)));
    let mut reply = reply::typed(&prepared, survey, &BUILD)?;
    verify(&prepared)?;
    reply.collection_mut().profile_limits = Some(ProfileLimits {
        dependency_symbols: LimitSupport::Supported,
        interface_boundary: LimitSupport::Supported,
        publication_surface: LimitSupport::Unsupported,
    });
    let typing = if any { TYPING_PREMISE } else { "" };
    reply.collection_mut().scope_premise = Some(format!(
        "{PREMISE}{typing} A namespace package receives no portion from outside the configured import roots. No code outside the scan roots rewrites a scanned source file. \
         Written annotations are type contracts. Scanned code does not modify standard library or third-party library objects at runtime."
    ));
    Ok((reply, navigation_coverage, limits))
}

/// Refuse a scan when its selected target changes while the collector reads the source tree.
fn verify(prepared: &Prepared) -> Result<(), String> {
    let again = Prepared::at(
        &prepared.request,
        prepared.discovery.then_some(&prepared.manifest),
        prepared.scope.clone(),
    )?;
    if again.interpreter != prepared.interpreter || again.source != prepared.source {
        return Err("the Python target changed during the scan".to_owned());
    }
    Ok(())
}

#[cfg(test)]
fn test_minor(number: u32) -> archkeel_facts::pyminor::PyMinor {
    archkeel_facts::pyminor::PyMinor::decode(&number.to_string()).expect("supported test minor")
}

#[cfg(test)]
fn test_module(text: &str, minor: u32) -> module::Module {
    module::Module::new(
        "app/probe.py".into(),
        "app.probe".into(),
        text.into(),
        test_tree(text, minor).expect("fixture parses"),
    )
}

/// Isolated tree-reader tests also use compiler-invalid ASTs. The request path never calls this.
#[cfg(test)]
fn test_tree(text: &str, minor: u32) -> Result<ruff_python_ast::ModModule, String> {
    use ruff_python_parser::{parse_unchecked, Mode, ParseOptions};
    let version = ruff_python_ast::PythonVersion {
        major: 3,
        minor: test_minor(minor).number(),
    };
    let parsed = parse_unchecked(
        text,
        ParseOptions::from(Mode::Module).with_target_version(version),
    );
    if !parsed.errors().is_empty() || !parsed.unsupported_syntax_errors().is_empty() {
        return Err("invalid probe syntax".to_owned());
    }
    parsed
        .try_into_module()
        .map(|module| module.into_syntax())
        .ok_or_else(|| "not a module".to_owned())
}
