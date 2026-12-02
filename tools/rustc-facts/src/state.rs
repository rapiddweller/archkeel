// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! What the driver gathers while rustc builds the MIR of each body (AD-1047).
//!
//! Everything is added to sets of ids of the string table. The driver keeps one entry for each
//! module, not one for each function: the sets are what the model reads, and this keeps the file small.

use crate::names::Names;
use rustc_hir::def_id::DefId;
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::ops::{Deref, DerefMut};
use std::sync::{LazyLock, Mutex, MutexGuard};

/// The type reach of the bodies of one module.
pub(crate) struct Module {
    pub(crate) file: u32,
    /// ADTs in the types of locals, calls, signatures, casts and constants.
    pub(crate) mentions: BTreeSet<u32>,
    /// `dyn` principal traits in those types.
    pub(crate) dyns: BTreeSet<u32>,
    pub(crate) opaques: BTreeSet<u32>,
    /// `dyn` principal traits in the arguments and results of calls.
    pub(crate) dyn_in: BTreeSet<u32>,
    /// A type of the bodies holds a raw pointer to `()` or `c_void`.
    pub(crate) erased: bool,
}

/// A function whose generics make its instantiation matter. The reader folds the call edges over it.
/// The bodies of its closures are part of it.
pub(crate) struct GenericFn {
    pub(crate) module: u32,
    /// The trait item that this function implements.
    pub(crate) implements: Option<u32>,
}

/// One call of `PartialEq::eq` that the compiler resolved to the `eq` of a workspace impl (AD-1136).
#[derive(PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct Selected {
    /// The module of the body that makes the call.
    pub(crate) from: u32,
    /// The module of the selected impl.
    pub(crate) to: u32,
    /// The selected `eq` of the impl.
    pub(crate) imp: u32,
    /// The file of the call, relative to the root.
    pub(crate) file: u32,
    /// The file that holds the selected `eq`: the reader maps modules by name, and this file proves the mapping.
    pub(crate) impl_file: u32,
    /// The line of the call (1-based) and its column (0-based).
    pub(crate) line: u32,
    pub(crate) column: u32,
    /// The span and nominal type to join to the written operand.
    pub(crate) operand: Option<crate::publication::Operand>,
}

/// The impls of the workspace by self type, as the ids of the files that hold them (AD-1185).
#[derive(Default)]
pub(crate) struct ImplIndex {
    pub(crate) by_adt: HashMap<DefId, BTreeSet<u32>>,
    pub(crate) blanket: BTreeSet<u32>,
    pub(crate) other: BTreeSet<u32>,
    /// The statics and constants of the library by file: a function can read a callback that no signature names.
    pub(crate) statics: HashMap<u32, Vec<DefId>>,
}

/// One method call `x.m()` that the compiler resolved to one function (AD-1185).
#[derive(PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct Resolved {
    /// The module of the body that makes the call.
    pub(crate) from: u32,
    /// The module of the callee, when the callee is workspace code.
    pub(crate) to: Option<u32>,
    /// The compiler path of the callee.
    pub(crate) callee: u32,
    /// The file of the call, and the file that holds the callee (workspace code).
    pub(crate) file: u32,
    pub(crate) callee_file: Option<u32>,
    /// The sole public root name of the type whose inherent member is selected.
    /// The files that the type arguments of the call can run (their types, closures and impls), and whether an
    /// argument is not fully known. A candidate in such a file, or any candidate when open, is not excluded.
    pub(crate) touch: BTreeSet<u32>,
    /// The first type that made an argument unknown, when one did.
    pub(crate) open: Option<u32>,
    /// The line (1-based) and the column (0-based) of `m(..)`.
    pub(crate) line: u32,
    pub(crate) column: u32,
    /// The span and nominal type to join to the written receiver.
    pub(crate) operand: Option<crate::publication::Operand>,
    /// The invocation that rustc placed this written call in, when the link is unique.
    pub(crate) macro_site: Option<(u32, u32)>,
}

pub(crate) struct State {
    pub(crate) names: Names,
    pub(crate) modules: BTreeMap<u32, Module>,
    /// The source file of each binary module that supplies a body or an impl.
    pub(crate) binary_modules: BTreeMap<u32, u32>,
    pub(crate) fns: BTreeMap<u32, GenericFn>,
    /// The calls of `PartialEq::eq` with a selected workspace impl.
    pub(crate) selected: BTreeSet<Selected>,
    /// The method calls with a resolved callee.
    pub(crate) calls: BTreeSet<Resolved>,
    /// The impl index, built at the first resolved call.
    pub(crate) impls: Option<ImplIndex>,
    pub(crate) workspace_defs: HashMap<DefId, bool>,
    /// The file id of a definition, and the verdict of `holders::classify`: each is a pure function of the
    /// definition, and the closedness walk asks for them once for each type that it visits.
    pub(crate) files: HashMap<DefId, u32>,
    pub(crate) holders: HashMap<DefId, (bool, bool)>,
    /// The canonical workspace root, with a closing slash.
    pub(crate) root: String,
    /// The directory where each verified member run registers its crate id: a crate without an entry is foreign.
    pub(crate) registry: String,
}

static STATE: LazyLock<Mutex<Option<State>>> = LazyLock::new(|| {
    Mutex::new(Some(State {
        names: Names::new(),
        modules: BTreeMap::new(),
        binary_modules: BTreeMap::new(),
        fns: BTreeMap::new(),
        selected: BTreeSet::new(),
        calls: BTreeSet::new(),
        impls: None,
        workspace_defs: HashMap::new(),
        files: HashMap::new(),
        holders: HashMap::new(),
        root: String::new(),
        registry: String::new(),
    }))
});

fn lock() -> MutexGuard<'static, Option<State>> {
    STATE.lock().unwrap_or_else(|e| e.into_inner())
}

/// End capture before writing facts from the completed compiler analysis.
pub(crate) fn finish() -> State {
    lock().take().expect("facts are written once")
}

/// A body can request a compiler query that builds another body. No state reference may
/// survive across that query.
pub(crate) struct Capture(Option<MutexGuard<'static, Option<State>>>);

impl Capture {
    pub(crate) fn new() -> Option<Self> {
        let guard = lock();
        guard.is_some().then_some(Self(Some(guard)))
    }

    pub(crate) fn query<T>(&mut self, run: impl FnOnce() -> T) -> T {
        drop(self.0.take());
        let result = run();
        self.0 = Some(lock());
        result
    }
}

impl Deref for Capture {
    type Target = State;

    fn deref(&self) -> &State {
        self.0
            .as_deref()
            .and_then(Option::as_ref)
            .expect("capture is active outside compiler queries")
    }
}

impl DerefMut for Capture {
    fn deref_mut(&mut self) -> &mut State {
        self.0
            .as_deref_mut()
            .and_then(Option::as_mut)
            .expect("capture is active outside compiler queries")
    }
}
