// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Bind a written call only when the compiler configurations agree on its declaration.

use serde_json::Value;

pub(crate) struct Declaration {
    pub(crate) file: String,
    pub(crate) module: String,
    pub(crate) line: i64,
    pub(crate) column: i64,
    pub(crate) receiver_module: String,
    pub(crate) receiver_name: String,
}

impl Declaration {
    pub(crate) fn identity(&self) -> (&str, &str, i64, i64, &str, &str) {
        (
            &self.file,
            &self.module,
            self.line,
            self.column,
            &self.receiver_module,
            &self.receiver_name,
        )
    }
}

pub(crate) struct WrittenCall {
    pub(crate) module: String,
    pub(crate) file: String,
    pub(crate) line: i64,
    pub(crate) column: i64,
    pub(crate) test: bool,
    pub(crate) declaration: Option<Declaration>,
}

impl WrittenCall {
    pub(super) fn read(record: &Value, names: &[String], test: bool) -> Option<Self> {
        let text = |id: &Value| names.get(usize::try_from(id.as_u64()?).ok()?).cloned();
        let [file, module, receiver_module, receiver_name, site] =
            record.get("declaration")?.as_array()?.as_slice()
        else {
            return None;
        };
        let declaration = if file.is_null() && module.is_null() && site.is_null() {
            None
        } else {
            Some(Declaration {
                file: text(file)?,
                module: text(module)?,
                line: site.get("line")?.as_i64()?,
                column: site.get("col")?.as_i64()?,
                receiver_module: text(receiver_module)?,
                receiver_name: text(receiver_name)?,
            })
        };
        Some(Self {
            module: text(record.get("from")?)?.replace("::", "."),
            file: text(record.get("file")?)?,
            line: record.get("line")?.as_i64()?,
            column: record.get("col")?.as_i64()?,
            test,
            declaration,
        })
    }
}
