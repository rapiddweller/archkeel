// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! How a field was written in a document: missing, null or a value.

use crate::json::{field, Json, Object};
use crate::node::FieldPresence;

pub(crate) fn field_presence(item: &Object, name: &str) -> FieldPresence {
    match field(item, name) {
        None => FieldPresence::Missing,
        Some(Json::Null) => FieldPresence::Null,
        Some(_) => FieldPresence::Value,
    }
}
