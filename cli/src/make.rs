//! `coil make:..`: writes the usual files, from the stubs in `cli/stubs`. It never changes a file that has code in it
//! already, other than to add a `mod` line or a `views_use`.

use crate::Done;
use crate::app::{App, read, strings};
use crate::json::quote;
use crate::lex;
use crate::names::{Names, snake};
use std::fs;
use std::path::Path;

/// Each file to write, from the app's folder, and its text.
type Plan = Vec<(String, String)>;

pub fn controller(app: &App, given: &str) -> Done {
    let given = given.strip_suffix("Controller").or_else(|| given.strip_suffix("_controller")).unwrap_or(given);
    let name = snake(given)?;
    if lex::is_keyword(&name) {
        return Err(format!("`{name}` is a keyword, so no module can have that name").into());
    }
    let text = include_str!("../stubs/controller.rs.stub").replace("%name%", &name);
    write(app, vec![(format!("src/controllers/{name}.rs"), text)])?;
    add_module(app, "controllers", &name)?;
    println!("\nAdd a route to src/main.rs:\n\n    use controllers::{name};\n\n    get \"/{name}\" => {name}::index;");
    Ok(())
}

pub fn model(app: &App, given: &str) -> Done {
    let names = Names::read(given)?;
    write(app, vec![model_file(&names)])?;
    link_model(app, &names)?;
    println!("\nIts table is `{}`. `coil make:migration create_{0}` starts the migration.", names.items);
    Ok(())
}

pub fn migration(app: &App, given: &str) -> Done {
    let name = snake(given)?;
    let table = name.strip_prefix("create_").map(|it| it.strip_suffix("_table").unwrap_or(it));
    let text = match table {
        Some(table) => include_str!("../stubs/table.sql.stub").replace("%table%", table),
        None => String::from("-- Runs once, in a transaction. Never edit it after that: add another migration.\n"),
    };
    write(app, vec![(migration_path(app, &name)?, text)])
}

pub fn view(app: &App, given: &str) -> Done {
    let parts = given.trim_end_matches(".coil.html").split(['.', '/']).map(snake);
    let parts: Result<Vec<String>, String> = parts.collect();
    let name = parts.map_err(|_| format!("`{given}` isn't a view's name; write it as in `posts.show`"))?.join("/");
    let is_page = app.root.join("src/page.rs").is_file() && app.root.join("views/layouts/app.coil.html").is_file();
    let text = if is_page { include_str!("../stubs/view.html.stub") } else { "@args()\n<h1>New page</h1>\n" };
    write(app, vec![(format!("views/{name}.coil.html"), String::from(text))])?;
    println!("\nIn a handler: Ok(Response::html(views::{}(..)))", name.replace('/', "_"));
    Ok(())
}

pub fn resource(app: &App, given: &str) -> Done {
    let names = Names::read(given)?;
    for needed in ["src/page.rs", "views/layouts/app.coil.html", "views/partials/wrong.coil.html"] {
        if !app.root.join(needed).is_file() {
            return Err(
                format!("a resource's pages need {needed}, which `coil new` writes, and this app has none").into()
            );
        }
    }
    let create = format!("create_{}", names.items);
    let mut plan = vec![
        model_file(&names),
        (migration_path(app, &create)?, names.fill(include_str!("../stubs/resource/migration.sql.stub"))),
    ];
    for (path, stub) in [
        ("src/controllers/%items%.rs", include_str!("../stubs/resource/controller.rs.stub")),
        ("views/%items%/index.coil.html", include_str!("../stubs/resource/index.html.stub")),
        ("views/%items%/show.coil.html", include_str!("../stubs/resource/show.html.stub")),
        ("views/%items%/form.coil.html", include_str!("../stubs/resource/form.html.stub")),
        ("tests/%items%.rs", include_str!("../stubs/resource/test.rs.stub")),
    ] {
        plan.push((names.fill(path), names.fill(stub)));
    }
    write(app, plan)?;
    link_model(app, &names)?;
    add_module(app, "controllers", &names.items)?;
    println!(
        "\nAdd these to src/main.rs, then run `coil migrate`:\n\n{}",
        names.fill(include_str!("../stubs/resource/routes.rs.stub"))
    );
    println!("Anyone can change these records. Put `, [Auth]` before the `;` of a route to ask for a login.");
    Ok(())
}

fn model_file(names: &Names) -> (String, String) {
    (format!("src/models/{}.rs", names.item), names.fill(include_str!("../stubs/model.rs.stub")))
}

/// Adds the model's module, and lets templates name its type.
fn link_model(app: &App, names: &Names) -> Result<(), String> {
    add_module(app, "models", &names.item)?;
    let path = app.root.join("coil.toml");
    let settings = read(&path)?;
    let mut uses = strings(&settings, "views_use");
    let wanted = format!("crate::models::{}::*", names.item);
    if uses.contains(&wanted) {
        return Ok(());
    }
    uses.push(wanted);
    save(&path, &set_list(&settings, "views_use", &uses))?;
    println!("Changed coil.toml");
    Ok(())
}

/// The next number, as in `database/migrations/0002_create_posts.sql`.
fn migration_path(app: &App, name: &str) -> Result<String, String> {
    let folder = app.root.join("database/migrations");
    let mut last = 0;
    for entry in fs::read_dir(&folder).into_iter().flatten().flatten() {
        let file = entry.file_name().to_string_lossy().into_owned();
        let (number, rest) = file.split_once('_').unwrap_or(("", ""));
        if rest == format!("{name}.sql") {
            return Err(format!("database/migrations/{file} exists already"));
        }
        last = last.max(number.parse().unwrap_or(0));
    }
    Ok(format!("database/migrations/{:04}_{name}.sql", last + 1))
}

/// Writes all of the files, or none if one is there already.
fn write(app: &App, plan: Plan) -> Done {
    for (path, _) in &plan {
        if app.root.join(path).exists() {
            return Err(format!("{path} exists already, so nothing was written").into());
        }
    }
    for (path, text) in plan {
        save(&app.root.join(&path), &text)?;
        println!("Wrote {path}");
    }
    Ok(())
}

pub fn save(path: &Path, text: &str) -> Result<(), String> {
    let failed = |error| format!("can't write {}: {error}", path.display());
    if let Some(folder) = path.parent() {
        fs::create_dir_all(folder).map_err(failed)?;
    }
    fs::write(path, text.replace("\r\n", "\n")).map_err(failed)
}

/// Adds `pub mod NAME;` to `src/FOLDER/mod.rs`, after the others.
fn add_module(app: &App, folder: &str, name: &str) -> Result<(), String> {
    let path = app.root.join(format!("src/{folder}/mod.rs"));
    let is_new = !path.exists();
    let text = if is_new { String::new() } else { read(&path)? };
    let Some(changed) = with_module(&text, name) else {
        return Ok(());
    };
    save(&path, &changed)?;
    println!("Changed src/{folder}/mod.rs");
    if is_new {
        println!("\nAdd `pub mod {folder};` to src/main.rs.");
    }
    Ok(())
}

/// Puts the line after the last `mod` line that comes before it in the alphabet. Gives nothing if it is there.
fn with_module(text: &str, name: &str) -> Option<String> {
    let mut lines: Vec<String> = text.lines().map(String::from).collect();
    let module = |line: &str| {
        let line = line.trim();
        let name = line.strip_prefix("pub mod ").or_else(|| line.strip_prefix("mod "))?;
        Some(String::from(name.strip_suffix(';')?))
    };
    let mut at = None;
    for (index, line) in lines.iter().enumerate() {
        match module(line) {
            Some(other) if other == name => return None,
            Some(other) if other.as_str() < name => at = Some(index + 1),
            Some(_) if at.is_none() => at = Some(index),
            _ => {}
        }
    }
    lines.insert(at.unwrap_or(lines.len()), format!("pub mod {name};"));
    Some(lines.join("\n") + "\n")
}

/// Changes a list in a TOML file, or adds it at the end, and leaves the rest as it is.
fn set_list(toml: &str, key: &str, items: &[String]) -> String {
    let items: Vec<String> = items.iter().map(|it| quote(it)).collect();
    let new = format!("{key} = [{}]", items.join(", "));
    let mut out = Vec::new();
    let mut is_inside = false;
    let mut is_done = false;
    for line in toml.lines() {
        let is_start = line.trim().strip_prefix(key).is_some_and(|it| it.trim_start().starts_with('='));
        if is_start && !is_done {
            out.push(new.as_str());
            is_done = true;
            is_inside = !line.contains(']');
        } else if is_inside {
            is_inside = !line.contains(']');
        } else {
            out.push(line);
        }
    }
    if !is_done {
        out.push(&new);
    }
    out.join("\n") + "\n"
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn adds_a_module_in_order() {
        assert_eq!(with_module("", "a").unwrap(), "pub mod a;\n");
        assert_eq!(
            with_module("//! Doc.\n\npub mod a;\npub mod c;\n\nfn d() {}\n", "b").unwrap(),
            "//! Doc.\n\npub mod a;\npub mod b;\npub mod c;\n\nfn d() {}\n"
        );
        assert_eq!(with_module("pub mod b;\n", "a").unwrap(), "pub mod a;\npub mod b;\n");
        assert_eq!(with_module("//! Doc.\n", "a").unwrap(), "//! Doc.\npub mod a;\n");
        assert_eq!(with_module("pub mod a;\n", "a"), None);
    }

    #[test]
    fn changes_only_one_list() {
        let items = [String::from("a"), String::from("b")];
        assert_eq!(set_list("# c\nx = 1\n", "k", &items), "# c\nx = 1\nk = [\"a\", \"b\"]\n");
        assert_eq!(set_list("k = [\"a\"]\nx = 1\n", "k", &items), "k = [\"a\", \"b\"]\nx = 1\n");
        assert_eq!(set_list("k = [\n  \"a\",\n]\nx = 1\n", "k", &items), "k = [\"a\", \"b\"]\nx = 1\n");
    }
}
