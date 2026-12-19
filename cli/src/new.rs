//! `coil new`: a small app that works, from the stubs in `cli/stubs/new`.

use crate::app::{App, clean, is_framework};
use crate::make::save;
use crate::names::{capitalize, snake};
use crate::{Done, Failure, db, finding};
use std::env;
use std::path::{Path, PathBuf};

const FILES: &[(&str, &str)] = &[
    (".gitignore", include_str!("../stubs/new/gitignore.stub")),
    ("AGENTS.md", include_str!("../stubs/new/AGENTS.md.stub")),
    ("src/main.rs", include_str!("../stubs/new/main.rs.stub")),
    ("src/page.rs", include_str!("../stubs/new/page.rs.stub")),
    ("src/controllers/mod.rs", "pub mod pages;\n"),
    ("src/controllers/pages.rs", include_str!("../stubs/new/pages.rs.stub")),
    ("src/models/mod.rs", "//! `coil make:model Post` adds a model here.\n"),
    ("views/layouts/app.coil.html", include_str!("../stubs/new/layout.html.stub")),
    ("views/pages/home.coil.html", include_str!("../stubs/new/home.html.stub")),
    ("views/partials/wrong.coil.html", include_str!("../stubs/new/wrong.html.stub")),
    ("public/css/app.css", include_str!("../stubs/new/app.css.stub")),
    ("database/migrations/0001_create_users.sql", include_str!("../stubs/new/users.sql.stub")),
    ("tests/home.rs", include_str!("../stubs/new/home_test.rs.stub")),
];

pub fn run(given: &str, framework: Option<&str>) -> Done {
    let here = env::current_dir().map_err(|error| format!("can't tell which folder this is: {error}"))?;
    let root = clean(&here.join(given));
    let name = root.file_name().map(|it| it.to_string_lossy().into_owned()).unwrap_or_default();
    let crate_name = snake(&name).map_err(Failure::Usage)?;
    // Cargo has these names for itself, and an app called `coil` couldn't use the framework.
    if ["test", "core", "std", "alloc", "coil"].contains(&crate_name.as_str()) || crate::lex::is_keyword(&crate_name) {
        return Err(Failure::Usage(format!("an app can't be called `{name}`")));
    }
    if root.exists() {
        return Err(format!("{} exists already", root.display()).into());
    }
    let framework = find_framework(&here, framework)?;

    let title = capitalize(&crate_name.replace('_', " "));
    let fill = |text: &str| text.replace("%name%", &name).replace("%crate%", &crate_name).replace("%Title%", &title);
    for (path, text) in FILES {
        save(&root.join(path), &fill(text))?;
    }
    let is_inside = root.parent() == Some(&framework.join("apps"));
    save(&root.join("Cargo.toml"), &fill(&manifest(&root, &framework, is_inside)))?;
    save(&root.join("coil.toml"), &settings(&path_to(&root, &framework)))?;
    let label = if is_inside { "//crates/coil" } else { "@coil//crates/coil" };
    save(&root.join("BUILD.bazel"), &fill(include_str!("../stubs/new/BUILD.bazel.stub")).replace("%coil%", label))?;
    let env = root.join(".env");
    db::write_private(&env, &env_file()).map_err(|error| format!("can't write {}: {error}", env.display()))?;

    App::open(&root)?.compile_views().map_err(|it| finding::fail(&it))?;
    println!("Made {given}. To see it:\n\n    cd {given}\n    coil serve\n");
    Ok(())
}

fn env_file() -> String {
    let secret = match db::random_hex(32) {
        Some(secret) => format!("COIL_SECRET={secret}\n"),
        None => String::from(
            "# Set this to 64 random hex digits, or every login ends when the app restarts.\n# COIL_SECRET=\n",
        ),
    };
    format!(
        "# Settings for this computer, which git ignores. The environment's own come first.\n{secret}\
         # Without this, the app uses the database of `coil db:start`.\n\
         # COIL_DATABASE_URL=postgres://user:password@127.0.0.1:5432/name\n"
    )
}

fn settings(framework: &str) -> String {
    format!(
        "# The folder that has Coil's crates/.\nframework = \"{framework}\"\n\
         # What templates can name, besides the framework's types.\nviews_use = [\"crate::page::*\"]\n"
    )
}

/// In the framework's own `apps`, the app joins its workspace. Elsewhere it is one by itself.
fn manifest(root: &Path, framework: &Path, is_inside: bool) -> String {
    let workspace = if is_inside {
        ""
    } else {
        "\n[workspace]\n\n# Password hashing is slow by design, and far slower without optimization.\n\
         [profile.dev.package.coil_crypto]\nopt-level = 3\n"
    };
    format!(
        "[package]\nname = \"%name%\"\nversion = \"0.1.0\"\nedition = \"2024\"\npublish = false\n\n\
         # `#[cfg(feature = \"rattle\")]` marks code that only Rattle builds.\n[features]\nrattle = []\n\n\
         [dependencies]\ncoil = {{ path = \"{}/crates/coil\" }}\n{workspace}",
        path_to(root, framework),
    )
}

/// `../..` for an app in the framework's folder, and else the whole path, so that the app can move.
fn path_to(root: &Path, framework: &Path) -> String {
    match root.strip_prefix(framework) {
        Ok(inside) => vec![".."; inside.components().count()].join("/"),
        Err(_) => framework.to_string_lossy().replace('\\', "/"),
    }
}

/// `--framework`, then `COIL_FRAMEWORK`, then a folder around this one, around this program, or where it was compiled.
fn find_framework(here: &Path, given: Option<&str>) -> Result<PathBuf, String> {
    if let Some(folder) = given.map(String::from).or_else(|| env::var("COIL_FRAMEWORK").ok()) {
        let folder = clean(&here.join(folder));
        if !is_framework(&folder) {
            return Err(format!("{} has no crates/coil", folder.display()));
        }
        return Ok(folder);
    }
    let program = env::current_exe().unwrap_or_default();
    let source = Path::new(env!("CARGO_MANIFEST_DIR"));
    for start in [here, &program, source] {
        if let Some(found) = start.ancestors().find(|it| is_framework(it)) {
            return Ok(found.to_path_buf());
        }
    }
    Err(String::from("can't find Coil's folder; name it with --framework"))
}
