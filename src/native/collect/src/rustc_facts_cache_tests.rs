// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

use super::scratch;
#[cfg(unix)]
use super::{channel, diagnostic, fake, project, work_dirs, FAKE_TOOL_LOCK, WORKS};
use crate::{facts_lock, rustc_facts_cache as cache};

#[cfg(unix)]
#[test]
fn driver_revisions_build_in_parallel_and_the_same_revision_waits() {
    use std::os::unix::fs::PermissionsExt;
    use std::sync::mpsc;
    use std::time::{Duration, Instant};

    let _fake_tool_guard = FAKE_TOOL_LOCK.lock().unwrap();
    let dir = scratch("driver-build-concurrency");
    let fake = dir.join("rustup");
    std::fs::write(
        &fake,
        r#"#!/bin/sh
mkdir -p "$CARGO_TARGET_DIR/release"
echo build >> "$CARGO_TARGET_DIR/started"
while [ ! -f "$(dirname "$0")/release" ]; do sleep 0.02; done
printf complete > "$CARGO_TARGET_DIR/release/archkeel-rustc-facts"
"#,
    )
    .unwrap();
    std::fs::set_permissions(&fake, std::fs::Permissions::from_mode(0o755)).unwrap();
    let cache = dir.join("cache");
    let (sent, received) = mpsc::channel();
    let mut threads = Vec::new();
    for sha in ["first", "first", "second"] {
        let fake = fake.clone();
        let cache = cache.clone();
        let sent = sent.clone();
        threads.push(std::thread::spawn(move || {
            let result = crate::rustc_facts::ensure(&fake, "channel", sha, &cache);
            sent.send(result).unwrap();
        }));
    }
    let first = cache.join("channel-first/driver-target/started");
    let second = cache.join("channel-second/driver-target/started");
    let deadline = Instant::now() + Duration::from_secs(10);
    while (!first.is_file() || !second.is_file()) && Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(10));
    }
    let parallel = first.is_file() && second.is_file();
    let unpublished = !cache
        .join("channel-first/target/release/archkeel-rustc-facts")
        .exists();
    let waiting = received.try_recv().is_err();
    std::fs::write(dir.join("release"), b"").unwrap();
    for thread in threads {
        thread.join().unwrap();
    }
    assert!(parallel, "different revisions did not build in parallel");
    assert!(
        unpublished && waiting,
        "a driver was published before its build finished"
    );
    assert_eq!(std::fs::read_to_string(first).unwrap(), "build\n");
    for result in received.try_iter() {
        let binary = result.map_err(|error| diagnostic(&error)).unwrap();
        assert_eq!(std::fs::read(binary).unwrap(), b"complete");
    }
}

#[cfg(unix)]
#[test]
fn published_receipts_survive_a_raw_write_and_work_eviction() {
    let _guard = FAKE_TOOL_LOCK.lock().unwrap();
    let dir = scratch("cache-bound");
    let cache = dir.join("cache");
    let tools = fake(&dir, &WORKS);
    let mut first = None;
    for n in 0..4 {
        let root = dir.join(format!("project-{n}"));
        std::fs::create_dir(&root).unwrap();
        let (manifest, _) = project(&root);
        let made = tools
            .produce(&root, &manifest, &cache)
            .map_err(|e| diagnostic(&e))
            .unwrap();
        if n == 0 {
            let raw = work_dirs(&cache).remove(0).join("default/raw/t-abc.jsonl");
            let published = made.runs[0].dir.join("t-abc.jsonl");
            let text = std::fs::read_to_string(&raw).unwrap();
            std::fs::write(&raw, "a later scan rewrites the raw receipt").unwrap();
            first = Some((raw, published, text));
        }
    }
    assert_eq!(work_dirs(&cache).len(), 3);
    let (raw, published, text) = first.unwrap();
    assert!(!raw.exists());
    assert_eq!(std::fs::read_to_string(published).unwrap(), text);
}

#[test]
fn work_cache_evicts_the_oldest_unused_path() {
    let dir = scratch("cache-lru");
    let paths: Vec<_> = (0..4).map(|n| dir.join(format!("{n}"))).collect();
    for (index, path) in paths.iter().take(3).enumerate() {
        std::fs::create_dir(path).unwrap();
        let file = std::fs::File::create(path.join("last-used")).unwrap();
        let time = std::time::SystemTime::UNIX_EPOCH
            + std::time::Duration::from_secs(u64::try_from(index).unwrap() + 1);
        file.set_times(std::fs::FileTimes::new().set_modified(time))
            .unwrap();
    }
    cache::prepare_work(&paths[0], "identity").unwrap();
    cache::prepare_work(&paths[3], "identity").unwrap();
    cache::prune_work(&paths[3]);
    assert!(paths[0].exists());
    assert!(!paths[1].exists());
    assert!(paths[2].exists());
    assert!(paths[3].exists());
}

#[test]
fn pruning_cannot_remove_a_work_directory_that_another_scan_locks() {
    let dir = scratch("active-work");
    let paths: Vec<_> = (0..4).map(|n| dir.join(format!("{n}"))).collect();
    for path in &paths {
        std::fs::create_dir(path).unwrap();
    }
    let _active = facts_lock::acquire(&cache::lock_path(&paths[0])).unwrap();
    cache::prune_work(&paths[3]);
    assert!(paths[0].is_dir());
    assert_eq!(paths.iter().filter(|path| path.is_dir()).count(), 3);
}

#[cfg(unix)]
#[test]
fn another_driver_reuses_dependencies_after_cleaning_the_workspace() {
    let _guard = FAKE_TOOL_LOCK.lock().unwrap();
    let dir = scratch("new-driver");
    let (manifest, cache) = project(&dir);
    let tools = fake(&dir, &WORKS);
    tools
        .produce(&dir, &manifest, &cache)
        .map_err(|error| error.describe())
        .unwrap();
    let work = work_dirs(&cache).remove(0);
    let scope = work
        .file_name()
        .unwrap()
        .to_str()
        .unwrap()
        .rsplit('-')
        .next()
        .unwrap();
    let donor = work.with_file_name(format!("{}-0000000000000000-{scope}", channel().unwrap()));
    let target = work.join("target");
    std::fs::create_dir_all(&target).unwrap();
    std::fs::write(target.join("workspace-unit"), b"old Cargo output").unwrap();
    std::fs::write(target.join("dependency"), b"cached dependency").unwrap();
    std::fs::write(work.join("default/raw/old.jsonl"), b"old receipt").unwrap();
    std::fs::rename(&work, &donor).unwrap();

    // A donor with the same scope but a different workspace must stay untouched.
    let foreign = work.with_file_name(format!("{}-1111111111111111-{scope}", channel().unwrap()));
    std::fs::create_dir_all(foreign.join("target")).unwrap();
    std::fs::write(foreign.join("identity.sha256"), b"foreign").unwrap();
    std::fs::write(foreign.join("target/dependency"), b"wrong dependency").unwrap();

    std::fs::rename(donor.join("last-used"), foreign.join("last-used")).unwrap();
    assert_eq!(
        cache::donors(&work, channel().unwrap(), scope).first(),
        Some(&foreign)
    );

    let after = tools
        .produce(&dir, &manifest, &cache)
        .map_err(|error| error.describe())
        .unwrap();
    assert_eq!(
        std::fs::read(target.join("dependency")).unwrap(),
        b"cached dependency"
    );
    assert!(foreign.join("target/dependency").is_file());
    assert!(!target.join("workspace-unit").exists());
    assert!(!work.join("default/raw/old.jsonl").exists());
    assert!(after.runs[0].dir.join("t-abc.jsonl").is_file());
}
