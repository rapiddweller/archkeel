// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The one text of the 4.x migration step. Collect and Core both put it into a refusal.

/// What a 4.x repository needs to read when the 5.0 contract is missing or its key is retired.
pub const MIGRATION_HINT: &str =
    "a 4.x contract file such as `architecture-contract.json` is not read and no \
     command converts it: see https://github.com/rapiddweller/archkeel/blob/main/docs/\
     migration-4-to-5.md#7-migrate-a-4x-contract-architecture-contractjson";
