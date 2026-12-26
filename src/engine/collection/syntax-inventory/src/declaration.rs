// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Byte ranges exchanged between a grammar and the syntax inventory.

use std::ops::Range;

use archkeel_facts::vocab::ClassKind;

/// UTF-8 byte ranges of the written names in a single source file.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Declaration {
    /// Canonical written name to compare with the file module.
    ModuleName(String),
    /// A hidden declaration can affect this package, or any package if unknown.
    IncompleteNames(Option<String>),
    /// A written direct import of one module.
    Import(Range<usize>),
    /// The type of a static import or of an import on demand, which can name a package. The
    /// link is an addition: it closes no gap, because a member can come from a supertype.
    TypeImport(Range<usize>),
    /// A type written in full, in a place where only a type can stand (JLS 6.5.1). It closes no gap.
    QualifiedType(Range<usize>),
    /// A type import on demand. It can bring a type that hides a package name.
    ImportOnDemand(Range<usize>),
    /// An observation that can hide a dependency. The grammar supplies the explanation.
    ImportGap(Range<usize>, String),
    /// A simple name that can refer to a declaration without an import.
    ImplicitName(Range<usize>, String),
    /// A top-level type, or a type directly inside a reported type.
    Class {
        /// Type name.
        name: Range<usize>,
        /// The kind of the type. An interface is a `Protocol`, as in the other profiles.
        kind: ClassKind,
        /// Name of the enclosing type, which precedes this type.
        owner: Option<Range<usize>>,
        /// The written supertype names, without type arguments. `None`: an implicit supertype
        /// other than `Object`, which no scanned declaration shows.
        supertypes: Option<Vec<Range<usize>>>,
        /// The type has a constructor that no written constructor shows, such as the canonical
        /// constructor of a record.
        implicit_constructor: bool,
        /// Methods without a written declaration: the accessor of each record component.
        accessors: Vec<Range<usize>>,
    },
    /// A variable, parameter, type parameter, local type or single static import. It can hide a
    /// type of the same name.
    HiddenName(Range<usize>),
    /// A static import on demand. It can bring a field that hides a type in `T.m()`.
    StaticImportOnDemand(Range<usize>),
    /// A single static import `p.K.m` without a comment in its name: the whole written name.
    StaticImport(Range<usize>),
    /// A method directly inside a reported type.
    Method {
        /// Method name.
        name: Range<usize>,
        /// Name of the enclosing type, which precedes this method.
        owner: Range<usize>,
        /// The offset after the declaration, with its body.
        end: usize,
        /// The written parameters, if the grammar counts them.
        parameters: Option<Parameters>,
        /// The written modifiers that decide who inherits the method, if the grammar reads them.
        modifiers: Option<Modifiers>,
    },
    /// A constructor directly inside a reported type.
    Constructor {
        /// The written name of the constructor.
        name: Range<usize>,
        /// Name of the enclosing type, which precedes this constructor.
        owner: Range<usize>,
        /// The offset after the declaration, with its body.
        end: usize,
        /// The written parameters, if the grammar counts them.
        parameters: Option<Parameters>,
    },
    /// A top-level function.
    Function {
        /// Function name.
        name: Range<usize>,
        /// The offset after the declaration, with its body.
        end: usize,
    },
    /// A written call. It names no target.
    Call {
        /// The written callee.
        callee: Range<usize>,
        /// The full call. Its ends identify the site.
        site: Range<usize>,
        /// Name of the enclosing function, method or constructor, if reported.
        caller: Option<Range<usize>>,
        /// The written form, if it alone can select a declaration of the caller's own type.
        form: Option<CallForm>,
    },
    /// The grammar saw the declaration but cannot report the symbol or its owner.
    SymbolGap(Range<usize>),
    /// The grammar cannot bound the effect of this gap.
    Gap(Range<usize>),
}

impl Declaration {
    /// The range of the written name, if the declaration has one in the file.
    pub(crate) fn written(&self) -> Option<&Range<usize>> {
        match self {
            Declaration::ModuleName(_) | Declaration::IncompleteNames(_) => None,
            Declaration::Import(name)
            | Declaration::TypeImport(name)
            | Declaration::QualifiedType(name)
            | Declaration::ImportOnDemand(name)
            | Declaration::ImportGap(name, _)
            | Declaration::ImplicitName(name, _)
            | Declaration::HiddenName(name)
            | Declaration::StaticImportOnDemand(name)
            | Declaration::StaticImport(name)
            | Declaration::Class { name, .. }
            | Declaration::Method { name, .. }
            | Declaration::Constructor { name, .. }
            | Declaration::Function { name, .. }
            | Declaration::Call { callee: name, .. }
            | Declaration::SymbolGap(name)
            | Declaration::Gap(name) => Some(name),
        }
    }

    /// The offset after a callable declaration and its body.
    pub(crate) fn end(&self) -> Option<usize> {
        match self {
            Declaration::Method { end, .. }
            | Declaration::Constructor { end, .. }
            | Declaration::Function { end, .. } => Some(*end),
            _ => None,
        }
    }
}

/// The written modifiers of a method that decide who inherits it (JLS 8.4.8, 9.4.1).
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Modifiers {
    /// The written access modifier.
    pub access: Access,
    /// The method is `static`. An interface does not pass a static method to its subtypes.
    pub is_static: bool,
}

/// A written access modifier. No modifier is `Package`; in an interface it means public.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Access {
    /// `private`: no subtype inherits it.
    Private,
    /// No modifier: a subtype in the same package inherits it.
    Package,
    /// `protected`.
    Protected,
    /// `public`.
    Public,
}

/// The written parameter list of a method or a constructor.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Parameters {
    /// The number of written parameters.
    pub count: usize,
    /// The last parameter takes any number of arguments.
    pub variable: bool,
}

impl Parameters {
    /// Whether a call with `arguments` written arguments can select this declaration.
    pub fn accept(self, arguments: usize) -> bool {
        arguments == self.count || (self.variable && arguments + 1 >= self.count)
    }
}

/// A written call whose form names the type of its declaration, with its argument count.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum CallForm {
    /// `m(...)`: a method of the nearest enclosing type that declares one with this name.
    Bare(usize),
    /// `this.m(...)`: a method of the type around the call.
    This(usize),
    /// `this(...)`: another constructor of the type around the call.
    ThisConstructor(usize),
    /// `T.m(...)`: a method of the type that the simple name `T` at this range names.
    Type(Range<usize>, usize),
    /// `x.m(...)`: a method of the class type written at this range in the declaration of the
    /// local, parameter or field `x`.
    Variable(Range<usize>, usize),
    /// `new T(...)` without a class body: a constructor of the type that the simple name `T` names.
    New(usize),
    /// `new A.B(...)`, `new T(...) {..}` or a call with type arguments such as `this.<T>m()`.
    /// The link step does not read this form.
    Unread,
    /// Any other call: its receiver is an expression, a variable or `super`.
    /// The link step does not read its receiver type.
    Other,
}
