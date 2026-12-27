// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The collector wire that every native Archkeel collector shares.
//!
//! Admission stays the trust boundary: `archkeel-admission` validates each reply (`ingest_reply`,
//! `ingest_typed`).

#![forbid(unsafe_code)]
// AD-327: a public item that no other crate can reach is a lie in a library.
#![deny(unreachable_pub)]

mod pieces;
pub mod request;
pub mod stream;
pub mod typed;
pub mod worker;
