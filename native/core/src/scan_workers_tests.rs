// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

use std::fs;
use std::path::Path;

/// The core finds its workers next to its own executable, and a test executable lives in `deps/`. `make
/// native-test` builds the workers and links them there; a plain `cargo test -p archkeel-core` does not, and
/// every scan test then fails with "No such file" (#2151). Build missing workers and check each
/// worker against the checkout before the first scan.
pub(super) fn ensure() {
    static ONCE: std::sync::Once = std::sync::Once::new();
    ONCE.call_once(|| {
        let exe = std::env::current_exe().unwrap();
        let deps = exe.parent().unwrap();
        let profile = deps.parent().unwrap();
        let workers = crate::worker_paths(deps);
        let native = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
        if workers.iter().any(|worker| !worker.exists()) {
            build_workers(&native, profile, &workers);
        }
        archkeel_build_support::check_tree(&native, &workers, env!("ARCHKEEL_CODE_DIGEST"))
            .expect("worker build identity check failed; run `make native-test` for this checkout");
    });
}

fn build_workers(native: &Path, profile: &Path, workers: &[std::path::PathBuf]) {
    let mut build = std::process::Command::new("cargo");
    build.args(["build", "--locked", "-p", "archkeel-rust-collector"]);
    build.args(["-p", "archkeel-typescript-collector", "--target-dir"]);
    build.arg(profile.parent().unwrap());
    build.current_dir(native);
    if profile.file_name().is_some_and(|dir| dir == "release") {
        build.arg("--release");
    }
    assert!(
        build.status().unwrap().success(),
        "cargo build of the workers failed"
    );
    for worker in workers {
        let built = profile.join(worker.file_name().unwrap());
        let _ = fs::remove_file(worker);
        #[cfg(unix)]
        std::os::unix::fs::symlink(built, worker).unwrap();
        #[cfg(not(unix))]
        fs::copy(built, worker).unwrap();
    }
}
