//! Runs the `coil` command on an app that it just made, with the framework's real crates. Both tests need cargo.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

struct Project {
    root: PathBuf,
}

impl Project {
    /// A new app called `name`, in a folder that is only this test's.
    fn new(name: &str) -> Project {
        let folder = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("apps-{name}"));
        let _ = fs::remove_dir_all(&folder);
        fs::create_dir_all(&folder).unwrap();
        let framework = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
        let output = coil(&folder).args(["new", name, "--framework"]).arg(framework).output().unwrap();
        assert!(output.status.success(), "{}", text(&output));
        Project { root: folder.join(name) }
    }

    fn run(&self, words: &[&str]) -> Output {
        coil(&self.root).args(words).output().unwrap()
    }

    /// What a command printed, which has to succeed.
    #[track_caller]
    fn pass(&self, words: &[&str]) -> String {
        let output = self.run(words);
        assert!(output.status.success(), "coil {words:?}: {}", text(&output));
        String::from_utf8(output.stdout).unwrap()
    }

    /// What a command printed, which has to exit with 1.
    #[track_caller]
    fn fail(&self, words: &[&str]) -> String {
        let output = self.run(words);
        assert_eq!(output.status.code(), Some(1), "coil {words:?}: {}", text(&output));
        text(&output)
    }

    fn read(&self, file: &str) -> String {
        fs::read_to_string(self.root.join(file)).unwrap()
    }

    #[track_caller]
    fn replace(&self, file: &str, old: &str, new: &str) {
        let text = self.read(file);
        assert!(text.contains(old), "{file} has no {old}");
        fs::write(self.root.join(file), text.replace(old, new)).unwrap();
    }

    /// Adds the lines that `make:resource` printed.
    fn add_routes(&self, printed: &str) {
        let lines = || printed.lines().filter(|it| it.starts_with("    "));
        let uses: Vec<&str> = lines().map(str::trim).filter(|it| it.starts_with("use ")).collect();
        let routes: Vec<&str> = lines().filter(|it| it.contains("=>")).collect();
        self.replace(
            "src/main.rs",
            "use controllers::pages;",
            &format!("use controllers::pages;\n{}", uses.join("\n")),
        );
        self.replace("src/main.rs", "=> pages::home;", &format!("=> pages::home;\n{}", routes.join("\n")));
    }
}

fn coil(folder: &Path) -> Command {
    let mut command = Command::new(env!("CARGO_BIN_EXE_coil"));
    command.current_dir(folder);
    // The apps share a target folder, so that the framework is built once.
    command.env("CARGO_TARGET_DIR", Path::new(env!("CARGO_TARGET_TMPDIR")).join("target"));
    command.env("CARGO_BUILD_JOBS", "3");
    for name in ["COIL_DATABASE_URL", "COIL_SECRET", "COIL_FRAMEWORK"] {
        command.env_remove(name);
    }
    command
}

fn text(output: &Output) -> String {
    format!("{}{}", String::from_utf8_lossy(&output.stdout), String::from_utf8_lossy(&output.stderr))
}

#[test]
fn everything_that_it_writes_compiles_and_passes() {
    let app = Project::new("my-shop");
    let printed = app.pass(&["make:resource", "BlogPost"]);
    app.add_routes(&printed);
    app.pass(&["make:controller", "about"]);
    app.pass(&["make:model", "Category"]);
    app.pass(&["make:view", "pages.about"]);
    app.pass(&["make:migration", "add_slug_to_blog_posts"]);

    assert!(
        app.read("coil.toml")
            .contains("[\"crate::page::*\", \"crate::models::blog_post::*\", \"crate::models::category::*\"]")
    );
    assert_eq!(app.read("src/controllers/mod.rs"), "pub mod about;\npub mod blog_posts;\npub mod pages;\n");
    assert!(app.root.join("database/migrations/0002_create_blog_posts.sql").is_file());
    assert!(app.root.join("database/migrations/0003_add_slug_to_blog_posts.sql").is_file());

    assert_eq!(app.pass(&["check", "--json"]), "[]\n");
    let routes = app.pass(&["routes", "--json"]);
    assert!(routes.contains("\"/blog_posts/{blog_post}/edit\"") && routes.contains("blog_posts::destroy"), "{routes}");
    let tested = app.pass(&["test"]);
    assert!(tested.contains("3 passed") && tested.contains("2 passed"), "{tested}");
    let built = Command::new("cargo")
        .args(["build", "--quiet"])
        .current_dir(&app.root)
        .env("CARGO_TARGET_DIR", app.root.join("../../target"))
        .output()
        .unwrap();
    assert_eq!(text(&built), "", "the generated code has warnings");

    // It never writes over what is there.
    let before = app.read("src/controllers/blog_posts.rs");
    assert!(app.fail(&["make:resource", "BlogPost"]).contains("exists already"));
    assert_eq!(app.read("src/controllers/blog_posts.rs"), before);
}

#[test]
fn check_finds_each_kind_of_problem() {
    let app = Project::new("checked");

    app.replace("views/pages/home.coil.html", "<h2>", "<h2>{{ page.titel }}");
    app.replace("src/controllers/pages.rs", "    Ok(", "    let first = ctx.request.query.first().unwrap();\n    Ok(");
    let found = app.fail(&["check", "--json"]);
    let line = 1 + app.read("views/pages/home.coil.html").lines().position(|it| it.contains("titel")).unwrap();
    assert!(
        found.contains(&format!(
            "{{\"file\":\"views/pages/home.coil.html\",\"line\":{line},\"column\":13,\"rule\":\"compiler\""
        )),
        "{found}"
    );
    assert!(
        found.contains("{\"file\":\"src/controllers/pages.rs\",\"line\":6,\"column\":43,\"rule\":\"unwrap\""),
        "{found}"
    );
    assert!(found.contains("unused variable: `first`"), "{found}");
    assert_eq!(found.matches("\"file\"").count(), 3, "{found}");
    assert!(app.fail(&["build"]).contains(&format!("--> views/pages/home.coil.html:{line}:13 (which became ")));

    app.replace(
        "views/pages/home.coil.html",
        "{{ page.titel }}",
        "\n{{-- coil: allow(index) a title is never empty --}}\n{{ &page.title[..1] }}{{ ",
    );
    let found = app.fail(&["check", "--json"]);
    assert!(found.contains("\"rule\":\"template\",\"message\":\"this never ends\""), "{found}");
    app.replace("views/pages/home.coil.html", "{{ Add", "Add");
    app.replace(
        "src/controllers/pages.rs",
        "    let first",
        "    // coil: allow(unwrap) only a test visits this\n    let _first",
    );
    assert_eq!(app.pass(&["check", "--json"]), "[]\n");
}
