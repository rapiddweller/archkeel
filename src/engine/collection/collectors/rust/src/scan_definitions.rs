// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! What the scan reads of the items that a file defines (AD-351, slice 5b-4a): the free items of
//! a module, the members of an inherent `impl` and the members of a `trait`.
//!
//! The scan reads names and visibility as written. It does not read types, and it does not expand
//! macros: an item that a macro generates is no definition, and nothing is invented for it. An item
//! under a `cfg` is a definition, as in the module edges: the scan reads the union of the `cfg`
//! cases. A gap would make the whole scan incomplete, so the limit is in the member receipts of
//! each class (`symbols.rs`) and in AD-351.

use syn::spanned::Spanned;
use syn::{Ident, Item, ItemImpl, ItemTrait, Signature, Type};

use super::gates::{inert, type_inert};
use super::state::Walker;
use crate::definitions::{
    Access, Definition, EnumVariant, Form, Holder, ImplType, Owner, StructField,
};
use crate::tokens::plain;

fn access(vis: &syn::Visibility) -> Access {
    match vis {
        syn::Visibility::Public(_) => Access::Public,
        syn::Visibility::Inherited => Access::Private,
        syn::Visibility::Restricted(restricted) => {
            let path = restricted
                .path
                .segments
                .iter()
                .map(|segment| plain(&segment.ident))
                .collect::<Vec<_>>()
                .join("::");
            match (restricted.in_token.is_some(), path.as_str()) {
                (false, "self") | (true, "self") => Access::Private,
                (true, _) => Access::Package(format!("pub(in {path})")),
                (false, _) => Access::Package(format!("pub({path})")),
            }
        }
    }
}

/// The name of the type of an `impl` when it is one plain name.
fn type_name(item: &ItemImpl) -> Option<String> {
    let Type::Path(path) = &*item.self_ty else {
        return None;
    };
    let one = path.qself.is_none() && path.path.segments.len() == 1;
    let name = path.path.segments.first().map(|s| plain(&s.ident))?;
    (one && name != "Self").then_some(name)
}

/// Read the definition that `item` is. A block of a function holds no definition of the
/// module, so the walk reads nothing inside it.
pub(super) fn define_item(walker: &mut Walker<'_>, item: &Item) {
    if walker.blocks() > 0 {
        return;
    }
    let (form, ident, vis): (Form, &Ident, &syn::Visibility) = match item {
        Item::Fn(f) => (Form::Function, &f.sig.ident, &f.vis),
        Item::Struct(s) => (Form::Struct, &s.ident, &s.vis),
        Item::Union(s) => (Form::Struct, &s.ident, &s.vis),
        Item::Enum(e) => (Form::Enum, &e.ident, &e.vis),
        Item::Trait(t) => (Form::Trait, &t.ident, &t.vis),
        Item::Const(c) => (Form::Constant, &c.ident, &c.vis),
        Item::Static(s) => (Form::Static, &s.ident, &s.vis),
        Item::Type(t) => (Form::Alias, &t.ident, &t.vis),
        Item::Macro(m) => return define_macro(walker, m),
        Item::ForeignMod(block) => return foreign_items(walker, block),
        // syn reads no item of this form (a nightly `pub macro`, a future item): it may
        // declare a public symbol that no record states (#1450).
        Item::Verbatim(tokens) => {
            let span = tokens
                .clone()
                .into_iter()
                .next()
                .map_or(proc_macro2::Span::call_site(), |t| t.span());
            let reason =
                "An item that the scan cannot parse may declare a public symbol".to_owned();
            return super::attributes::concern(walker, reason, span);
        }
        _ => return,
    };
    let mut found = definition(walker, form, ident, access(vis));
    match item {
        Item::Struct(s) => {
            let (fields, partial) = struct_fields(walker, s);
            found.fields = fields;
            found.fields_partial = partial;
        }
        Item::Union(_) => found.fields_partial = Some("Union fields are not read"),
        Item::Enum(e) => {
            let (variants, partial) = enum_variants(walker, e);
            found.variants = variants;
            found.fields_partial = partial;
        }
        Item::Trait(_) => found.fields_partial = Some("Trait associated types are not read"),
        Item::Const(c) => found.annotation = const_type(&c.attrs, &c.ty),
        Item::Static(s) => found.annotation = const_type(&s.attrs, &s.ty),
        Item::Fn(f) => {
            found.is_async = f.sig.asyncness.is_some();
            found.is_test = crate::attrs::test_entry(&f.attrs);
            found.test_build |= crate::attrs::test_build_only(&f.attrs);
            found.body_end_line = i64::try_from(f.block.span().end().line).ok();
            found.signature = super::signature::read(&f.sig, &f.attrs, &walker.gates);
        }
        _ => {}
    }
    exact_type(walker, item, &mut found);
    walker.out.definitions.push(found);
}

fn struct_fields(
    walker: &Walker<'_>,
    item: &syn::ItemStruct,
) -> (Vec<StructField>, Option<&'static str>) {
    match &item.fields {
        syn::Fields::Named(named) => {
            let fields = named
                .named
                .iter()
                .filter(|field| !walker.scope.excludes(&field.attrs))
                .filter_map(|field| {
                    let ident = field.ident.as_ref()?;
                    let ty = crate::site::Site::exact(field.ty.span()).map(|s| s.excerpt);
                    Some(StructField {
                        name: plain(ident),
                        access: access(&field.vis),
                        site: walker.site(ident.span()),
                        ty,
                    })
                })
                .collect();
            let partial = if named.named.iter().any(|field| !inert(&field.attrs)) {
                Some("A field attribute may gate or rewrite fields")
            } else {
                None
            };
            (fields, partial)
        }
        syn::Fields::Unit => (Vec::new(), None),
        syn::Fields::Unnamed(_) => (Vec::new(), Some("Tuple struct fields are not read")),
    }
}

fn const_type(attrs: &[syn::Attribute], ty: &syn::Type) -> Option<String> {
    if !inert(attrs) {
        return None;
    }
    crate::site::Site::exact(ty.span()).map(|s| s.excerpt)
}

fn enum_variants(
    walker: &Walker<'_>,
    item: &syn::ItemEnum,
) -> (Vec<EnumVariant>, Option<&'static str>) {
    let mut partial = None;
    let mut variants = Vec::with_capacity(item.variants.len());
    for variant in &item.variants {
        if walker.scope.excludes(&variant.attrs) {
            continue;
        }
        if partial.is_none() && !inert(&variant.attrs) {
            partial = Some("A variant attribute may gate or rewrite variants");
        }
        let (payload, field_partial) = enum_variant_payload(&variant.fields);
        if partial.is_none() {
            partial = field_partial;
        }
        variants.push(EnumVariant {
            name: plain(&variant.ident),
            site: walker.site(variant.ident.span()),
            payload,
        });
    }
    (variants, partial)
}

fn enum_variant_payload(fields: &syn::Fields) -> (Option<String>, Option<&'static str>) {
    let partial = "A variant field attribute or macro type cannot be read";
    match fields {
        syn::Fields::Unit => (None, None),
        syn::Fields::Unnamed(unnamed) => {
            let mut parts = Vec::with_capacity(unnamed.unnamed.len());
            for field in &unnamed.unnamed {
                let Some(site) = inert(&field.attrs)
                    .then(|| crate::site::Site::exact(field.ty.span()))
                    .flatten()
                else {
                    return (None, Some(partial));
                };
                parts.push(site.excerpt);
            }
            (Some(format!("({})", parts.join(", "))), None)
        }
        syn::Fields::Named(named) => {
            let mut parts = Vec::with_capacity(named.named.len());
            for field in &named.named {
                let (true, Some(ident), Some(site)) = (
                    inert(&field.attrs),
                    field.ident.as_ref(),
                    crate::site::Site::exact(field.ty.span()),
                ) else {
                    return (None, Some(partial));
                };
                parts.push(format!("{}: {}", plain(ident), site.excerpt));
            }
            (Some(format!("{{ {} }}", parts.join(", "))), None)
        }
    }
}

pub(super) fn definition(
    walker: &Walker<'_>,
    form: Form,
    ident: &Ident,
    access: Access,
) -> Definition {
    Definition {
        form,
        name: plain(ident),
        scope: walker.inline.clone(),
        access,
        owner: Owner::Module,
        site: walker.site(ident.span()),
        variants: Vec::new(),
        fields: Vec::new(),
        fields_partial: Some("Fields are not read"),
        annotation: None,
        receiver: false,
        is_async: false,
        is_test: false,
        test_build: walker.gates.test_build(),
        body_end_line: None,
        signature: None,
    }
}

/// The functions and statics of an `extern` block are items of the module (#1450).
fn foreign_items(walker: &mut Walker<'_>, block: &syn::ItemForeignMod) {
    for item in &block.items {
        if walker
            .scope
            .excludes(crate::attrs::foreign_attributes(item))
        {
            continue;
        }
        let (form, ident, vis) = match item {
            syn::ForeignItem::Fn(f) => (Form::Function, &f.sig.ident, &f.vis),
            syn::ForeignItem::Static(s) => (Form::Static, &s.ident, &s.vis),
            syn::ForeignItem::Type(t) => (Form::Alias, &t.ident, &t.vis),
            _ => continue,
        };
        let mut found = definition(walker, form, ident, access(vis));
        if let syn::ForeignItem::Fn(function) = item {
            if super::gates::signature_inert(&block.attrs) {
                found.signature =
                    super::signature::read(&function.sig, &function.attrs, &walker.gates);
            }
        }
        walker.out.definitions.push(found);
    }
}

/// `macro_rules!` is a definition. Any other macro call at item level defines nothing here.
pub(super) fn define_macro(walker: &mut Walker<'_>, item: &syn::ItemMacro) {
    let Some(name) = item.ident.as_ref() else {
        return;
    };
    let exported = item.attrs.iter().any(|a| a.path().is_ident("macro_export"));
    let access = if exported {
        Access::Public
    } else {
        Access::Package("macro_rules".to_owned())
    };
    let found = definition(walker, Form::Macro, name, access);
    walker.out.definitions.push(found);
}

pub(super) fn trait_bodies(
    item: &ItemImpl,
    scope: &[String],
    lines: &[&str],
    filter: crate::attrs::Scope<'_>,
    bodies: &mut Vec<crate::definitions::TraitBody>,
) {
    let Some((path, _)) = &item.trait_ else {
        return;
    };
    let label = match (item.self_ty.span().source_text(), path.span().source_text()) {
        (Some(ty), Some(trait_path)) => format!("<{ty} as {trait_path}>"),
        _ => "<trait impl>".to_owned(),
    };
    for member in &item.items {
        let syn::ImplItem::Fn(method) = member else {
            continue;
        };
        if filter.excludes(&method.attrs) {
            continue;
        }
        let mut site = crate::site::Site::preview(lines, method.sig.ident.span());
        site.end_line = i64::try_from(method.block.span().end().line).unwrap_or(i64::MAX);
        bodies.push(crate::definitions::TraitBody {
            scope: scope.to_vec(),
            name: plain(&method.sig.ident),
            label: label.clone(),
            site,
            is_async: method.sig.asyncness.is_some(),
            receiver: method.sig.receiver().is_some(),
        });
    }
}

/// Enter an `impl`. An inherent one defines members; `impl Trait for T` defines none.
pub(super) fn enter_impl(walker: &mut Walker<'_>, item: &ItemImpl) -> Holder {
    let holder = if item.trait_.is_some() {
        Holder::TraitImpl
    } else {
        Holder::Impl(ImplType {
            local_name: type_name(item),
            written: item
                .self_ty
                .span()
                .source_text()
                .map_or_else(|| "<type>".to_owned(), |ty| ty.replace(['\r', '\n'], " ")),
        })
    };
    std::mem::replace(&mut walker.holder, holder)
}

/// Keep a struct or an enum at module level that every configuration has (AD-383). A derive and
/// a helper attribute of a derive keep the type as written only when the derive is the macro of
/// the prelude (#1276): `use m::rewrite as derive;` makes `#[derive(..)]` an attribute macro that
/// can rewrite the type. Only the workspace can prove the helper identity.
fn exact_type(walker: &mut Walker<'_>, item: &Item, found: &mut Definition) {
    let (attrs, reason) = match item {
        Item::Struct(s) => (
            &s.attrs,
            "An attribute on the struct may rewrite or add fields",
        ),
        Item::Enum(e) => (
            &e.attrs,
            "An attribute on the enum may rewrite or add variants",
        ),
        Item::Trait(t) => (&t.attrs, "Trait associated types are not read"),
        _ => return,
    };
    if type_inert(attrs) {
        if !walker.gates.gated() {
            walker
                .out
                .exact_items
                .insert((walker.inline.clone(), found.name.clone()));
        }
        return;
    }
    // A type-level proof cannot discharge a field, variant or tuple hold.
    if found.fields_partial.is_some() {
        return;
    }
    found.fields_partial = Some(reason);
    if walker.gates.gated() {
        return;
    }
    let helper =
        |attr: &&syn::Attribute| attr.path().is_ident("serde") || attr.path().is_ident("schemars");
    let helpers: Vec<_> = attrs
        .iter()
        .enumerate()
        .filter(|(_, a)| helper(a))
        .collect();
    let rest: Vec<_> = attrs.iter().filter(|a| !helper(a)).cloned().collect();
    if helpers.is_empty() || !type_inert(&rest) {
        return;
    }
    let concerns = helpers
        .into_iter()
        .map(|(index, attr)| {
            let mut concern = super::attributes::expansion_concern(
                walker,
                String::new(),
                attr.path().segments[0].ident.span(),
            );
            concern.proof = Some(crate::attrs::model::Proof::Helper {
                namespace: plain(&attr.path().segments[0].ident),
                candidates: walker.helpers.before(index).to_vec(),
            });
            concern
        })
        .collect();
    walker
        .out
        .helper_types
        .push((walker.out.definitions.len(), concerns));
}

pub(super) fn enter_trait(walker: &mut Walker<'_>, item: &ItemTrait) -> Holder {
    let holder = Holder::Trait(plain(&item.ident), access(&item.vis));
    std::mem::replace(&mut walker.holder, holder)
}

pub(super) fn define_impl_item(walker: &mut Walker<'_>, item: &syn::ImplItem) {
    let Holder::Impl(ty) = walker.holder.clone() else {
        return;
    };
    if walker.blocks() > 0 {
        return;
    }
    let owner = Owner::Impl(ty);
    match item {
        syn::ImplItem::Fn(f) => member(
            walker,
            &f.sig,
            &f.attrs,
            (access(&f.vis), owner),
            Some(&f.block),
        ),
        syn::ImplItem::Const(c) => {
            let mut found = definition(walker, Form::Constant, &c.ident, access(&c.vis));
            found.owner = owner;
            found.annotation = const_type(&c.attrs, &c.ty);
            walker.out.definitions.push(found);
        }
        _ => {}
    }
}

pub(super) fn define_trait_item(walker: &mut Walker<'_>, item: &syn::TraitItem) {
    let Holder::Trait(name, access) = walker.holder.clone() else {
        return;
    };
    if walker.blocks() > 0 {
        return;
    }
    let owner = Owner::Trait(name);
    match item {
        syn::TraitItem::Fn(f) => member(
            walker,
            &f.sig,
            &f.attrs,
            (access, owner),
            f.default.as_ref(),
        ),
        syn::TraitItem::Const(c) => {
            let mut found = definition(walker, Form::Constant, &c.ident, access);
            found.owner = owner;
            found.annotation = const_type(&c.attrs, &c.ty);
            walker.out.definitions.push(found);
        }
        _ => {}
    }
}

/// A `fn` of an `impl` or a `trait`: static unless it has a `self` parameter.
fn member(
    walker: &mut Walker<'_>,
    sig: &Signature,
    attrs: &[syn::Attribute],
    (access, owner): (Access, Owner),
    body: Option<&syn::Block>,
) {
    let mut found = definition(walker, Form::Function, &sig.ident, access);
    found.owner = owner;
    found.receiver = sig.receiver().is_some();
    found.is_async = sig.asyncness.is_some();
    found.signature = super::signature::read(sig, attrs, &walker.gates);
    found.body_end_line = body.and_then(|block| i64::try_from(block.span().end().line).ok());
    walker.out.definitions.push(found);
}

/// The name of an item of an `extern` block.
pub(super) fn foreign_name(item: &syn::ForeignItem) -> Option<String> {
    let ident = match item {
        syn::ForeignItem::Fn(item) => &item.sig.ident,
        syn::ForeignItem::Static(item) => &item.ident,
        syn::ForeignItem::Type(item) => &item.ident,
        _ => return None,
    };
    Some(plain(ident))
}
