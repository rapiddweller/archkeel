// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

use super::{find_in, numbers, Jdk, FOLDERS};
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
    let project = root.path().join("project");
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
    assert_eq!(
        find_in(&project, Some(&home), &folders),
        jdk("1.8.0_402", old)
    );
    assert_eq!(
        find_in(&project, None, &folders),
        jdk("17.0.2", new.clone())
    );
    // A home without a class image is no JDK.
    assert_eq!(
        find_in(&project, Some(root.path()), &folders),
        jdk("17.0.2", new)
    );
    assert_eq!(find_in(&project, None, &[]), None);
    assert!(numbers("1.8.0_402") < numbers("9.0.4"));
}

#[test]
fn the_project_never_supplies_the_jdk() {
    assert!(FOLDERS.iter().all(|folder| Path::new(folder).is_absolute()));
    let place = tempfile::tempdir().unwrap();
    let place = std::fs::canonicalize(place.path()).unwrap();
    let project = place.join("project");
    let folders = [project.join("C:/Program Files/Java")];
    let planted = folders[0].join("probe");
    install(&planted, "lib/modules", "99");
    assert_eq!(find_in(&project, Some(&planted), &folders), None);
    // A path that leaves the project and enters it again is still in it.
    let detour = place.join("project/../project/C:/Program Files/Java/probe");
    assert_eq!(find_in(&project, Some(&detour), &[]), None);
    #[cfg(unix)]
    {
        let link = place.join("link");
        std::os::unix::fs::symlink(&planted, &link).unwrap();
        assert_eq!(find_in(&project, Some(&link), &[]), None);
    }
    // The same JDK is good for another project, but not by a relative path.
    let other = place.join("other");
    assert!(find_in(&other, None, &folders).is_some());
    let up = std::env::current_dir().unwrap().components().count() - 1;
    let relative: PathBuf = std::iter::repeat_n("..", up).collect();
    let relative = relative.join(folders[0].strip_prefix("/").unwrap_or(&folders[0]));
    #[cfg(unix)]
    assert!(relative.is_dir());
    assert_eq!(find_in(&other, None, &[relative]), None);
}
