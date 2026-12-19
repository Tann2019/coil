//! Names for generated files: `BlogPost` is a type, `blog_post` a value, and `blog_posts` a table.

use crate::lex::is_keyword;

#[derive(Debug, PartialEq, Eq)]
pub struct Names {
    /// `BlogPost`
    pub kind: String,
    /// `blog_post`
    pub item: String,
    /// `blog_posts`
    pub items: String,
}

/// Words whose plural doesn't follow a rule.
const IRREGULAR: &[(&str, &str)] = &[("person", "people"), ("child", "children"), ("man", "men"), ("woman", "women")];

/// Types that generated code already uses, so that a model can't have their names.
const TAKEN: &str = "App Ctx Error Guard Reply Route Db DbError Errors Form Html Method Model Request Response Session \
    Value Page String Vec Option Some None Result Ok Err Box Self";

impl Names {
    /// Takes `Post`, `post`, `posts`, `BlogPost` or `blog_posts`.
    pub fn read(given: &str) -> Result<Names, String> {
        let item = singular(&snake(given)?);
        let items = plural(&item);
        let kind = pascal(&item);
        if TAKEN.split_whitespace().any(|it| it == kind) || is_keyword(&item) || item == "out" {
            return Err(format!("`{kind}` already means something in an app's code, so choose another name"));
        }
        Ok(Names { kind, item, items })
    }

    /// Fills in `%Type%`, `%item%`, `%items%`, and the same names as words: `%Word%`, `%word%`, `%Words%`, `%words%`.
    pub fn fill(&self, stub: &str) -> String {
        let (word, words) = (self.item.replace('_', " "), self.items.replace('_', " "));
        stub.replace("%Type%", &self.kind)
            .replace("%items%", &self.items)
            .replace("%item%", &self.item)
            .replace("%Words%", &capitalize(&words))
            .replace("%words%", &words)
            .replace("%Word%", &capitalize(&word))
            .replace("%word%", &word)
    }
}

pub fn capitalize(word: &str) -> String {
    let mut chars = word.chars();
    chars.next().map(|first| first.to_uppercase().chain(chars).collect()).unwrap_or_default()
}

/// `BlogPost`, `blog-post` and `blog_post` to `blog_post`.
pub fn snake(given: &str) -> Result<String, String> {
    let mut out = String::new();
    let mut before = '_';
    for c in given.chars() {
        if c.is_ascii_uppercase() && (before.is_ascii_lowercase() || before.is_ascii_digit()) {
            out.push('_');
        }
        match c {
            '-' => out.push('_'),
            c if c.is_ascii_alphanumeric() || c == '_' => out.push(c.to_ascii_lowercase()),
            _ => return Err(format!("`{given}` isn't a name: use letters, digits and underscores")),
        }
        before = c;
    }
    if !out.starts_with(|c: char| c.is_ascii_lowercase()) || out.ends_with('_') || out.contains("__") {
        return Err(format!("`{given}` isn't a name: it has to start with a letter, as in `BlogPost`"));
    }
    Ok(out)
}

pub fn pascal(snake: &str) -> String {
    snake.split('_').map(capitalize).collect()
}

/// Changes the last word of a name, so that `blog_post` becomes `blog_posts`.
fn change_last(name: &str, change: fn(&str) -> String) -> String {
    match name.rsplit_once('_') {
        Some((first, last)) => format!("{first}_{}", change(last)),
        None => change(name),
    }
}

pub fn plural(name: &str) -> String {
    change_last(name, |word| {
        if let Some((_, many)) = IRREGULAR.iter().find(|it| it.0 == word) {
            return String::from(*many);
        }
        let stem = word.strip_suffix('y').filter(|it| !it.ends_with(['a', 'e', 'i', 'o', 'u']));
        if let Some(stem) = stem {
            return format!("{stem}ies");
        }
        let needs_e = ["s", "x", "z", "ch", "sh"].iter().any(|it| word.ends_with(it));
        format!("{word}{}", if needs_e { "es" } else { "s" })
    })
}

pub fn singular(name: &str) -> String {
    change_last(name, |word| {
        if let Some((one, _)) = IRREGULAR.iter().find(|it| it.1 == word) {
            return String::from(*one);
        }
        if let Some(stem) = word.strip_suffix("ies").filter(|it| it.len() > 1) {
            return format!("{stem}y");
        }
        for ending in ["ses", "xes", "zes", "ches", "shes"] {
            // `houses` and `sizes` only lose their `s`, as most words with a vowel before that do.
            let is_long = word.ends_with("uses") && !word.ends_with("ouses") || word.ends_with("sses");
            if word.ends_with(ending) && (is_long || !matches!(ending, "ses" | "zes")) {
                return String::from(&word[..word.len() - 2]);
            }
        }
        let is_plural = word.ends_with('s') && !["ss", "us", "is"].iter().any(|it| word.ends_with(it));
        String::from(if is_plural { &word[..word.len() - 1] } else { word })
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn goes_between_one_and_many() {
        for (one, many) in [
            ("post", "posts"),
            ("blog_post", "blog_posts"),
            ("category", "categories"),
            ("day", "days"),
            ("box", "boxes"),
            ("branch", "branches"),
            ("status", "statuses"),
            ("address", "addresses"),
            ("house", "houses"),
            ("size", "sizes"),
            ("person", "people"),
            ("sales_person", "sales_people"),
        ] {
            assert_eq!(plural(one), many);
            assert_eq!(singular(many), one);
            assert_eq!(singular(one), one);
        }
    }

    #[test]
    fn reads_any_spelling() {
        let expected = Names { kind: "BlogPost".into(), item: "blog_post".into(), items: "blog_posts".into() };
        for given in ["BlogPost", "blogPost", "blog_post", "blog-posts", "BlogPosts"] {
            assert_eq!(Names::read(given).as_ref(), Ok(&expected), "{given}");
        }
        assert_eq!(
            expected.fill("%Type% %item% %items% %Words% %word%"),
            "BlogPost blog_post blog_posts Blog posts blog post"
        );
        for given in ["", "1a", "a b", "a/b", "_a", "é", "Form", "types"] {
            assert!(Names::read(given).is_err(), "{given}");
        }
    }
}
