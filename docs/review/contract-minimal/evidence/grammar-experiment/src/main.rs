//! The proposed grammar of `.archkeel.json` as Rust types. `schema root|child` prints the JSON Schema that schemars generates.
//! `check root|child <file>...` reads each file with serde and prints `ok` or the first error.
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

const SLUG: &str = r"^[a-z0-9][a-z0-9_-]*$";

macro_rules! text {
    ($(#[$m:meta])* $name:ident, $pattern:expr) => {
        $(#[$m])*
        #[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
        #[serde(transparent)]
        pub struct $name(#[schemars(regex(pattern = $pattern))] String);
    };
}
text!(/// A lower-case identifier of a component, interface, operation or type.
    Slug, r"^[a-z0-9][a-z0-9_-]*$");
text!(/// A name in code.
    Identifier, r"^[A-Za-z_][A-Za-z0-9_]*$");
text!(/// Free text that is not blank.
    Text, r"\S");
text!(/// `interface-id.operation-id`, local to the provider of a grant.
    OperationRef, r"^[a-z0-9][a-z0-9_-]*\.[a-z0-9][a-z0-9_-]*$");
text!(/// An authorized public code name: `crate:Name` or `crate.module:Name`. The colon is required: a bare definition path is no public name.
    PublicName, r"^[A-Za-z_][A-Za-z0-9_]*(\.[A-Za-z_][A-Za-z0-9_]*)*:[A-Za-z_][A-Za-z0-9_]*$");
text!(/// A path below the repository root.
    SafePath, r"^(?!/)(?!.*\.\.)[A-Za-z0-9_./@-]+$");
text!(/// A builtin name or a declared type: `id` (this component) or `component.id`.
    TypeName, r"^[a-z0-9][a-z0-9_-]*(\.[a-z0-9][a-z0-9_-]*)?$");

#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Language { Rust, Python, Typescript, Dart }

/// The compact declared type form. A bare name is a builtin (`bool integer number text bytes unit`) or a declared type.
/// No source text, no observed id, no evidence, no internal definition path.
#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(untagged)]
pub enum TypeExpr {
    Name(TypeName),
    Optional(Optional),
    List(List),
    Map(Map),
    Result(ResultOf),
    Tuple(Tuple),
}
#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Optional { pub optional: Box<TypeExpr> }
#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct List { pub list: Box<TypeExpr> }
#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Map { pub map: (Box<TypeExpr>, Box<TypeExpr>) }
#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ResultOf { pub result: (Box<TypeExpr>, Box<TypeExpr>) }
#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Tuple { #[schemars(length(min = 2))] pub tuple: Vec<TypeExpr> }

/// The only link from a design element to code: the authorized public name. No path.
#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Binding { pub language: Language, pub name: PublicName }

#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Parameter { pub name: Identifier, #[serde(rename = "type")] pub ty: TypeExpr }

#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Operation {
    pub id: Slug,
    pub name: Identifier,
    /// Absent together with `returns`: the signature is not declared (a rule that cannot be checked: UNSUPPORTED).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub parameters: Option<Vec<Parameter>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub returns: Option<TypeExpr>,
    /// Only when `returns` does not describe the error (not a `result`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(length(min = 1))]
    pub errors: Option<Vec<TypeExpr>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub binding: Option<Binding>,
}

#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Interface { pub id: Slug, pub name: Identifier, #[schemars(length(min = 1))] pub operations: Vec<Operation> }

#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Field { pub name: Identifier, #[serde(rename = "type")] pub ty: TypeExpr }

/// A public export that is not callable: authorized explicitly. The kind decides which keys exist.
#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum DataType {
    Record { id: Slug, name: Identifier, #[schemars(length(min = 1))] fields: Vec<Field>, #[serde(default, skip_serializing_if = "Option::is_none")] binding: Option<Binding> },
    Enumeration { id: Slug, name: Identifier, #[schemars(length(min = 1))] values: Vec<Identifier>, #[serde(default, skip_serializing_if = "Option::is_none")] binding: Option<Binding> },
    Opaque { id: Slug, name: Identifier, #[serde(default, skip_serializing_if = "Option::is_none")] binding: Option<Binding> },
}

/// MAY USE. The only statement that allows a dependency.
#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Grant {
    pub component: Slug,
    pub rationale: Text,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(length(min = 1))]
    pub through: Option<Vec<OperationRef>>,
}

/// NEEDS BY DESIGN. Grants nothing: it has no permission field.
#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Need {
    pub provider: Slug,
    pub interface: Slug,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(length(min = 1))]
    pub operations: Option<Vec<Slug>>,
    pub rationale: Text,
}

#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Position { pub id: Slug, pub x: f64, pub y: f64 }
/// Layout only. It changes no relation, permission or verdict.
#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Presentation { pub positions: Vec<Position> }

/// The measuring area. It is not ownership.
#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Scan { pub language: Language, #[schemars(length(min = 1))] pub roots: Vec<SafePath>, pub namespace: Text, #[serde(default, skip_serializing_if = "Option::is_none")] pub tsconfig: Option<SafePath> }

#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum RuleKind { CompleteRequires, InterfaceBoundary, NoComponentCycles }
#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Rule { pub id: Slug, pub kind: RuleKind, pub rationale: Text, #[serde(default, skip_serializing_if = "Option::is_none")] pub provenance: Option<Vec<Text>> }

#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
pub enum Marker { #[serde(rename = "archkeel-contract-5")] V5 }

macro_rules! node {
    ($(#[$m:meta])* $name:ident { $($extra:tt)* }) => {
        $(#[$m])*
        #[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
        #[serde(deny_unknown_fields)]
        pub struct $name {
            pub schema: Marker,
            pub id: Slug,
            pub responsibilities: Vec<Text>,
            #[serde(default, skip_serializing_if = "Option::is_none")]
            pub forbidden_responsibilities: Option<Vec<Text>>,
            #[serde(default, skip_serializing_if = "Option::is_none")]
            pub layer: Option<Text>,
            #[serde(default, skip_serializing_if = "Option::is_none")]
            pub provides: Option<Vec<Interface>>,
            #[serde(default, skip_serializing_if = "Option::is_none")]
            pub types: Option<Vec<DataType>>,
            #[serde(default, skip_serializing_if = "Option::is_none")]
            pub requires: Option<Vec<Grant>>,
            #[serde(default, skip_serializing_if = "Option::is_none")]
            pub required_interfaces: Option<Vec<Need>>,
            #[serde(default, skip_serializing_if = "Option::is_none")]
            pub scan: Option<Scan>,
            #[serde(default, skip_serializing_if = "Option::is_none")]
            pub presentation: Option<Presentation>,
            $($extra)*
        }
    };
}
node!(/// A `.archkeel.json` below the repository root.
    ChildNode {});
node!(/// The `.archkeel.json` at the repository root.
    RootNode {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub rules: Option<Vec<Rule>>,
        /// LEGACY, not modelled here: premises, window patterns and budgets, which Eval reads. Kept opaque so that the proposal drops no existing input.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub declarations: Option<serde_json::Map<String, serde_json::Value>>,
    });

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let _ = SLUG;
    match args.get(1).map(String::as_str) {
        Some("schema") => {
            let root = schemars::schema_for!(RootNode);
            let child = schemars::schema_for!(ChildNode);
            println!("{}", serde_json::to_string_pretty(&serde_json::json!({"root": root, "child": child})).unwrap());
        }
        Some("check") => {
            let root = args[2] == "root";
            for f in &args[3..] {
                let text = std::fs::read_to_string(f).unwrap();
                let r: Result<(), String> = if root {
                    serde_json::from_str::<RootNode>(&text).map(|_| ()).map_err(|e| e.to_string())
                } else {
                    serde_json::from_str::<ChildNode>(&text).map(|_| ()).map_err(|e| e.to_string())
                };
                println!("{}\t{}", f, match r { Ok(()) => "ok".to_string(), Err(e) => format!("err: {e}") });
            }
        }
        _ => eprintln!("usage: schema | check root|child <file>..."),
    }
}
