// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The engine frame uses the evaluator's verdict type for its status and rules.

pub use archkeel_eval::Conformity as Status;

pub(crate) type RuleVerdict = Status;
