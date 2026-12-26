// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Call targets from the embedded java-analyzer library (AD-4465). It runs in a worker process, so
//! a fault of the library ends only the call links. The library decides each target. This module
//! gives it the sources and the class image of the JDK, and returns exact source places.

use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use archkeel_syntax_inventory::{is_test_source, CallAnswer, CallAnswers};
use base_db::{
    ClassPaths, Db, FileEntry, FileId, FileKind, Interner, ModuleData, ModuleId, ParseCache,
    PlatformPlan, ProjectGraph, SourceFile, SourceRootKind,
};
use classfile::{ClassContainer, ClassPath, JImageContainer, JarContainer};
use hir::{Definition, Semantics};
use rayon::prelude::*;
use salsa::Setter;
use serde::{Deserialize, Serialize};
use syntax::{ast, AstNode, SyntaxKind, SyntaxNode};

/// The analyzer and the start of its exact revision in `Cargo.toml`: a test keeps both equal.
const PRODUCER: &str = "java-analyzer 1e6a7de7aa08";

/// The memory budget of the worker process.
pub const NAVIGATION_MEMORY_BYTES: usize = 4 << 30;

/// The stack of each worker thread: the library descends into nested expressions.
const STACK_BYTES: usize = 64 << 20;

const NO_JDK: &str = "No JDK found. Targets of overloaded methods are candidates. \
                      Install a JDK or set JAVA_HOME for exact targets.";

/// A JDK of this machine. Its class image gives the types of library calls.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Jdk {
    /// The version that its `release` file states.
    pub version: String,
    /// `lib/modules` of Java 9 or later, or `rt.jar` of Java 8.
    pub image: PathBuf,
}

/// The sources by path, and the JDK if there is one.
#[derive(Serialize, Deserialize)]
struct Plan {
    sources: Vec<(String, String)>,
    jdk: Option<Jdk>,
}

/// The answers for the written calls. A file is its index in the plan.
#[derive(Serialize, Deserialize)]
struct Worked {
    /// The library could read the class image of the JDK.
    jdk_read: bool,
    /// The file of a call, the offset after its written callee and its target.
    calls: Vec<(usize, usize, Target)>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
enum Target {
    /// The library names no method.
    Unknown,
    /// A method of a library, or a method that no source writes.
    Outside,
    /// The file and the offset of the declared name.
    Declared {
        file: usize,
        at: usize,
        /// Its class has more than one method of this name.
        overloaded: bool,
    },
}

/// Ask the worker process for the target of each written call in `sources`.
pub(crate) fn answers(
    sources: BTreeMap<String, String>,
    worker: &[String],
    jdk: Option<Jdk>,
) -> CallAnswers {
    let plan = Plan {
        sources: sources.into_iter().collect(),
        jdk,
    };
    let worked = archkeel_wire::worker::run::<_, Worked>(worker, &plan);
    joined(&plan, worked)
}

fn joined(plan: &Plan, worked: Result<Worked, String>) -> CallAnswers {
    let mut limitations = Vec::new();
    let worked = worked.unwrap_or_else(|cause| {
        limitations.push(format!("Java navigation failed: {cause}"));
        Worked {
            jdk_read: true,
            calls: Vec::new(),
        }
    });
    let jdk = plan.jdk.as_ref().filter(|_| worked.jdk_read);
    if !worked.jdk_read {
        limitations.push(NO_JDK.to_owned());
        limitations.extend(
            plan.jdk
                .as_ref()
                .map(|jdk| format!("Cannot read the JDK image {}", jdk.image.display())),
        );
    }
    let path = |file: usize| plan.sources.get(file).map(|(path, _)| path.clone());
    let calls = worked.calls.into_iter().filter_map(|(file, end, target)| {
        let (target, reason) = match target {
            Target::Unknown => (None, "java-analyzer names no target"),
            Target::Outside => (None, "the target is outside the scanned files"),
            Target::Declared {
                file,
                at,
                overloaded,
            } => (
                Some((path(file)?, at)),
                if overloaded && jdk.is_none() {
                    "candidate: no JDK found, and the class has several methods of this name"
                } else {
                    "java-analyzer names this target; navigation only"
                },
            ),
        };
        Some(((path(file)?, end), CallAnswer { target, reason }))
    });
    CallAnswers {
        calls: calls.collect(),
        producer: match jdk {
            Some(jdk) => format!("{PRODUCER} with JDK {}", jdk.version),
            None => format!("{PRODUCER} without a JDK"),
        },
        limitations,
    }
}

/// The worker process of the analyzer: a JSON plan in, a JSON `Result` of the answers out.
pub fn navigation_worker(input: &[u8]) -> Vec<u8> {
    let worked = serde_json::from_slice::<Plan>(input)
        .map_err(|why| format!("cannot read the plan: {why}"))
        .and_then(|plan| {
            rayon::ThreadPoolBuilder::new()
                .stack_size(STACK_BYTES)
                .build()
                .map_err(|why| format!("cannot start the navigation threads: {why}"))?
                .install(|| analyze(plan))
        });
    serde_json::to_vec(&worked).unwrap_or_default()
}

#[salsa::db]
#[derive(Clone, Default)]
struct Database {
    storage: salsa::Storage<Self>,
    interner: Arc<Interner>,
    parse_cache: Arc<ParseCache>,
}

#[salsa::db]
impl salsa::Database for Database {}

#[salsa::db]
impl Db for Database {
    fn interner(&self) -> &Interner {
        &self.interner
    }

    fn parse_cache(&self) -> &ParseCache {
        &self.parse_cache
    }

    fn fork_for_thread(&self) -> Option<Box<dyn Db + Send>> {
        Some(Box::new(self.clone()))
    }
}

fn analyze(plan: Plan) -> Result<Worked, String> {
    // The exception for RUSTSEC-2026-0308 in `deny.toml` depends on this order: one database for each
    // run of the worker process, all inputs before the first query, and no input change after it.
    let mut db = Database::default();
    base_db::init_workspace(&db);
    let workspace = base_db::workspace(&db);
    let classes = plan.jdk.as_ref().and_then(|jdk| class_path(&jdk.image));
    let jdk_read = classes.is_some();
    if let Some(path) = classes {
        let paths = ClassPaths::new(vec![path], None, PlatformPlan::default(), Vec::new());
        workspace.set_class_paths(&mut db).to(Arc::new(paths));
    }
    let project = ProjectGraph {
        modules: vec![one_module()],
        ..ProjectGraph::default()
    };
    workspace.set_project(&mut db).to(Arc::new(project));
    let mut set = workspace.files(&db).clone();
    let mut files = HashMap::new();
    for (index, (path, text)) in plan.sources.into_iter().enumerate() {
        let id = FileId(u32::try_from(index).map_err(|why| why.to_string())?);
        let stem = Path::new(&path).file_stem().unwrap_or_default();
        let stem = stem.to_string_lossy().as_ref().into();
        let source = SourceFile::new(&db, id, text.into(), stem, base_db::file_dir(&path));
        let kind = FileKind::Workspace {
            module: Some(ModuleId(0)),
            root: if is_test_source(&path) {
                SourceRootKind::Test
            } else {
                SourceRootKind::Main
            },
        };
        Arc::make_mut(&mut set).insert(id, FileEntry { source, kind });
        files.insert(id, index);
    }
    workspace.set_files(&mut db).to(set);
    let mut calls: Vec<_> = files
        .par_iter()
        .map_with(db, |db, (id, index)| targets(&*db, *id, *index, &files))
        .flatten_iter()
        .collect();
    calls.sort_unstable_by_key(|&(file, end, _)| (file, end));
    Ok(Worked { jdk_read, calls })
}

/// One module for the scan: main code sees no test code, and test code sees both. The build files
/// state the dependencies between modules, and the scan does not read them.
fn one_module() -> ModuleData {
    ModuleData {
        name: String::new(),
        root: PathBuf::new(),
        source_roots: Vec::new(),
        compilations: Default::default(),
        language_level: None,
        test_language_level: None,
        api_release: None,
        preview: false,
        dependencies: Vec::new(),
        replaced_jars: Vec::new(),
        output_dirs: Vec::new(),
        encoding: None,
        transitive_dependencies: false,
    }
}

/// The classes of the JDK. An image with a class that the library cannot read, for example of a newer
/// JDK, is `None`: a missing library type can select a wrong overload.
fn class_path(image: &Path) -> Option<ClassPath> {
    let found: Arc<dyn ClassContainer> = if image.extension().is_some_and(|kind| kind == "jar") {
        Arc::new(JarContainer::jdk(image.to_owned()))
    } else {
        Arc::new(JImageContainer::open(image.to_owned())?)
    };
    // `with_container` reads the JDK without the user cache that `ClassPath::build` writes.
    let path = ClassPath::default().with_container(found.clone());
    let complete = path.len() == found.class_names().len();
    (complete && path.contains("java/lang/Object")).then_some(path)
}

/// The target of each written call of one file, by the offset after its written callee.
fn targets(
    db: &dyn Db,
    id: FileId,
    index: usize,
    files: &HashMap<FileId, usize>,
) -> Vec<(usize, usize, Target)> {
    let Some(file) = base_db::source_file(db, id) else {
        return Vec::new();
    };
    let sema = Semantics::new(db);
    let tree = base_db::parse(db, file).syntax_node();
    tree.descendants()
        .filter_map(|call| named(&sema, file, &call))
        .map(|(callee, definition)| {
            let target = definition.map_or(Target::Unknown, |found| target(db, found, files));
            (index, usize::from(callee.text_range().end()), target)
        })
        .collect()
}

/// The written callee of a call and the definition that the library names for it.
fn named(
    sema: &Semantics<'_>,
    file: SourceFile,
    call: &SyntaxNode,
) -> Option<(SyntaxNode, Option<Definition>)> {
    let holder = match call.kind() {
        SyntaxKind::METHOD_CALL => call.clone(),
        SyntaxKind::NEW_EXPR => call
            .children()
            .find(|child| child.kind() == SyntaxKind::CLASS_TYPE)?,
        SyntaxKind::EXPLICIT_CONSTRUCTOR_CALL => {
            let callee = call.children().find(|child| {
                matches!(child.kind(), SyntaxKind::THIS_EXPR | SyntaxKind::SUPER_EXPR)
            })?;
            let target = sema.explicit_constructor_target(file, &callee);
            return Some((callee, target));
        }
        _ => return None,
    };
    let name = holder.children().filter_map(ast::NameRef::cast).last()?;
    let target = sema.classify_name_ref(file, &name);
    Some((name.syntax().clone(), target))
}

fn target(db: &dyn Db, definition: Definition, files: &HashMap<FileId, usize>) -> Target {
    let Definition::Method(method) = definition else {
        return Target::Unknown;
    };
    let declared = definition
        .source(db)
        .and_then(|source| Some((*files.get(&source.file.file_id(db))?, source)));
    let Some((file, source)) = declared else {
        return Target::Outside;
    };
    let name = definition.name(db);
    let same = hir::class_data(db, method.class).map_or(0, |class| {
        let methods = class.methods.iter();
        methods
            .filter(|other| Some(&other.name) == name.as_ref())
            .count()
    });
    Target::Declared {
        file,
        at: usize::from(source.focus_range.start()),
        overloaded: same > 1,
    }
}

#[cfg(test)]
#[path = "../tests/unit/analyzer_tests.rs"]
mod tests;
