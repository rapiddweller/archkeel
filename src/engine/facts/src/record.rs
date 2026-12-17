// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! One source record: the fields that every section shares, and the typed data of its kind.
//!
//! The kind and the data are one value (`FactData`), so a record cannot hold the data of another
//! kind. The wire writes the keys of protocol 9 in this order: `id`, `evidence_class`, `area`,
//! `kind`, `title`, `subjects`, `evidence_ids`, `rule_ids`, `fact_ids`, `provenance`, `data`.
//! `rule_ids` and `provenance` are always empty for a source record, and a decode rejects a
//! value in them.

use std::fmt;
use std::marker::PhantomData;

use schemars::{json_schema, JsonSchema, Schema, SchemaGenerator};
use serde::de::{self, DeserializeSeed, IgnoredAny, MapAccess, Visitor};
use serde::ser::{SerializeMap, Serializer};
use serde::{Deserialize, Deserializer, Serialize};
use serde_json::{json, Value};

use crate::ids::{EvidenceId, FactId};
use crate::vocab::{Area, EvidenceClass, Kind};

/// The kind and the data of the records of one section.
pub trait FactData: Sized + Clone {
    /// The name of the type in the schema.
    const NAME: &'static str;

    /// The closed kind of the record.
    fn kind(&self) -> Kind;

    /// The kind as protocol 9 writes it. Only an analyzer failure differs from `kind`.
    fn wire_kind(&self) -> &str;

    /// The fields that the generic checks read by name (`fields::Fields`).
    fn fields(&self) -> crate::fields::Fields<'_>;

    /// Write the data in the wire form.
    fn serialize_data<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error>;

    /// Read the data of the record that has the protocol 9 kind `kind`.
    fn deserialize_data<'de, D: Deserializer<'de>>(
        kind: &str,
        deserializer: D,
    ) -> Result<Self, D::Error>;

    /// The schema of the kind text and of the data, for each kind of the section.
    fn variants(generator: &mut SchemaGenerator) -> Vec<(Value, Schema)>;
}

/// One fact: its id and its data.
#[derive(Clone, Debug, PartialEq)]
pub struct Record<D> {
    /// The id of the fact.
    pub id: FactId,
    /// How strong the evidence of the fact is.
    pub evidence_class: EvidenceClass,
    /// The area of the work that the fact belongs to.
    pub area: Area,
    /// The short title of the fact.
    pub title: String,
    /// Sorted, as `classified` sorts them.
    pub subjects: Vec<String>,
    /// Sorted, as `classified` sorts them.
    pub evidence_ids: Vec<EvidenceId>,
    /// In the order of the producer: the Python collector does not sort them.
    pub fact_ids: Vec<FactId>,
    /// The data of the fact, by its kind.
    pub data: D,
}

impl<D> Record<D> {
    /// A direct observation with no prerequisite facts.
    pub fn fact(
        id: FactId,
        area: Area,
        title: String,
        subjects: Vec<String>,
        evidence_ids: Vec<EvidenceId>,
        data: D,
    ) -> Self {
        Self {
            id,
            evidence_class: EvidenceClass::Fact,
            area,
            title,
            subjects,
            evidence_ids,
            fact_ids: Vec::new(),
            data,
        }
    }

    /// Borrow the identity used to link this fact to other records.
    pub fn fact_id(&self) -> &FactId {
        &self.id
    }

    /// Inspect the typed observation without changing the record.
    pub fn payload(&self) -> &D {
        &self.data
    }
}

impl<D: FactData> Record<D> {
    /// The kind of the fact, which the data decides.
    pub fn kind(&self) -> Kind {
        self.data.kind()
    }
}

/// The data of a record in the wire form.
struct Data<'a, D>(&'a D);

impl<D: FactData> Serialize for Data<'_, D> {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        self.0.serialize_data(serializer)
    }
}

const EMPTY: [(); 0] = [];

impl<D: FactData> Serialize for Record<D> {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let mut map = serializer.serialize_map(Some(11))?;
        map.serialize_entry("id", &self.id)?;
        map.serialize_entry("evidence_class", &self.evidence_class)?;
        map.serialize_entry("area", &self.area)?;
        map.serialize_entry("kind", self.data.wire_kind())?;
        map.serialize_entry("title", &self.title)?;
        map.serialize_entry("subjects", &self.subjects)?;
        map.serialize_entry("evidence_ids", &self.evidence_ids)?;
        map.serialize_entry("rule_ids", &EMPTY)?;
        map.serialize_entry("fact_ids", &self.fact_ids)?;
        map.serialize_entry("provenance", &EMPTY)?;
        map.serialize_entry("data", &Data(&self.data))?;
        map.end()
    }
}

impl<D: FactData> Record<D> {
    /// The value invariants of one record (AD-406): the checks that no type holds. The decode
    /// makes none of them, and Admission runs them on each record of each reply, from bytes or
    /// typed, in its one validation.
    pub fn invariants(&self) -> Result<(), &'static str> {
        if self.data.kind() == Kind::ExceptionGap && self.area != Area::AnalysisCoverage {
            return Err("an analyzer failure has the area analysis_coverage");
        }
        Ok(())
    }
}

/// Reads the data when the kind is known; the wire of the native collectors writes `kind` first.
struct DataSeed<'k, D> {
    kind: &'k str,
    data: PhantomData<D>,
}

impl<'de, D: FactData> DeserializeSeed<'de> for DataSeed<'_, D> {
    type Value = D;

    fn deserialize<De: Deserializer<'de>>(self, deserializer: De) -> Result<D, De::Error> {
        D::deserialize_data(self.kind, deserializer)
    }
}

/// An empty list: `rule_ids` and `provenance` of a source record.
fn empty<'de, A: MapAccess<'de>>(map: &mut A, key: &str) -> Result<(), A::Error> {
    let items: Vec<IgnoredAny> = map.next_value()?;
    if items.is_empty() {
        Ok(())
    } else {
        Err(de::Error::custom(format!("a source record has no {key}")))
    }
}

struct Fields<D> {
    id: Option<FactId>,
    evidence_class: Option<EvidenceClass>,
    area: Option<Area>,
    kind: Option<String>,
    title: Option<String>,
    subjects: Option<Vec<String>>,
    evidence_ids: Option<Vec<EvidenceId>>,
    fact_ids: Option<Vec<FactId>>,
    data: Option<D>,
    /// The data of a reply that writes `data` before `kind`, such as the sorted Python reply.
    early: Option<Value>,
}

fn missing<T, E: de::Error>(value: Option<T>, name: &'static str) -> Result<T, E> {
    value.ok_or_else(|| de::Error::missing_field(name))
}

impl<D: FactData> Fields<D> {
    fn record<E: de::Error>(self) -> Result<Record<D>, E> {
        let kind = missing(self.kind, "kind")?;
        let data = match (self.data, self.early) {
            (Some(data), _) => data,
            (None, Some(early)) => D::deserialize_data(&kind, early).map_err(E::custom)?,
            (None, None) => return Err(de::Error::missing_field("data")),
        };
        let area = missing(self.area, "area")?;
        // The value invariants of a record are not checked here: `Record::invariants` is their
        // one home, so a typed record that never passes the decode gets them too (AD-406).
        Ok(Record {
            id: missing(self.id, "id")?,
            evidence_class: missing(self.evidence_class, "evidence_class")?,
            area,
            title: missing(self.title, "title")?,
            subjects: missing(self.subjects, "subjects")?,
            evidence_ids: missing(self.evidence_ids, "evidence_ids")?,
            fact_ids: missing(self.fact_ids, "fact_ids")?,
            data,
        })
    }
}

struct RecordVisitor<D>(PhantomData<D>);

/// The keys of a record, read without a copy of the key text.
#[derive(Deserialize)]
#[serde(field_identifier, rename_all = "snake_case")]
enum Key {
    Id,
    EvidenceClass,
    Area,
    Kind,
    Title,
    Subjects,
    EvidenceIds,
    RuleIds,
    FactIds,
    Provenance,
    Data,
}

const FIELDS: &[&str] = &[
    "id",
    "evidence_class",
    "area",
    "kind",
    "title",
    "subjects",
    "evidence_ids",
    "rule_ids",
    "fact_ids",
    "provenance",
    "data",
];

fn set<T, E: de::Error>(slot: &mut Option<T>, value: T, name: &'static str) -> Result<(), E> {
    if slot.replace(value).is_some() {
        return Err(de::Error::duplicate_field(name));
    }
    Ok(())
}

impl<'de, D: FactData> Visitor<'de> for RecordVisitor<D> {
    type Value = Record<D>;

    fn expecting(&self, formatter: &mut fmt::Formatter) -> fmt::Result {
        formatter.write_str("a source record")
    }

    fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Record<D>, A::Error> {
        let mut fields = Fields::<D> {
            id: None,
            evidence_class: None,
            area: None,
            kind: None,
            title: None,
            subjects: None,
            evidence_ids: None,
            fact_ids: None,
            data: None,
            early: None,
        };
        while let Some(key) = map.next_key::<Key>()? {
            match key {
                Key::Id => set(&mut fields.id, map.next_value()?, "id")?,
                Key::EvidenceClass => {
                    set(
                        &mut fields.evidence_class,
                        map.next_value()?,
                        "evidence_class",
                    )?;
                }
                Key::Area => set(&mut fields.area, map.next_value()?, "area")?,
                Key::Kind => set(&mut fields.kind, map.next_value()?, "kind")?,
                Key::Title => set(&mut fields.title, map.next_value()?, "title")?,
                Key::Subjects => set(&mut fields.subjects, map.next_value()?, "subjects")?,
                Key::EvidenceIds => {
                    set(&mut fields.evidence_ids, map.next_value()?, "evidence_ids")?;
                }
                Key::FactIds => set(&mut fields.fact_ids, map.next_value()?, "fact_ids")?,
                Key::RuleIds => empty(&mut map, "rule_ids")?,
                Key::Provenance => empty(&mut map, "provenance")?,
                Key::Data => match fields.kind.as_deref() {
                    Some(kind) => {
                        let seed = DataSeed::<D> {
                            kind,
                            data: PhantomData,
                        };
                        set(&mut fields.data, map.next_value_seed(seed)?, "data")?;
                    }
                    None => set(&mut fields.early, map.next_value()?, "data")?,
                },
            }
        }
        fields.record()
    }
}

impl<'de, D: FactData> Deserialize<'de> for Record<D> {
    fn deserialize<De: Deserializer<'de>>(deserializer: De) -> Result<Self, De::Error> {
        deserializer.deserialize_struct("Record", FIELDS, RecordVisitor(PhantomData))
    }
}

impl<D: FactData> JsonSchema for Record<D> {
    fn schema_name() -> std::borrow::Cow<'static, str> {
        format!("Record_{}", D::NAME).into()
    }

    fn json_schema(generator: &mut SchemaGenerator) -> Schema {
        let kinds: Vec<Value> = D::variants(generator)
            .into_iter()
            .map(|(kind, data)| {
                json!({"properties": {"kind": kind, "data": data}, "required": ["kind", "data"]})
            })
            .collect();
        let empty = json!({"type": "array", "maxItems": 0});
        json_schema!({
            "type": "object",
            "properties": {
                "id": generator.subschema_for::<FactId>(),
                "evidence_class": generator.subschema_for::<EvidenceClass>(),
                "area": generator.subschema_for::<Area>(),
                "kind": {"type": "string"},
                "title": {"type": "string"},
                "subjects": {"type": "array", "items": {"type": "string"}},
                "evidence_ids": generator.subschema_for::<Vec<EvidenceId>>(),
                "rule_ids": empty,
                "fact_ids": generator.subschema_for::<Vec<FactId>>(),
                "provenance": empty,
                "data": {"type": "object"},
            },
            "required": FIELDS,
            "additionalProperties": false,
            "oneOf": kinds,
        })
    }
}

#[cfg(test)]
#[path = "../tests/unit/record_tests.rs"]
mod tests;
