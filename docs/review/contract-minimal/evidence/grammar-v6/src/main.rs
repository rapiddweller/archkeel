//! The PROPOSED grammar of `.archkeel.json` (marker `archkeel-contract-6`) as Rust types: the reader and the source of the JSON Schema.
//! `schema` prints the schema that schemars generates. `check root|child|layout <file>...` reads files with the reader.
//! `rules` prints the rule catalog that the real contract crate exposes.
//!
//! Authority per constraint:
//!  - structure (keys, nesting, kinds): these types (`deny_unknown_fields`, tagged enums, no null);
//!  - text, path and identifier constraints: predicates COPIED from `native/contract/src/names.rs` and `policy/reference.rs`
//!    (comments name the line). In the product the reader calls the originals. The schema pattern is a HINT written beside
//!    each predicate; `parity.py` runs the corpus through predicate, pattern and today's Core;
//!  - rule kinds and their fields: `archkeel_contract::rule_forms()` (the existing catalog), for reader and schema alike.
use std::borrow::Cow;

use schemars::{json_schema, JsonSchema, Schema, SchemaGenerator};
use serde::de::{DeserializeOwned, Error as _};
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use serde_json::{Map, Value};

// ---- predicates, copied (names.rs:5-10, 14-17, 31-39, 62-69; policy/reference.rs:11-35) ----
fn python_space(c: char) -> bool { c.is_whitespace() || ('\u{1c}'..='\u{1f}').contains(&c) }
fn has_text(v: &str) -> bool { v.chars().any(|c| !python_space(c)) }
fn ascii_identifier(v: &str) -> bool {
    let mut cs = v.chars();
    matches!(cs.next(), Some(f) if f == '_' || f.is_ascii_alphabetic()) && cs.all(|c| c == '_' || c.is_ascii_alphanumeric())
}
fn package_character(c: char) -> bool { c.is_ascii_lowercase() || c.is_ascii_digit() }
fn component_slug(v: &str) -> bool {
    let mut cs = v.chars();
    cs.next().is_some_and(package_character) && cs.all(|c| package_character(c) || matches!(c, '-' | '_'))
}
fn parts(v: &str) -> Vec<&str> { v.split('/').filter(|p| !p.is_empty() && *p != ".").collect() }
fn relative(v: &str) -> bool { !v.starts_with('/') && !v.contains('\\') && !v.split('/').any(|p| p == "..") }
fn identity(v: &str) -> Option<String> {
    let ps = parts(v);
    (relative(v) && !v.contains('\0') && !ps.is_empty()).then(|| ps.join("/"))
}
fn safe(v: &str) -> bool { identity(v).as_deref() == Some(v) && !v.contains(':') }
const BUILTIN: [&str; 6] = ["bool", "integer", "number", "text", "bytes", "unit"];
fn type_name(v: &str) -> bool {
    BUILTIN.contains(&v) || ascii_identifier(v) || v.split_once('.').is_some_and(|(c, n)| component_slug(c) && ascii_identifier(n))
}
fn dotted_name(v: &str) -> bool { v.split('.').all(ascii_identifier) }
// names.rs:47-52 `public_entry`: `pkg.module` or `pkg.module:Name`
fn public_entry(v: &str) -> bool { match v.split_once(':') { Some((m, n)) => dotted_name(m) && ascii_identifier(n), None => dotted_name(v) } }
fn public_item(v: &str) -> bool { v.contains(':') && public_entry(v) }
fn operation_ref(v: &str) -> bool { v.split_once('.').is_some_and(|(i, o)| component_slug(i) && ascii_identifier(o)) }

macro_rules! checked {
    ($(#[$m:meta])* $name:ident, $check:expr, $pattern:expr) => {
        $(#[$m])*
        #[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
        #[serde(try_from = "String", into = "String")]
        pub struct $name(String);
        impl TryFrom<String> for $name {
            type Error = String;
            fn try_from(v: String) -> Result<Self, String> {
                if ($check)(v.as_str()) { Ok(Self(v)) } else { Err(format!("{} does not accept {:?}", stringify!($name), v)) }
            }
        }
        impl From<$name> for String { fn from(v: $name) -> String { v.0 } }
        impl JsonSchema for $name {
            fn schema_name() -> Cow<'static, str> { stringify!($name).into() }
            fn json_schema(_: &mut SchemaGenerator) -> Schema { json_schema!({"type": "string", "pattern": $pattern}) }
        }
    };
}
checked!(/// A component or interface id: `component_slug` (names.rs:62-69).
    Slug, component_slug, r"^[a-z0-9][a-z0-9_-]*$(?!\n)");
checked!(/// A code name: ASCII identifier (names.rs:30-39).
    Name, ascii_identifier, r"^[A-Za-z_][A-Za-z0-9_]*$(?!\n)");
checked!(/// Text that is not blank by Python `strip` (names.rs:14-17; U+001C to U+001F count as space). The pattern lists the White_Space characters itself: `\\s` differs between Python and JavaScript (U+FEFF, U+0085).
    Text, has_text, r"[^\t-\r \u001c-\u001f\u0085\u00a0\u1680\u2000-\u200a\u2028\u2029\u202f\u205f\u3000]");
checked!(/// A path below the repository root: `safe` (policy/reference.rs:34). No empty or `.` part, no `..` part, no colon, no backslash.
    SafePath, safe, r"^(?!/)(?!.*//)(?!.*/$)(?!(.*/)?\.\.?(/|$))[^\\:\u0000]+$(?!\n)");
checked!(/// A builtin (`bool integer number text bytes unit`), a type of this component (`Name`) or of another (`component.Name`).
    TypeName, type_name, r"^[A-Za-z_][A-Za-z0-9_]*$(?!\n)|^[a-z0-9][a-z0-9_-]*\.[A-Za-z_][A-Za-z0-9_]*$(?!\n)");
checked!(/// A binding of an item: `module.path:Name`. A bare module path is not an item (names.rs:47-52, colon required).
    ItemBinding, public_item, r"^[A-Za-z_][A-Za-z0-9_]*(\.[A-Za-z_][A-Za-z0-9_]*)*:[A-Za-z_][A-Za-z0-9_]*$(?!\n)");
checked!(/// A module path, the unit of a module port: dotted identifiers, no colon.
    ModulePath, |v: &str| !v.contains(':') && dotted_name(v), r"^[A-Za-z_][A-Za-z0-9_]*(\.[A-Za-z_][A-Za-z0-9_]*)*$(?!\n)");
checked!(/// `interface-id.operation-name`, local to the provider of a grant.
    OperationRef, operation_ref, r"^[a-z0-9][a-z0-9_-]*\.[A-Za-z_][A-Za-z0-9_]*$(?!\n)");

/// A scan root: `.` or a safe path (scan_scope.rs:37-39: `!safe(path) && path != "."` is refused).
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct RootPath(String);
impl TryFrom<String> for RootPath {
    type Error = String;
    fn try_from(v: String) -> Result<Self, String> { if v == "." || safe(&v) { Ok(Self(v)) } else { Err(format!("RootPath does not accept {v:?}")) } }
}
impl From<RootPath> for String { fn from(v: RootPath) -> String { v.0 } }
impl JsonSchema for RootPath {
    fn schema_name() -> Cow<'static, str> { "RootPath".into() }
    fn json_schema(_: &mut SchemaGenerator) -> Schema {
        json_schema!({"type": "string", "pattern": r"^\.$(?!\n)|^(?!/)(?!.*//)(?!.*/$)(?!(.*/)?\.\.?(/|$))[^\\:\u0000]+$(?!\n)"})
    }
}

/// A list with a lower bound and optional uniqueness, enforced by the reader and written into the schema from the same constants.
#[derive(Clone, Debug, PartialEq)]
pub struct Seq<T, const MIN: usize, const UNIQUE: bool>(pub Vec<T>);
impl<'de, T: Deserialize<'de> + PartialEq, const MIN: usize, const UNIQUE: bool> Deserialize<'de> for Seq<T, MIN, UNIQUE> {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let v = Vec::<T>::deserialize(d)?;
        if v.len() < MIN { return Err(D::Error::custom(format!("at least {MIN} item(s) needed"))); }
        if UNIQUE && v.iter().enumerate().any(|(i, a)| v[..i].contains(a)) { return Err(D::Error::custom("items are not unique")); }
        Ok(Self(v))
    }
}
impl<T: Serialize, const MIN: usize, const UNIQUE: bool> Serialize for Seq<T, MIN, UNIQUE> {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> { self.0.serialize(s) }
}
impl<T: JsonSchema, const MIN: usize, const UNIQUE: bool> JsonSchema for Seq<T, MIN, UNIQUE> {
    fn schema_name() -> Cow<'static, str> { format!("Seq_{}_{}_{}", T::schema_name(), MIN, UNIQUE).into() }
    fn inline_schema() -> bool { true }
    fn json_schema(g: &mut SchemaGenerator) -> Schema {
        let items = g.subschema_for::<T>();
        let mut s = json_schema!({"type": "array", "items": items});
        if MIN > 0 { s.insert("minItems".into(), MIN.into()); }
        if UNIQUE { s.insert("uniqueItems".into(), true.into()); }
        s
    }
}

/// Reads a present value without accepting `null` (an absent key stays `None`).
fn present<'de, D: Deserializer<'de>, T: Deserialize<'de>>(d: D) -> Result<Option<T>, D::Error> { T::deserialize(d).map(Some) }

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(untagged)]
pub enum TypeExpr {
    Name(TypeName),
    Optional(Optional),
    List(List),
    Map(Map_),
    Result(ResultOf),
    Tuple(Tuple),
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)] #[serde(deny_unknown_fields)]
pub struct Optional { pub optional: Box<TypeExpr> }
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)] #[serde(deny_unknown_fields)]
pub struct List { pub list: Box<TypeExpr> }
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)] #[serde(deny_unknown_fields)]
pub struct Map_ { pub map: (Box<TypeExpr>, Box<TypeExpr>) }
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)] #[serde(deny_unknown_fields)]
pub struct ResultOf { pub result: (Box<TypeExpr>, Box<TypeExpr>) }
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)] #[serde(deny_unknown_fields)]
pub struct Tuple { pub tuple: Seq<TypeExpr, 2, false> }

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)] #[serde(deny_unknown_fields)]
pub struct Parameter {
    pub name: Name,
    #[serde(rename = "type")] pub ty: TypeExpr,
    /// `true`: the argument may be left out. Default: it must be given. `optional<T>` stays "the value may be null".
    #[serde(default, skip_serializing_if = "Option::is_none", deserialize_with = "present")] #[schemars(with = "bool")]
    pub omittable: Option<bool>,
}

/// Both keys or none: a half signature cannot be written.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)] #[serde(deny_unknown_fields)]
pub struct Signature { pub parameters: Vec<Parameter>, pub returns: TypeExpr }

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)] #[serde(deny_unknown_fields)]
pub struct Operation {
    pub name: Name,
    /// Explicit binding. Absent: the binding derives from the declared name and the language rules (one unique result), else it is required (Core, SM14).
    #[serde(default, skip_serializing_if = "Option::is_none", deserialize_with = "present")] #[schemars(with = "ItemBinding")]
    pub binding: Option<ItemBinding>,
    #[serde(default, skip_serializing_if = "Option::is_none", deserialize_with = "present")] #[schemars(with = "Lifecycle")]
    pub lifecycle: Option<Lifecycle>,
    /// `true`: the caller receives the reply later (promise, future, HTTP reply). `returns` is the value of the reply; a failure is the second element of a `result` return type.
    #[serde(default, skip_serializing_if = "Option::is_none", deserialize_with = "present")] #[serde(rename = "async")] #[schemars(with = "bool")]
    pub is_async: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none", deserialize_with = "present")] #[schemars(with = "Signature")]
    pub signature: Option<Signature>,
    /// Only when `returns` is not a `result`.
    #[serde(default, skip_serializing_if = "Option::is_none", deserialize_with = "present")] #[schemars(with = "Seq<TypeExpr, 1, false>")]
    pub errors: Option<Seq<TypeExpr, 1, false>>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)] #[serde(deny_unknown_fields)]
pub struct Interface { pub id: Slug, pub operations: Seq<Operation, 1, false> }

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)] #[serde(deny_unknown_fields)]
pub struct Field {
    pub name: Name,
    #[serde(rename = "type")] pub ty: TypeExpr,
    /// `true`: the key may be absent. Default: it must be present. `optional<T>` stays "the value may be null".
    #[serde(default, skip_serializing_if = "Option::is_none", deserialize_with = "present")] #[schemars(with = "bool")]
    pub omittable: Option<bool>,
}

/// One value of an enumeration: a bare name, or a name that carries fields (a sum type; a tuple payload is one field named `value`).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(untagged)]
pub enum EnumValue {
    Plain(Name),
    Carrying(Variant),
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)] #[serde(deny_unknown_fields)]
pub struct Variant { pub name: Name, pub fields: Seq<Field, 1, false> }

/// A non-callable export that is authorized by name. `methods` reuse the operation model (name, signature, errors, async, lifecycle, binding): there is no second model for methods. The kind decides which keys exist.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum DataType {
    Record { name: Name, #[serde(default, skip_serializing_if = "Option::is_none", deserialize_with = "present")] #[schemars(with = "ItemBinding")] binding: Option<ItemBinding>, #[serde(default, skip_serializing_if = "Option::is_none", deserialize_with = "present")] #[schemars(with = "Lifecycle")] lifecycle: Option<Lifecycle>, #[serde(default, skip_serializing_if = "Option::is_none", deserialize_with = "present")] #[schemars(with = "Seq<Operation, 1, false>")] methods: Option<Seq<Operation, 1, false>>, fields: Seq<Field, 1, false> },
    Enumeration { name: Name, #[serde(default, skip_serializing_if = "Option::is_none", deserialize_with = "present")] #[schemars(with = "ItemBinding")] binding: Option<ItemBinding>, #[serde(default, skip_serializing_if = "Option::is_none", deserialize_with = "present")] #[schemars(with = "Lifecycle")] lifecycle: Option<Lifecycle>, #[serde(default, skip_serializing_if = "Option::is_none", deserialize_with = "present")] #[schemars(with = "Seq<Operation, 1, false>")] methods: Option<Seq<Operation, 1, false>>, values: Seq<EnumValue, 1, false> },
    Opaque { name: Name, #[serde(default, skip_serializing_if = "Option::is_none", deserialize_with = "present")] #[schemars(with = "ItemBinding")] binding: Option<ItemBinding>, #[serde(default, skip_serializing_if = "Option::is_none", deserialize_with = "present")] #[schemars(with = "Lifecycle")] lifecycle: Option<Lifecycle>, #[serde(default, skip_serializing_if = "Option::is_none", deserialize_with = "present")] #[schemars(with = "Seq<Operation, 1, false>")] methods: Option<Seq<Operation, 1, false>> },
}

/// A published value (constant) that is authorized by name.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)] #[serde(deny_unknown_fields)]
pub struct Constant {
    pub name: Name,
    #[serde(rename = "type")] pub ty: TypeExpr,
    #[serde(default, skip_serializing_if = "Option::is_none", deserialize_with = "present")] #[schemars(with = "Lifecycle")]
    pub lifecycle: Option<Lifecycle>,
    #[serde(default, skip_serializing_if = "Option::is_none", deserialize_with = "present")] #[schemars(with = "ItemBinding")]
    pub binding: Option<ItemBinding>,
}

/// A declaration that exists in the contract but not yet in code (component.rs:57-65). Absent: built.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum Lifecycle { Planned }

/// A positive architectural obligation on a grant: the consumer MUST use the provider by design. Absent: the grant only ALLOWS access.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum Obligation { Required }

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum DecidedBy { Architect, Agent }

/// The members of one provider type that the consumer may use: methods, fields or variants. Without an entry the consumer may name and pass the type, and use no member.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)] #[serde(deny_unknown_fields)]
pub struct Use { #[serde(rename = "type")] pub ty: Name, pub members: Seq<Name, 1, true> }

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)] #[serde(deny_unknown_fields)]
pub struct Grant {
    pub component: Slug,
    pub rationale: Text,
    #[serde(default, skip_serializing_if = "Option::is_none", deserialize_with = "present")] #[schemars(with = "DecidedBy")]
    pub decided_by: Option<DecidedBy>,
    /// `planned`: the grant (or the obligation) exists in the contract but not yet in code.
    #[serde(default, skip_serializing_if = "Option::is_none", deserialize_with = "present")] #[schemars(with = "Lifecycle")]
    pub lifecycle: Option<Lifecycle>,
    /// REQUIRED: the operations the consumer may call, `interface.operation`. There is no default: an absent `through` is refused, so a provider that gains an operation never widens an existing grant. `[]` is a type-only grant.
    pub through: Seq<OperationRef, 0, true>,
    /// `required`: the consumer must use this provider by design. Absent: the grant only allows. Observed use is a fact, not an obligation.
    #[serde(default, skip_serializing_if = "Option::is_none", deserialize_with = "present")] #[schemars(with = "Obligation")]
    pub obligation: Option<Obligation>,
    #[serde(default, skip_serializing_if = "Option::is_none", deserialize_with = "present")] #[schemars(with = "Seq<ModulePath, 1, true>")]
    pub modules: Option<Seq<ModulePath, 1, true>>,
    #[serde(default, skip_serializing_if = "Option::is_none", deserialize_with = "present")] #[schemars(with = "Seq<Use, 1, false>")]
    pub uses: Option<Seq<Use, 1, false>>,
}

/// The measuring area. It is not ownership. `language` is any text: the collector checks its vocabulary (scan_scope.rs).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)] #[serde(deny_unknown_fields)]
pub struct Scan {
    pub language: Text,
    pub roots: Seq<RootPath, 1, true>,
    /// Any string: the collector checks the vocabulary when it uses the scope (collect/src/config.rs:346). scan_scope.rs:44 reads a plain string.
    pub namespace: String,
    #[serde(default, skip_serializing_if = "Option::is_none", deserialize_with = "present")] #[schemars(with = "SafePath")]
    pub tsconfig: Option<SafePath>,
}

/// Today's reader is the one authority for rules and declarations: the value is accepted when `archkeel_contract::parse_node` accepts it inside
/// a marker-5 probe node. The schema takes the typed definitions that the same crate generates (`build_schema_v6.py` splices them in).
fn probe(key: &str, value: &Value) -> Result<(), String> {
    let mut m = Map::new();
    m.insert("schema".into(), "archkeel-contract-5".into());
    m.insert("id".into(), "probe".into());
    m.insert("responsibilities".into(), Value::Array(vec![]));
    m.insert("forbidden_responsibilities".into(), Value::Array(vec![]));
    m.insert(key.into(), value.clone());
    archkeel_contract::parse_node(&serde_json::to_vec(&Value::Object(m)).unwrap()).map(|_| ()).map_err(|e| e.message)
}
macro_rules! existing {
    ($(#[$m:meta])* $name:ident, $key:literal) => {
        $(#[$m])*
        #[derive(Clone, Debug, PartialEq, Serialize)]
        #[serde(transparent)]
        pub struct $name(pub Value);
        impl<'de> Deserialize<'de> for $name {
            fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
                let v = Value::deserialize(d)?;
                if v.is_null() { return Err(D::Error::custom("null is not accepted; leave the key out")); }
                probe($key, &v).map_err(D::Error::custom)?; Ok(Self(v))
            }
        }
        impl JsonSchema for $name {
            fn schema_name() -> Cow<'static, str> { stringify!($name).into() }
            fn json_schema(_: &mut SchemaGenerator) -> Schema { json_schema!({"x-existing": $key}) }
        }
    };
}
existing!(/// The rules: the complete existing catalog (13 kinds) with typed parameters.
    Rules, "rules");
existing!(/// Window approvals, premises, budgets, public API and module grants, as today.
    Declarations, "declarations");

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub enum Marker { #[serde(rename = "archkeel-contract-6")] V6 }
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub enum LayoutMarker { #[serde(rename = "archkeel-layout-1")] V1 }

macro_rules! node {
    ($(#[$m:meta])* $name:ident { $($extra:tt)* }) => {
        $(#[$m])*
        #[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
        #[serde(deny_unknown_fields)]
        pub struct $name {
            pub schema: Marker,
            pub id: Slug,
            pub responsibilities: Seq<Text, 0, true>,
            #[serde(default, skip_serializing_if = "Option::is_none", deserialize_with = "present")] #[schemars(with = "Seq<Text, 0, true>")]
            pub forbidden_responsibilities: Option<Seq<Text, 0, true>>,
            /// The layer of the component. Kept: `layer_order` (a rule of the catalog) reads it; its own `components` field only names components.
            #[serde(default, skip_serializing_if = "Option::is_none", deserialize_with = "present")] #[schemars(with = "Text")]
            pub layer: Option<Text>,
            #[serde(default, skip_serializing_if = "Option::is_none", deserialize_with = "present")] #[schemars(with = "Vec<Interface>")]
            pub provides: Option<Vec<Interface>>,
            #[serde(default, skip_serializing_if = "Option::is_none", deserialize_with = "present")] #[schemars(with = "Vec<DataType>")]
            pub types: Option<Vec<DataType>>,
            #[serde(default, skip_serializing_if = "Option::is_none", deserialize_with = "present")] #[schemars(with = "Vec<Constant>")]
            pub constants: Option<Vec<Constant>>,
            /// Whole-module ports: a module path that other components may import as a module object (TypeScript forms).
            #[serde(default, skip_serializing_if = "Option::is_none", deserialize_with = "present")] #[schemars(with = "Seq<ModulePath, 1, true>")]
            pub modules: Option<Seq<ModulePath, 1, true>>,
            #[serde(default, skip_serializing_if = "Option::is_none", deserialize_with = "present")] #[schemars(with = "Lifecycle")]
            pub lifecycle: Option<Lifecycle>,
            #[serde(default, skip_serializing_if = "Option::is_none", deserialize_with = "present")] #[schemars(with = "DecidedBy")]
            pub decided_by: Option<DecidedBy>,
            #[serde(default, skip_serializing_if = "Option::is_none", deserialize_with = "present")] #[schemars(with = "Vec<Grant>")]
            pub requires: Option<Vec<Grant>>,
            $($extra)*
        }
    };
}
node!(/// A `.archkeel.json` below the repository root.
    ChildNode {});
node!(/// The `.archkeel.json` at the repository root: adds the measuring area and the rules.
    RootNode {
        #[serde(default, skip_serializing_if = "Option::is_none", deserialize_with = "present")] #[schemars(with = "Scan")]
        pub scan: Option<Scan>,
        #[serde(default, skip_serializing_if = "Option::is_none", deserialize_with = "present")] #[schemars(with = "Rules")]
        pub rules: Option<Rules>,
        #[serde(default, skip_serializing_if = "Option::is_none", deserialize_with = "present")] #[schemars(with = "Declarations")]
        pub declarations: Option<Declarations>,
    });

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)] #[serde(deny_unknown_fields)]
pub struct Position { pub id: Slug, pub x: f64, pub y: f64 }
/// Layout only, in its own file `.archkeel.layout.json` beside the node: outside the revision digest of the contract.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)] #[serde(deny_unknown_fields)]
pub struct LayoutFile { pub schema: LayoutMarker, pub positions: Vec<Position> }

/// The catalog of rule kinds, for the parity run: (kind, required fields, optional fields).
fn catalog() -> Vec<(String, Vec<String>, Vec<String>)> {
    archkeel_contract::rule_forms()
        .map(|f| {
            let kind = serde_json::to_value(&f.kind).unwrap().as_str().unwrap().to_owned();
            (kind, f.required.iter().map(|x| x.to_string()).collect(), f.optional.iter().map(|x| x.to_string()).collect())
        })
        .collect()
}
fn check<T: DeserializeOwned>(text: &str) -> String {
    match serde_json::from_str::<T>(text) { Ok(_) => "ok".into(), Err(e) => format!("err: {e}") }
}
fn main() {
    let args: Vec<String> = std::env::args().collect();
    match args.get(1).map(String::as_str) {
        Some("schema") => {
            let mk = || schemars::generate::SchemaSettings::draft2020_12().into_generator();
            let out = serde_json::json!({
                "root": mk().into_root_schema_for::<RootNode>(), "child": mk().into_root_schema_for::<ChildNode>(), "layout": mk().into_root_schema_for::<LayoutFile>()});
            println!("{}", serde_json::to_string_pretty(&out).unwrap());
        }
        Some("check") => {
            for f in &args[3..] {
                let text = std::fs::read_to_string(f).unwrap();
                let r = match args[2].as_str() { "root" => check::<RootNode>(&text), "layout" => check::<LayoutFile>(&text), _ => check::<ChildNode>(&text) };
                println!("{f}\t{r}");
            }
        }
        Some("nodeschema") => { let g = schemars::generate::SchemaSettings::draft2020_12().into_generator(); println!("{}", serde_json::to_string_pretty(&g.into_root_schema_for::<archkeel_contract::Node>()).unwrap()); }
        Some("rules") => println!("{}", serde_json::to_string_pretty(&catalog()).unwrap()),
        _ => eprintln!("usage: schema | check root|child|layout <file>... | rules"),
    }
}
