// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Record the build identity and the atomic widths of the collector target.

fn main() -> Result<(), std::env::VarError> {
    archkeel_build_support::emit();
    let widths = std::env::var("CARGO_CFG_TARGET_HAS_ATOMIC")?;
    println!("cargo:rustc-env=ARCHKEEL_TARGET_HAS_ATOMIC={widths}");
    Ok(())
}
