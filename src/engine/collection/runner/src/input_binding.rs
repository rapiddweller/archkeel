// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Check the inputs that the collectors report against the live tree.

use archkeel_facts::envelope::{source_digest, Input, Reply};
use archkeel_facts::identity::sha256_hex;

use archkeel_source::{ReadScope, SourceTree};

use crate::repository::Root;

/// Only verified bytes reach the consumer, in path order (AD-450, AD-468). The inputs are read
/// again through the read scope of the collector: an input outside it is refused (#3013).
pub(crate) fn reread(
    root: &Root,
    scope: &ReadScope,
    inputs: &[Input],
    mut verified: impl FnMut(&str, &[u8]),
) -> Result<(), String> {
    let text = root.path().to_str().ok_or("the root is not UTF-8")?;
    let mut tree = SourceTree::scoped(text, scope.clone());
    let mut inputs: Vec<_> = inputs.iter().collect();
    inputs.sort_by(|left, right| left.path.cmp(&right.path));
    for input in inputs {
        let again = || format!("the input {} cannot be read again", input.path);
        // AD-538: the path of a listing input ends with `/`; its bytes are the sorted names.
        let bytes = match input.path.strip_suffix('/') {
            Some(dir) => names(&mut tree, dir).ok_or_else(again)?.into_bytes(),
            None => tree.read(&input.path).ok_or_else(again)?,
        };
        if sha256_hex(&bytes) != input.digest {
            return Err(format!("the input {} differs from its digest", input.path));
        }
        verified(&input.path, &bytes);
    }
    Ok(())
}

/// The sorted names of the directories and files in `dir`, or `None` when one cannot be read.
fn names(tree: &mut SourceTree, dir: &str) -> Option<String> {
    if !tree.is_dir(dir) {
        return None;
    }
    let before = tree.problems.len();
    let (files, directories) = tree.entries(dir);
    if tree.problems.len() != before {
        return None;
    }
    let mut names = [files, directories].concat();
    names.sort();
    Some(names.join("\n"))
}

/// Verify the listing digest after each input matches the live tree.
pub(crate) fn bound(root: &Root, scope: &ReadScope, reply: &Reply) -> Result<(), String> {
    let inputs = &reply.observations().inputs;
    reread(root, scope, inputs, |_, _| {})?;
    if reply.observations().source.source_digest != source_digest(inputs) {
        return Err("the source digest differs from the inputs".to_owned());
    }
    Ok(())
}

#[cfg(test)]
#[path = "../tests/unit/dart_tests.rs"]
mod tests;
