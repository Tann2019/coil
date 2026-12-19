use super::*;

fn compile_all(views: &[(&str, &str)]) -> Result<String, Vec<TemplateError>> {
    let sources: Vec<Source> = views.iter().map(|(name, text)| Source::new(name, text)).collect();
    compile(&sources, &[])
}

/// The statements of one view, without the comments that say where they came from.
fn body(text: &str) -> Vec<String> {
    let code = compile_all(&[("a", text)]).unwrap_or_else(|errors| panic!("{text}: {}", errors[0]));
    let start = code.find("let mut out = Html::new();\n").unwrap();
    let lines = code[start..].lines().skip(1).map(str::trim);
    lines.take_while(|it| *it != "out").filter(|it| !it.starts_with("//")).map(String::from).collect()
}

/// The place, the message and the hint of the only error in a view.
fn error(text: &str) -> String {
    let errors = compile_all(&[("a", text)]).expect_err(text);
    assert_eq!(errors.len(), 1);
    let error = &errors[0];
    assert_eq!(error.file, "views/a.coil.html");
    format!("{}:{}: {} ({})", error.line, error.column, error.message, error.hint)
}

#[track_caller]
fn refuses(text: &str, expected: &str) {
    let found = error(text);
    assert!(found.contains(expected), "{text}\n  gave: {found}\n  not:  {expected}");
}

#[track_caller]
fn accepts(text: &str) {
    body(text);
}

const APP: &str = "@args(title: &str, slot: &Html)\n<title>{{ title }}</title>\n{!! slot !!}\n";
const NAV: &str = "@args(page: &Page)\n<nav>{{ page.name }}</nav>\n";
const SHOW: &str = "\
{{-- One post. --}}
@args(post: &Post, page: &Page)
@layout('layouts.app', &post.title)
<h1>{{ post.title }}</h1>
{!! post.body_html() !!}
@if (post.is_draft)
  <em>Draft</em>
@elseif (post.tags().len() > 3)
  <em>Popular</em>
@else
  <p>Write to me@example.com or @@me</p>
@endif
<ul>
@foreach (tag in post.tags()) <li title=\"{{ tag }}\">{{ tag }}</li> @endforeach
</ul>
@include('partials.nav', page)
<form method=\"post\" action=\"{{ url(post.link()) }}\">@csrf(page.csrf)</form>
";

#[test]
fn writes_the_expected_code() {
    let views = [("layouts/app", APP), ("partials/nav", NAV), ("posts/show", SHOW)];
    let sources: Vec<Source> = views.iter().map(|(name, text)| Source::new(name, text)).collect();
    let uses = [String::from("crate::page::*"), String::from("crate::models::post::*")];
    let code = compile(&sources, &uses).unwrap();
    let golden = include_str!("golden.rs.txt").replace("\r\n", "\n");
    if code != golden {
        println!("{code}");
        panic!("the code above differs from golden.rs.txt");
    }
    assert_eq!(compile(&sources, &uses).unwrap(), code);
}

#[test]
fn finds_where_an_expression_ends() {
    assert_eq!(body(r#"{{ f(")", ')', "}}") }}"#), [r#"out.push_text(&format!("{}", f(")", ')', "}}")));"#]);
    assert_eq!(body("{{ {a}}}"), [r#"out.push_text(&format!("{}", {a}));"#]);
    assert_eq!(body("{{ a[{ 1 }]\n   .b }}"), [r#"out.push_text(&format!("{}", a[{ 1 }] .b));"#]);
    assert_eq!(
        body(r#"@if (a(")") && b == '(') x @endif"#),
        [r#"if a(")") && b == '(' {"#, r#"out.push_raw(" x ");"#, "}"]
    );
    assert_eq!(body(r##"{{ r#"")}}"# }}"##), [r##"out.push_text(&format!("{}", r#"")}}"#));"##]);
}

#[test]
fn takes_quotes_inside_a_quoted_attribute() {
    assert_eq!(
        body(r#"<input value="{{ form.get("place") }}">"#),
        [
            r#"out.push_raw("<input value=\"");"#,
            r#"out.push_text(&format!("{}", form.get("place")));"#,
            r#"out.push_raw("\">");"#,
        ]
    );
}

#[test]
fn keeps_plain_text_as_it_is() {
    let raw = |text: &str| vec![format!("out.push_raw({text});")];
    assert_eq!(body("a@b.c and a.b+c@d.e"), raw(r#""a@b.c and a.b+c@d.e""#));
    assert_eq!(body("@@if a@@b @ 5 @1"), raw(r#""@if a@b @ 5 @1""#));
    assert_eq!(body("$1 count(*) { x } {% y %}"), raw(r#""$1 count(*) { x } {% y %}""#));
    assert_eq!(body("a\\b\t\"é\"\u{202e}\r\nc"), raw(r#""a\\b\t\"é\"\u{202e}\nc""#));
    assert_eq!(body("a{{-- {{ b }} @if --}}c"), raw(r#""ac""#));
    assert_eq!(body(""), Vec::<String>::new());
}

#[test]
fn leaves_no_line_for_a_directive_alone_on_one() {
    assert_eq!(
        body("<b>\n  @if (a)\n  x\n  @elseif (b)\n  y\n  @else\n  z\n  @endif\n</b>"),
        [
            r#"out.push_raw("<b>\n");"#,
            "if a {",
            r#"out.push_raw("  x\n");"#,
            "} else if b {",
            r#"out.push_raw("  y\n");"#,
            "} else {",
            r#"out.push_raw("  z\n");"#,
            "}",
            r#"out.push_raw("</b>");"#,
        ]
    );
}

#[test]
fn passes_markup_by_reference() {
    assert_eq!(
        body("@args(a: &Html, b: Html)\n{!! a !!}{!! b !!}{!! &c !!}{!! d() !!}"),
        ["out.push_html(a);", "out.push_html(&(b));", "out.push_html(&c);", "out.push_html(&(d()));",]
    );
}

#[test]
fn checks_a_url_only_when_the_whole_expression_is_one() {
    assert_eq!(body("{{ url(a(1)) }}"), [r#"out.push_text(&coil::safe_url(&format!("{}", a(1))));"#]);
    assert_eq!(body("{{ url(a).len() }}"), [r#"out.push_text(&format!("{}", url(a).len()));"#]);
    assert_eq!(body("{{ my_url(a) }}"), [r#"out.push_text(&format!("{}", my_url(a)));"#]);
}

#[test]
fn keeps_css_rules_that_look_like_directives() {
    accepts("<style>@media (width > 10px) { a { color: red } } @font-face {}</style>");
    refuses("@media", "1:1: there is no directive `@media`");
}

#[test]
fn reports_what_never_ends() {
    refuses("a\n {{ b", "2:2: this never ends (add the missing `}}`)");
    refuses("{{ b(c", "1:1: this never ends (add the missing `)`)");
    refuses("{!! b", "1:1: this never ends (add the missing `!!}`)");
    refuses("{{-- b", "1:1: this comment never ends");
    refuses("{{ \"b }}", "1:4: this string never ends");
    refuses("x @if (a) b", "1:3: this `@if` never ends (add `@endif`)");
    refuses("@foreach (a in b) c", "1:1: this `@foreach` never ends (add `@endforeach`)");
    refuses(
        "@if (a)\nb@endif",
        "1:1: this `@if` never ends (the `@endif` on line 2 counts as text since it follows a letter",
    );
}

#[test]
fn reports_brackets_that_do_not_match() {
    refuses("{{ a) }}", "1:5: this `)` closes nothing (the expression ends with `}}`)");
    refuses("{{ (a] }}", "1:4: this `(` is closed by a `]` (add the missing `)`)");
    refuses("{{ a( }}", "1:5: this `(` is closed by a `}`");
}

#[test]
fn reports_what_is_not_an_expression() {
    refuses("{{ }}", "1:1: there is nothing to print here");
    refuses("{{ $a }}", "1:4: names have no `$` in Rust");
    refuses("{{ 'ab' }}", "1:4: single quotes hold one character (strings take double quotes");
    refuses("{{ a; }}", "1:5: this is a statement");
    refuses("{{ a // b\n }}", "1:6: a comment can't go in an expression");
}

#[test]
fn reports_misused_directives() {
    refuses("a @endif", "1:3: `@endif` has no `@if`");
    refuses("@else", "1:1: `@else` has no `@if`");
    refuses("@endforeach", "1:1: `@endforeach` has no `@foreach`");
    refuses("@if (a) @endforeach", "1:9: expected `@endif`, and found `@endforeach` (close the `@if` on line 1 first)");
    refuses("@foreach (a in b) @endif", "1:19: expected `@endforeach`, and found `@endif`");
    refuses("@if (a) @else @elseif (b) @endif", "1:15: `@elseif` comes after `@else`");
    refuses("@if a @endif", "1:1: `@if` needs parentheses (write `@if (condition)`)");
    refuses("@if () @endif", "1:1: `@if` has nothing in its parentheses");
    refuses("@foreach (posts) @endforeach", "1:1: `@foreach` needs a name and what to go through");
    refuses("@csrf", "1:1: `@csrf` needs parentheses (pass the session's token");
    refuses("@endfi", "there is no directive `@endfi` (did you mean `@endif`?; for a literal `@`, write `@@endfi`)");
    refuses("@extends('a')", "use `@layout('layouts.app', ..)`");
}

#[test]
fn reports_bad_arguments() {
    refuses("<p>\n@args(a: u8)", "2:1: `@args` has to come first");
    refuses("@args(a: u8)@args(b: u8)", "1:13: this is the second `@args`");
    refuses("@args(a)", "1:1: `a` has no type");
    refuses("@args(1a: u8)", "`1a: u8` isn't a name and a type");
    refuses("@args(type: u8)", "`type: u8` isn't a name and a type");
    refuses("@args(out: u8)", "the generated code uses the name `out` itself");
    refuses("@args(a: u8, a: u8)", "there are two arguments called `a`");
    let code = compile_all(&[("a", "@args(a: &[(u8, u8)], b: fn(u8, u8) -> Vec<A<u8, u8>>, c: u8,)")]).unwrap();
    assert!(code.contains("pub fn a(a: &[(u8, u8)], b: fn(u8, u8) -> Vec<A<u8, u8>>, c: u8) -> Html {"), "{code}");
}

#[test]
fn reports_calls_to_views_that_do_not_fit() {
    refuses("@include(nav)", "1:1: `@include` needs the view's name in quotes");
    refuses("@include('nav' page)", "1:1: expected a comma after the view's name");
    refuses("@if (a) @layout('b') @endif", "1:9: `@layout` is inside a block");
    refuses("@include('nav')", "1:1: there is no views/nav.coil.html (run `coil make:view nav` to add it)");

    let first = |views: &[(&str, &str)]| compile_all(views).unwrap_err()[0].to_string();
    let found = first(&[("partials/nav", ""), ("a", "@include('partials.nva')")]);
    assert!(found.contains("did you mean `partials.nav`?"), "{found}");
    let found = first(&[("app", "@args(slot: Html)"), ("a", "@layout('app')")]);
    assert!(found.contains("views/app.coil.html has no slot"), "{found}");
    let found = first(&[("posts/show", ""), ("posts_show", "")]);
    assert!(found.contains("would both be the function `posts_show`"), "{found}");
    for name in ["blog-post", "Post", "1st", "loop"] {
        assert!(first(&[(name, "")]).contains("rename the file") || first(&[(name, "")]).contains("name the file"));
    }
}

#[test]
fn refuses_views_that_always_render_themselves() {
    let errors =
        compile_all(&[("a", "@include('b')"), ("b", "<p>\n@include('a')"), ("c", "@include('a')")]).unwrap_err();
    let places: Vec<(&str, usize)> = errors.iter().map(|it| (it.file.as_str(), it.line)).collect();
    assert_eq!(places, [("views/a.coil.html", 1), ("views/b.coil.html", 2)]);
    accepts("@args(n: u8)@if (n > 0)@include('a', n - 1)@endif");
}

#[test]
fn reports_every_template_with_an_error() {
    let errors = compile_all(&[("a", "{{"), ("b", ""), ("c", "@endif")]).unwrap_err();
    assert_eq!(errors.len(), 2);
    assert_eq!(
        errors[1].to_string(),
        "error: `@endif` has no `@if`\n  --> views/c.coil.html:1:1\n  hint: remove it, or add the `@if`\n"
    );
}

#[test]
fn refuses_values_where_escaping_is_not_enough() {
    refuses("<script>let a = {{ b }}</script>", "1:17: `{{ }}` can't go inside `<script>`: a script doesn't decode");
    refuses("<SCRIPT src=x>'{{ b }}'", "inside `<script>`");
    refuses("<style>a { color: {{ b }} }</style>", "inside `<style>`: CSS doesn't decode");
    refuses("<a onclick=\"go('{{ b }}')\">", "in the value of `onclick`: the browser decodes the escapes");
    refuses("<a ONCLICK = 'go({{ b }})'>", "in the value of `onclick`");
    refuses("<a hx-on:click=\"{{ b }}\">", "in the value of `hx-on:click`");
    refuses(
        "<a class={{ b }}>",
        "in the unquoted value of `class`: a space in the value would start another attribute",
    );
    refuses("<a class=a{{ b }}>", "add quotes, as in `class=\"{{ value }}\"`");
    refuses("<a href=/a/{{ b }}>", "in the unquoted value of `href`");
    refuses("<a {{ b }}>", "inside a `<a>` tag: the value could add any attribute");
    refuses("<a data-{{ b }}=\"c\">", "inside a `<a>` tag");
    refuses("<{{ b }}>", "right after a `<`: the value could name any tag");
    refuses("<h{{ b }}>", "in a tag's name");
    refuses("<p style=\"width: {{ b }}%\">", "in the value of `style`");
    refuses("<iframe srcdoc=\"{{ b }}\">", "in the value of `srcdoc`");
    refuses("<!doctype {{ b }}>", "in a `<!` declaration");
}

#[test]
fn refuses_a_bare_value_at_the_start_of_a_url() {
    for name in ["href", "src", "action", "formaction", "HREF"] {
        refuses(&format!("<a {name}=\"{{{{ b }}}}\">"), "at the start of a URL, the value could be `javascript:`");
        accepts(&format!("<a {name}=\"{{{{ url(b) }}}}\">"));
        accepts(&format!("<a {name}=\"/posts/{{{{ b }}}}\">"));
    }
    refuses("<a href=\" {{ b }}\">", "wrap it, as in `{{ url(value) }}`");
    refuses("<a href=\"java{{ b }}\">", "at the start of a URL");
    refuses("<a href=\"{{ url(a) }}{{ b }}\">", "at the start of a URL");
    refuses("<a href=\"JavaScript:go({{ b }})\">", "the browser runs this URL as code");
    refuses("<a href=\"javascript:go({{ url(b) }})\">", "the browser runs this URL as code");
    refuses("<a href=\"@if (a)/x/@endif{{ b }}\">", "at the start of a URL");
    accepts("<a href=\"@if (a)/x/@else/y/@endif{{ b }}\">");
    accepts("<a href=\"{{ url(a) }}/{{ b }}?c={{ d }}\">");
    accepts("<a href=\"#{{ b }}\">");
    accepts("<a href='mailto:{{ b }}'>");
}

#[test]
fn accepts_values_where_escaping_is_enough() {
    accepts("<p class=\"a {{ b }}\" title='{{ c }}'>{{ d }}</p>");
    accepts("<textarea>\n{{ b }}</textarea><title>{{ c }}</title>{{ d }}");
    accepts("<script src=\"/a.js\"></script><p>{{ b }}</p>");
    accepts("<script>if (a < b) x = '</p>'</script >{{ b }}");
    accepts("<!-- it's <a onclick=\" {{ b }} -->{{ c }}<!--> {{ d }}");
    accepts("a < {{ b }} && c > d");
    accepts("<br/>{{ b }}<input disabled value=\"{{ c }}\" />{{ d }}");
}

#[test]
fn follows_the_branches_of_a_tag() {
    accepts("<option @if (a) selected @endif value=\"{{ b }}\">{{ c }}</option>");
    accepts("<p class=\"a @if (b) c @endif\" @if (d) title=\"{{ e }}\" @endif>{{ f }}</p>");
    accepts("@if (a) <a href=\"/\"> @else <span> @endif {{ b }}");
    refuses("<p @if (a) title=\" @endif>", "this `@if` starts and ends in different places");
    refuses("<p @if (a) > @else title=\" @endif", "the branches of this `@if` end in different places");
    refuses("@foreach (a in b) <p @endforeach>", "this `@foreach` starts and ends in different places");
}

#[test]
fn refuses_whole_html_inside_a_tag() {
    refuses("<p title=\"{!! a !!}\">", "`{!! !!}` prints whole HTML, so it can't go in the value of `title`");
    refuses("<script>{!! a !!}</script>", "so it can't go inside `<script>`");
    refuses("<form @csrf(a)>", "`@csrf` prints an `<input>`");
    refuses("<p @include('a')>", "`@include` prints whole HTML");
    refuses("<p title=\"a", "the template ends in the value of `title`");
    refuses("<script>", "the template ends inside `<script>`");
}

#[test]
fn says_which_template_line_made_a_line() {
    let views = [("layouts/app", APP), ("posts/show", "@layout('layouts.app', \"a\")\n<p>\n\n{{ missing }}\n</p>")];
    let code = compile_all(&views).unwrap();
    let line = |text: &str| code.lines().position(|it| it.contains(text)).unwrap() + 1;
    assert_eq!(origin(&code, line("missing")), Some((String::from("views/posts/show.coil.html"), 4)));
    assert_eq!(origin(&code, line("pub fn layouts_app")), Some((String::from("views/layouts/app.coil.html"), 1)));
    assert_eq!(origin(&code, line("layouts_app(\"a\", &out)")), Some((String::from("views/posts/show.coil.html"), 1)));
    assert_eq!(origin(&code, 1), None);
}

#[test]
fn compiles_the_demo() {
    let demo = Path::new(env!("CARGO_MANIFEST_DIR")).join("../apps/demo");
    let sources = load(&demo).unwrap();
    assert!(sources.iter().any(|it| it.name == "pages/break_it"));
    let code = compile(&sources, &[]).unwrap_or_else(|errors| panic!("{}", errors[0]));
    assert!(code.contains("pub fn pages_break_it(page: &Page, text: &str, escaped: &str, found: &str) -> Html {"));
    assert!(code.contains("for kind in SPECIES {"));
}
