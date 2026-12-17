// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

/// The collector reads the root node under the name that the contract crate gives it (one name, two crates).
#[test]
fn the_collector_and_the_contract_crate_name_one_root_node() {
    assert_eq!(
        archkeel_runner::LanguagePrepared::contract_file(),
        archkeel_contract::policy::NODE_FILE
    );
}
