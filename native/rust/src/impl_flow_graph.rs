// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The graph and module indexes for Rust impl flow.

use std::collections::{HashSet, VecDeque};

use crate::builder::Builder;
use crate::modules::Index;
use crate::tree::Module;

/// Dot-prefix module ancestors indexed by `Builder` interned id (#1942).
pub(super) fn build_ancestors(builder: &Builder) -> Vec<Vec<u32>> {
    let count = builder.interned_count();
    let mut table = Vec::with_capacity(count);
    for raw in 0..count {
        let id = u32::try_from(raw).unwrap_or(u32::MAX);
        let mut parents = Vec::new();
        let mut rest = builder.interned_text(id);
        while let Some((prefix, _)) = rest.rsplit_once('.') {
            if let Some(parent) = builder.find_text(prefix) {
                parents.push(parent);
            }
            rest = prefix;
        }
        table.push(parents);
    }
    table
}

/// Compact bitset indexed by interned `u32` module identifiers (#1942).
pub(super) struct BitSet {
    words: Vec<u64>,
}

impl BitSet {
    pub(super) fn new(bits: usize) -> Self {
        Self {
            words: vec![0; bits.div_ceil(64)],
        }
    }

    pub(super) fn set(&mut self, id: u32) -> bool {
        let index = usize::try_from(id).unwrap_or(usize::MAX);
        let Some(word) = self.words.get_mut(index / 64) else {
            return false;
        };
        let mask = 1u64 << (index % 64);
        let fresh = (*word & mask) == 0;
        *word |= mask;
        fresh
    }

    pub(super) fn has_bit(&self, id: u32) -> bool {
        let index = usize::try_from(id).unwrap_or(usize::MAX);
        self.words
            .get(index / 64)
            .is_some_and(|word| (*word & (1u64 << (index % 64))) != 0)
    }

    pub(super) fn has_bits(&self) -> bool {
        self.words.iter().any(|&word| word != 0)
    }
}

pub(super) fn build_ingress(builder: &Builder, index: &Index<'_>, modules: &[Module]) -> BitSet {
    let mut names = builder.opaque_values.clone();
    names.extend(
        modules
            .iter()
            .filter(|module| module.scan.has_static)
            .map(|module| module.module.clone()),
    );
    let count = builder.interned_count();
    let mut bits = BitSet::new(count);
    if names.is_empty() {
        return bits;
    }
    for raw in 0..count {
        let id = u32::try_from(raw).unwrap_or(u32::MAX);
        let module = builder.interned_text(id);
        if names.contains(index.file_of(module).unwrap_or(module)) {
            bits.set(id);
        }
    }
    bits
}

pub(super) static EMPTY_REACH: Reach = Reach {
    any: false,
    ingress: false,
    targets: BitSet { words: Vec::new() },
};

/// What a module reaches: each module (and its dot-prefix targets), or any module.
pub(super) struct Reach {
    pub(super) any: bool,
    pub(super) ingress: bool,
    pub(super) targets: BitSet,
}

/// Dense module adjacency graph over `Builder::strings` ids.
pub(super) struct Graph {
    next: Vec<Vec<u32>>,
    open: BitSet,
    anywhere: bool,
}

pub(super) fn import_edges(builder: &mut Builder) -> HashSet<(u32, u32)> {
    let imports = std::mem::take(&mut builder.imports);
    let mut edges = HashSet::new();
    for record in &imports {
        let data = record.data.data();
        let source = builder.intern_text(data.source_module.as_str());
        let target = builder.intern_text(data.target_module.as_str());
        edges.insert((source, target));
    }
    builder.imports = imports;
    edges
}

fn mark_open_gaps(builder: &Builder, open: &mut BitSet) -> bool {
    let mut anywhere = false;
    for record in builder.gaps.values() {
        let data = record.data.data();
        if data.source_module.is_some() {
            continue;
        }
        let module = data.module.as_ref().map(|m| m.as_str()).unwrap_or("");
        if module.is_empty() {
            anywhere = true;
        } else if let Some(id) = builder.find_text(module) {
            open.set(id);
        }
    }
    anywhere
}

fn mark_target_ancestors(targets: &mut BitSet, ancestors: &[Vec<u32>], target: u32) {
    if let Some(parents) = usize::try_from(target)
        .ok()
        .and_then(|slot| ancestors.get(slot))
    {
        for &parent in parents {
            targets.set(parent);
        }
    }
}

impl Graph {
    pub(super) fn of(builder: &Builder, edges: &HashSet<(u32, u32)>, size: usize) -> Self {
        let mut next: Vec<Vec<u32>> = vec![Vec::new(); size];
        for &(source, target) in edges.iter().chain(builder.gapped.keys()) {
            if let Some(list) = usize::try_from(source).ok().and_then(|i| next.get_mut(i)) {
                list.push(target);
            }
        }
        let mut open = BitSet::new(size);
        let anywhere = mark_open_gaps(builder, &mut open);
        Self {
            next,
            open,
            anywhere,
        }
    }

    pub(super) fn reach(&self, source: u32, ancestors: &[Vec<u32>], ingress: &BitSet) -> Reach {
        let size = Vec::len(&self.next);
        let mut visited = BitSet::new(size);
        let mut targets = BitSet::new(size);
        let mut incoming = false;
        let mut queue = VecDeque::from([source]);
        while let Some(module) = queue.pop_front() {
            if self.anywhere || self.open.has_bit(module) {
                return Reach {
                    any: true,
                    ingress: incoming,
                    targets,
                };
            }
            incoming |= ingress.has_bit(module);
            let outgoing = usize::try_from(module)
                .ok()
                .and_then(|slot| self.next.get(slot))
                .map_or(&[][..], Vec::as_slice);
            for &target in outgoing.iter().filter(|&&t| visited.set(t)) {
                targets.set(target);
                mark_target_ancestors(&mut targets, ancestors, target);
                queue.push_back(target);
            }
        }
        Reach {
            any: false,
            ingress: incoming,
            targets,
        }
    }
}
