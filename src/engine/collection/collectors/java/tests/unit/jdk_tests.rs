// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

use super::{find_in, numbers, Jdk};
use std::path::{Path, PathBuf};

fn install(home: &Path, image: &str, version: &str) -> PathBuf {
    let image = home.join(image);
    std::fs::create_dir_all(image.parent().unwrap()).unwrap();
    std::fs::write(&image, "image").unwrap();
    let release = format!("IMPLEMENTOR=\"X\"\nJAVA_VERSION=\"{version}\"\n");
    std::fs::write(home.join("release"), release).unwrap();
    image
}

#[test]
fn java_home_wins_and_else_the_newest_jdk_of_the_known_folders() {
    let root = tempfile::tempdir().unwrap();
    let home = root.path().join("home");
    let folder = root.path().join("jvm");
    let old = install(&home, "jre/lib/rt.jar", "1.8.0_402");
    install(&folder.join("a"), "lib/modules", "9.0.4");
    let new = install(&folder.join("b.jdk/Contents/Home"), "lib/modules", "17.0.2");
    std::fs::create_dir_all(folder.join("empty")).unwrap();
    let folders = [root.path().join("absent"), folder];
    let jdk = |version: &str, image| {
        let version = version.to_owned();
        Some(Jdk { version, image })
    };
    assert_eq!(find_in(Some(&home), &folders), jdk("1.8.0_402", old));
    assert_eq!(find_in(None, &folders), jdk("17.0.2", new.clone()));
    // A home without a class image is no JDK.
    assert_eq!(find_in(Some(root.path()), &folders), jdk("17.0.2", new));
    assert_eq!(find_in(None, &[]), None);
    assert!(numbers("1.8.0_402") < numbers("9.0.4"));
}
