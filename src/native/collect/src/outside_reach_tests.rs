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
