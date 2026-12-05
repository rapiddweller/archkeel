# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT

"""An erased pointer does not move a written type door to its caller."""

import subprocess

import pytest
from core_support import runtime_status
from rust_repository import repository, rule, validate
from rustc_dev_support import needs_rustc_dev

pytestmark = needs_rustc_dev

SOURCE = "native.app.caller"
TARGET = "native.app.item"
RULE = rule(
    "NO-ERASED-DROP",
    "forbidden_dependency",
    source=SOURCE,
    target=TARGET,
    include_type_checking=True,
)
BRIDGE_RULE = rule(
    "NO-BRIDGE-TO-ITEM",
    "forbidden_dependency",
    source="native.app.bridge",
    target=TARGET,
    include_type_checking=True,
)


@pytest.mark.parametrize(
    ("external_pointer", "caller_pointer"),
    [
        ("*mut core::ffi::c_void", "*mut core::ffi::c_void"),
        ("*const core::ffi::c_void", "*const core::ffi::c_void"),
        ("*mut Opaque", "*mut base_crate::Opaque"),
        ("*mut ()", "*mut ()"),
    ],
    ids=["mut-c-void", "const-c-void", "alias-c-void", "unit-control"],
)
def test_erased_pointer_round_trip_keeps_the_type_door(
    tmp_path, release_core, monkeypatch, external_pointer, caller_pointer
):
    monkeypatch.setenv("ARCHKEEL_FACTS_CACHE", str(tmp_path / "facts"))
    root = repository(
        tmp_path / "repo",
        release_core,
        files={
            "crates/base/src/lib.rs": "pub type Opaque = core::ffi::c_void;\n"
            f'pub extern "C" fn round_trip(ptr: {external_pointer}) -> {external_pointer} '
            "{ ptr }\n",
            "crates/app/src/lib.rs": """pub mod caller;
mod bridge;
pub mod item;
#[test]
fn the_round_trip_drops_the_value() {
    caller::run();
    assert_eq!(item::drops(), 1);
}
""",
            "crates/app/src/caller.rs": f"""pub fn run() {{
    let value: {caller_pointer} = crate::bridge::allocate();
    let returned = base_crate::round_trip(value);
    unsafe {{ crate::bridge::reclaim(returned) }};
}}
""",
            "crates/app/src/bridge.rs": f"""pub fn allocate() -> {caller_pointer} {{
    Box::into_raw(Box::new(crate::item::Payload(1))) as {caller_pointer}
}}
pub unsafe fn reclaim(ptr: {caller_pointer}) {{
    // The round trip returns the allocation from `allocate`.
    drop(unsafe {{ Box::from_raw(ptr as *mut crate::item::Payload) }});
}}
""",
            "crates/app/src/item.rs": """use std::sync::atomic::{AtomicUsize, Ordering};
static DROPS: AtomicUsize = AtomicUsize::new(0);
pub struct Payload(pub u8);
impl Drop for Payload {
    fn drop(&mut self) { DROPS.fetch_add(usize::from(self.0), Ordering::Relaxed); }
}
pub fn drops() -> usize { DROPS.load(Ordering::Relaxed) }
""",
        },
        rules=(RULE, BRIDGE_RULE),
        type_reach=True,
    )
    subprocess.run(
        [
            "cargo",
            "test",
            "--offline",
            "--locked",
            "--jobs",
            "2",
            "-p",
            "app",
            "--target-dir",
            str(tmp_path / "oracle-target"),
        ],
        cwd=root / "crates",
        capture_output=True,
        check=True,
    )
    frame = validate(root)["frame"]
    # AD-2260 rule 2: the destructor belongs to Payload, which bridge names.
    assert runtime_status(frame, RULE["id"]) == "PASS", frame["collection_gaps"]
    assert runtime_status(frame, BRIDGE_RULE["id"]) == "FAIL", frame["collection_gaps"]
