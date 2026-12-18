use super::*;
use serde_json::json;

#[test]
fn patch_needs_a_unique_resolved_scanned_member() {
    let app = std::env::current_dir().unwrap().canonicalize().unwrap();
    let base = app.join("src").canonicalize().unwrap();
    let app_dir = app.to_string_lossy().replace('\\', "/");
    let base_dir = base.to_string_lossy().replace('\\', "/");
    let dirs = BTreeMap::from([
        (app_dir.clone(), BTreeSet::new()),
        (base_dir, BTreeSet::new()),
    ]);
    let names = BTreeSet::from(["base".to_owned()]);
    let cx = Cx {
        production: true,
        dirs: &dirs,
        names: &names,
        build: false,
    };
    let full = json!({
        "workspace_members": ["app", "base"],
        "packages": [
            {"id":"app", "name":"app", "manifest_path":app.join("Cargo.toml"),
             "dependencies":[{"name":"base"}]},
            {"id":"base", "name":"base", "manifest_path":base.join("Cargo.toml")}
        ],
        "resolve":{"nodes":[{"id":"app", "deps":[{"pkg":"base"}]},
                              {"id":"base", "deps":[]}]}
    });
    let held = |metadata: &Value| by_graph(metadata, &app, &cx);
    assert!(!held(&full).contains(&app_dir));
    check_registry_route(full.clone(), &app, &app_dir, &cx);
    check_missing_nodes(full, &app_dir, held);
}

fn check_registry_route(mut full: Value, app: &Path, app_dir: &str, cx: &Cx) {
    let held = |metadata: &Value| by_graph(metadata, app, cx);
    full["packages"]
        .as_array_mut()
        .unwrap()
        .push(json!({"id":"ext", "name":"ext", "source":"registry+test"}));
    full["resolve"]["nodes"][0]["deps"] = json!([{"pkg":"base"}, {"pkg":"ext"}]);
    assert!(held(&full).contains(app_dir));
    full["resolve"]["nodes"]
        .as_array_mut()
        .unwrap()
        .push(json!({"id":"ext", "deps":[]}));
    assert!(!held(&full).contains(app_dir));
    full["resolve"]["nodes"][2]["deps"] = json!([{"pkg":"base"}]);
    assert!(held(&full).contains(app_dir));
    full["resolve"]["nodes"][0]["deps"][1]["dep_kinds"] = json!([{"kind":"dev"}]);
    assert!(!held(&full).contains(app_dir));
    assert!(by_graph(
        &full,
        app,
        &Cx {
            production: false,
            ..*cx
        }
    )
    .contains(app_dir));
    full["resolve"]["nodes"][0]["deps"][1]["dep_kinds"] = json!([{"kind":"dev"},{"kind":null}]);
    assert!(held(&full).contains(app_dir));
}

fn check_missing_nodes(mut full: Value, app_dir: &str, held: impl Fn(&Value) -> BTreeSet<String>) {
    let node = full["resolve"]["nodes"][0].clone();
    full["resolve"]["nodes"].as_array_mut().unwrap().push(node);
    assert!(held(&full).contains(app_dir));
    full["resolve"]["nodes"].as_array_mut().unwrap().pop();
    full["resolve"]["nodes"][0]
        .as_object_mut()
        .unwrap()
        .remove("deps");
    assert!(held(&full).contains(app_dir));
    full["resolve"]["nodes"][0]["deps"] = json!([{"pkg":"base"}, {}]);
    assert!(held(&full).contains(app_dir));
    full["resolve"]["nodes"][0]["deps"] = json!([{"pkg":"base"}, {"pkg":"unnamed"}]);
    full["packages"]
        .as_array_mut()
        .unwrap()
        .push(json!({"id":"unnamed"}));
    assert!(held(&full).contains(app_dir));
    full["packages"][0]["dependencies"][0]["path"] = Value::Null;
    full["resolve"]["nodes"][0]["deps"] = json!([]);
    assert!(held(&full).contains(app_dir));
    full["resolve"]["nodes"][0]["deps"] = json!([{"pkg":"other"}]);
    assert!(held(&full).contains(app_dir));
    full["resolve"]["nodes"][0]["deps"] = json!([{"pkg":"base"}]);
    full["workspace_members"] = json!(["app"]);
    assert!(held(&full).contains(app_dir));
    full["workspace_members"] = json!(["app", "base"]);
    full["packages"][0]["dependencies"] = json!([{"name":"base"}, {"name":"base"}]);
    assert!(held(&full).contains(app_dir));
}

#[test]
fn missing_workspace_member_holds_scanned_roots() {
    let dir = std::env::current_dir().unwrap().canonicalize().unwrap();
    let dir = dir.to_string_lossy().replace('\\', "/");
    let metadata = json!({
        "workspace_root": dir,
        "workspace_members": ["app", "base"],
        "packages": [
            {"id":"app", "name":"app", "manifest_path":"app/Cargo.toml"},
            {"id":"base", "name":"base", "manifest_path":"base/Cargo.toml"}
        ]
    });
    let mut resolved = metadata.clone();
    resolved["workspace_members"] = json!(["base"]);
    let ids = BTreeSet::from(["app", "base"]);
    let dirs = BTreeMap::from([(dir.clone(), BTreeSet::new())]);
    let held = dependents(
        &metadata,
        &ids,
        &dirs,
        &BTreeSet::new(),
        Some((Path::new("."), resolved)),
        false,
        true,
    );
    assert!(held.contains(&dir));
    resolved = metadata.clone();
    resolved["packages"].as_array_mut().unwrap().pop();
    assert!(!consistent_members(&metadata, &resolved, &ids));
}

struct RemoteGitDirs {
    base: PathBuf,
    ws: PathBuf,
    ws_canon: PathBuf,
    app: PathBuf,
    member_base: PathBuf,
    ext_git: PathBuf,
    inside_git: PathBuf,
    local_dep: PathBuf,
    app_dir: String,
    dirs: BTreeMap<String, BTreeSet<String>>,
    names: BTreeSet<String>,
}

fn setup_remote_git_dirs(tag: &str) -> RemoteGitDirs {
    let base = std::env::temp_dir().join(format!(
        "archkeel-outside-reach-{tag}-{}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&base);
    let (ws, ext_git, local_dep) = (
        base.join("repo/ws"),
        base.join("cargo_home/git/checkouts/ruff/650cd513/crates/ty_ide"),
        base.join("vendor/local_dep"),
    );
    let (app, member_base, inside_git) = (
        ws.join("app"),
        ws.join("base"),
        ws.join("vendor_cache/ty_ide"),
    );
    for dir in [&app, &member_base, &ext_git, &inside_git, &local_dep] {
        std::fs::create_dir_all(dir).unwrap();
    }
    let (ws_canon, app_canon, base_canon) = (
        ws.canonicalize().unwrap(),
        app.canonicalize().unwrap(),
        member_base.canonicalize().unwrap(),
    );
    let app_dir = app_canon.to_string_lossy().replace('\\', "/");
    let base_dir = base_canon.to_string_lossy().replace('\\', "/");
    let dirs = BTreeMap::from([
        (app_dir.clone(), BTreeSet::new()),
        (base_dir, BTreeSet::new()),
    ]);
    let names = BTreeSet::from(["app".to_owned(), "base".to_owned()]);
    RemoteGitDirs {
        base,
        ws,
        ws_canon,
        app,
        member_base,
        ext_git,
        inside_git,
        local_dep,
        app_dir,
        dirs,
        names,
    }
}

fn remote_git_graph(
    fx: &RemoteGitDirs,
    pkg: Value,
    extra_pkgs: Vec<Value>,
    extra_nodes: Vec<Value>,
) -> Value {
    let mut packages = vec![
        json!({"id":"app", "name":"app", "manifest_path": fx.app.join("Cargo.toml"), "dependencies":[]}),
        json!({"id":"base", "name":"base", "manifest_path": fx.member_base.join("Cargo.toml"), "dependencies":[]}),
        pkg,
    ];
    packages.extend(extra_pkgs);
    let mut nodes = vec![
        json!({"id":"app", "deps":[{"pkg":"ext"}]}),
        json!({"id":"base", "deps":[]}),
    ];
    nodes.extend(extra_nodes);
    json!({"workspace_root": fx.ws_canon, "workspace_members": ["app", "base"], "packages": packages, "resolve": {"nodes": nodes}})
}

#[test]
fn remote_pinned_git_outside_workspace_needs_no_local_proof_and_rejects_counterexamples() {
    let fx = setup_remote_git_dirs("a");
    let cx = Cx {
        production: true,
        dirs: &fx.dirs,
        names: &fx.names,
        build: false,
    };
    let sha = "650cd513d4cb3f50c2694b68a895e2a5e86854f1";
    let valid_ext = json!({
        "id": "ext",
        "name": "ty_ide",
        "manifest_path": fx.ext_git.join("Cargo.toml"),
        "source": format!("git+https://github.com/astral-sh/ruff?rev={sha}#{sha}"),
        "targets": [{"kind": ["proc-macro"]}, {"kind": ["custom-build"]}],
        "features": {"default": [], "extra": []},
    });
    assert!(!by_graph(
        &remote_git_graph(
            &fx,
            valid_ext.clone(),
            vec![],
            vec![json!({"id":"ext", "deps":[]})]
        ),
        &fx.ws_canon,
        &cx
    )
    .contains(&fx.app_dir));

    for (key, value) in [
        ("source", json!(format!("git+file:///some/repo#{sha}"))),
        ("source", json!("git+https://github.com/astral-sh/ruff")),
        ("name", json!("base")),
        ("manifest_path", json!(fx.inside_git.join("Cargo.toml"))),
        (
            "manifest_path",
            json!(fx.ws.parent().unwrap().join("Cargo.toml")),
        ),
    ] {
        let mut bad = valid_ext.clone();
        bad[key] = value;
        assert!(by_graph(
            &remote_git_graph(&fx, bad, vec![], vec![json!({"id":"ext", "deps":[]})]),
            &fx.ws_canon,
            &cx
        )
        .contains(&fx.app_dir));
    }
    let _ = std::fs::remove_dir_all(&fx.base);
}

#[test]
fn remote_pinned_git_still_walks_downstream_routes_and_holds_without_resolution() {
    let fx = setup_remote_git_dirs("b");
    let cx = Cx {
        production: true,
        dirs: &fx.dirs,
        names: &fx.names,
        build: false,
    };
    let sha = "650cd513d4cb3f50c2694b68a895e2a5e86854f1";
    let pinned = format!("git+https://github.com/astral-sh/ruff?rev={sha}#{sha}");
    let valid_ext = json!({"id": "ext", "name": "ty_ide", "manifest_path": fx.ext_git.join("Cargo.toml"), "source": pinned});
    assert!(by_graph(
        &remote_git_graph(
            &fx,
            valid_ext.clone(),
            vec![],
            vec![json!({"id":"ext", "deps":[{"pkg":"base"}]})]
        ),
        &fx.ws_canon,
        &cx
    )
    .contains(&fx.app_dir));
    let local_pkg = json!({"id": "local_dep", "name": "local_dep", "manifest_path": fx.local_dep.join("Cargo.toml"), "source": null});
    assert!(by_graph(
        &remote_git_graph(
            &fx,
            valid_ext,
            vec![local_pkg],
            vec![
                json!({"id":"ext", "deps":[{"pkg":"local_dep"}]}),
                json!({"id":"local_dep", "deps":[]})
            ]
        ),
        &fx.ws_canon,
        &cx
    )
    .contains(&fx.app_dir));
    let direct_meta = json!({
        "workspace_root": fx.ws_canon,
        "packages": [{"id": "app", "name": "app", "manifest_path": fx.app.join("Cargo.toml"), "dependencies": [{"name": "ty_ide", "source": pinned}]}],
    });
    assert!(by_direct_facts(&direct_meta, &BTreeSet::from(["app"]), &cx).contains(&fx.app_dir));
    let _ = std::fs::remove_dir_all(&fx.base);
}
