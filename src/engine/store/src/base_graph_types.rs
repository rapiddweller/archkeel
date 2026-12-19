// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Typed row payloads for Base graph, source-location, and system-map tables.

/// Row in `topology_target_hold`.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct TopologyTargetHoldRow {
    /// Zero-based sequence index.
    pub seq: i64,
    /// Fact identifier held for missing target.
    pub fact_id: String,
    /// Source module identifier.
    pub source: String,
    /// Optional collector part identifier.
    pub part: Option<String>,
    /// Total evidence site count before truncation.
    pub evidence_total: i64,
    /// Non-zero when `evidence_json` was truncated.
    pub evidence_truncated: i64,
    /// JSON array of bounded evidence entries.
    pub evidence_json: String,
}

/// Row in `system_map_edge`.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct SystemMapEdgeRow {
    /// Zero-based sequence index.
    pub seq: i64,
    /// Source component identifier.
    pub source: String,
    /// Target component or unresolved target identifier.
    pub target: Option<String>,
    /// Projected edge kind word.
    pub kind: RelationKind,
    /// Edge resolution word (`local`, `external`, `unknown`, etc.).
    pub resolution: RelationResolution,
    /// Aggregated edge weight count.
    pub count: i64,
    /// Whether this edge aggregates multiple sites or requires expandability.
    pub aggregate: bool,
    /// Deterministic relation record identifier for both aggregate and non-aggregate edges.
    pub relation_id: String,
    /// Deterministic aggregate edge identifier (empty when non-aggregate).
    pub aggregate_id: String,
    /// Optional origin descriptor (`module`, `component`, etc.).
    pub origin: Option<String>,
    /// Optional readable source component display label.
    pub source_name: Option<String>,
    /// Optional readable target component display label.
    pub target_name: Option<String>,
}

/// Row in `source_file`.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct SourceFileRow {
    /// Surrogate primary key referenced by `location.file_id`.
    pub file_id: i64,
    /// Unique repository-relative path.
    pub path: String,
    /// Optional hex file content digest.
    pub digest: Option<String>,
    /// Optional collection status word.
    pub status: Option<String>,
    /// Optional collection status reason.
    pub reason: Option<String>,
}

/// Row in `location`.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct LocationRow {
    /// Surrogate primary key referenced by `element.source_loc_id`, `relation.loc_id`, and `relation_evidence.loc_id`.
    pub loc_id: i64,
    /// Deterministic `sha256_hex(json([path, line]))` reference identifier.
    pub ref_id: String,
    /// Foreign key into `source_file.file_id`.
    pub file_id: i64,
    /// 1-based start line number.
    pub line: i64,
    /// Optional 1-based end line number.
    pub end_line: Option<i64>,
    /// Optional 1-based start column number.
    pub col: Option<i64>,
}

/// Row in slim `element`.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct ElementRow {
    /// Unique element record key (`system:root`, `component:...`, `module:...`, etc.).
    pub id: String,
    /// Short element name.
    pub name: String,
    /// Element kind (`system`, `component`, `module`, `package`, `symbol`, etc.).
    pub kind: String,
    /// Parent element record key (empty string at root).
    pub parent: String,
    /// Optional collector part identifier.
    pub part: Option<String>,
    /// Optional primary language word.
    pub language: Option<String>,
    /// Optional repository-relative file path.
    pub path: Option<String>,
    /// Optional fact identifier.
    pub fact_id: Option<String>,
    /// Optional foreign key into `location.loc_id` for declaration origin.
    pub source_loc_id: Option<i64>,
    /// Optional 1-based body end line.
    pub body_end_line: Option<i64>,
    /// Whether this element represents test code.
    pub is_test: Option<bool>,
    /// Optional assigned contract layer name.
    pub layer: Option<String>,
    /// Optional component ownership descriptor.
    pub ownership: Option<String>,
    /// Slimmed JSON object retaining non-stripped element fields.
    pub body: String,
}

// Keep the SQLite spelling and the schema export on the same exhaustive list.
macro_rules! relation_words {
    ($name:ident { $($variant:ident => $word:literal),+ $(,)? }) => {
        #[doc = concat!("Closed ", stringify!($name), " vocabulary for Base and Code rows.")]
        #[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
        pub enum $name {
            $(#[doc = $word] $variant,)+
        }
        impl $name {
            pub(crate) const WORDS: &'static [&'static str] = &[$($word),+];

            /// Return the stable SQLite spelling.
            pub const fn as_str(self) -> &'static str {
                match self { $(Self::$variant => $word,)+ }
            }
        }
        impl TryFrom<&str> for $name {
            type Error = crate::StoreError;
            fn try_from(value: &str) -> Result<Self, Self::Error> {
                match value {
                    $($word => Ok(Self::$variant),)+
                    _ => Err(crate::StoreError::InvalidInput(format!(
                        "unknown {}: {value}", stringify!($name)
                    ))),
                }
            }
        }
    };
}

relation_words! {
    RelationKind {
        Requires => "requires",
        Interface => "interface",
        Import => "import",
        ImportSite => "import_site",
        Call => "call",
        SourceCall => "source_call",
        InferredReceiver => "inferred_receiver",
    }
}

relation_words! {
    RelationResolution {
        Resolved => "resolved",
        PartiallyResolved => "partially_resolved",
        Unresolved => "unresolved",
        Unknown => "unknown",
        Decided => "decided",
        Local => "local",
        External => "external",
        Builtin => "builtin",
        Candidate => "candidate",
        Declared => "declared",
        SourceCandidate => "source_candidate",
    }
}

/// A relation in Base or Code.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct RelationRow {
    /// Unique relation record key.
    pub id: String,
    /// Source element record key.
    pub source: String,
    /// Optional target element or external symbol key.
    pub target: Option<String>,
    /// Relation kind word (`requires`, `import`, `import_site`, `call`, etc.).
    pub kind: RelationKind,
    /// Optional collector part identifier.
    pub part: Option<String>,
    /// Optional resolution state word.
    pub resolution: Option<RelationResolution>,
    /// Optional fact identifier.
    pub fact_id: Option<String>,
    /// Optional model edge identifier.
    pub edge_id: Option<String>,
    /// Optional primary evidence `location.loc_id`.
    pub loc_id: Option<i64>,
    /// Multiplicity count of underlying occurrences, if known.
    pub count: Option<i64>,
    /// Number of linked `relation_evidence` rows.
    pub evidence_count: i64,
    /// Whether origin attribution for this relation is incomplete.
    pub origin_incomplete: bool,
    /// Optional display name for `source`.
    pub source_name: Option<String>,
    /// Optional display name for `target`.
    pub target_name: Option<String>,
    /// Slimmed JSON object retaining non-stripped relation fields.
    pub body: String,
}

/// Row in `relation_evidence`.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct RelationEvidenceRow {
    /// Foreign relation record key (`relation.id`).
    pub relation_id: String,
    /// Zero-based sequence index within `relation_id`.
    pub seq: i64,
    /// Referenced `location.loc_id`.
    pub loc_id: i64,
    /// Optional role label (`declaration`, `site`, etc.).
    pub role: Option<String>,
    /// Optional provenance part identifier.
    pub part: Option<String>,
    /// Optional collector evidence identifier (`EVD-...`).
    pub evidence_id: Option<String>,
}
