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
    refuses("<{{ b }}>", "right after a `<`: the two would make a tag, and the value could name any tag");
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
    refuses("<a href=\"{{ url(a) }}{{ b }}\">", "right after `{{ url(..) }}`, another value could change the scheme");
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
    accepts("<!-- it's <a onclick=\" b -->{{ c }}<!--> {{ d }}");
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

/// Each of these was accepted once, and let a value run as a script or leave its place.
#[track_caller]
fn refuses_each(cases: &[(&str, &str)]) {
    for (text, expected) in cases {
        refuses(text, expected);
    }
}

#[test]
fn starts_a_comment_only_at_two_dashes() {
    const LEGACY: &str = "<!DOCTYPE html PUBLIC \"-//W3C//DTD XHTML 1.0 Transitional//EN\" \
        \"http://www.w3.org/TR/xhtml1/DTD/xhtml1-transitional.dtd\">\n";
    refuses(&format!("{LEGACY}<script>var a = {{{{ x }}}};</script>\n<!-- footer -->"), "2:17: `{{ }}` can't go inside `<script>`");
    refuses(&format!("{LEGACY}<a href=\"{{{{ x }}}}\">a</a>\n<!-- footer -->"), "at the start of a URL");
    refuses(&format!("{LEGACY}<p onclick=\"{{{{ x }}}}\">a</p>\n<!-- footer -->"), "in the value of `onclick`");
    refuses(
        "<!DOCTYPE html SYSTEM \"about:legacy-compat\">\n<a href=\"{{ x }}\">link</a>\n<!-- end -->",
        "at the start of a URL",
    );
    accepts(&format!("{LEGACY}<p title=\"{{{{ x }}}}\">{{{{ y }}}}</p>"));
    // A browser ends `<!-x>` and a doctype at the first `>`, quoted or not.
    refuses("<!-x><script>{{ x }}</script><!-- -->", "inside `<script>`");
    refuses("<!doctype html \"><script>{{ x }}</script>\">", "inside `<script>`");
    refuses("<!-{{ x }}>", "in a `<!` declaration");
    accepts("<!doctype html><!----><!-->{{ x }}<!--->{{ y }}<!-- a --!>{{ z }}");
}

#[test]
fn ends_a_comment_where_a_browser_does() {
    refuses_each(&[
        ("<!-- a --!!><p title=\"--><script>{{ x }}</script>\"></p>", "inside `<script>`"),
        ("<!-- a --!-><p title=\"--><img src=\"/a\" onerror=\"{{ x }}\">\"></p>", "in the value of `onerror`"),
        ("<!-- a --!><script>{{ x }}</script>", "inside `<script>`"),
        ("<!-- <!--><script>{{ x }}</script>", "inside `<script>`"),
    ]);
    accepts("<!-- a --!><p title=\"{{ x }}\">-->{{ y }}</p>");
    accepts("<!-- a -- b --- c ---><p>{{ x }}</p>");
    accepts("<!-- a - -><script>-->{{ x }}</script>");
}

#[test]
fn refuses_a_value_in_a_comment() {
    refuses(
        "<!-- by {{ x }} -->",
        "1:9: `{{ }}` can't go in a `<!-- -->` comment: the value could end the comment, as `--` does before a `>`, and \
         the rest would be read as HTML (use `{{-- --}}` for a comment",
    );
    refuses("<!--{{ x }}><script>{{ y }}</script>-->", "1:5: `{{ }}` can't go in a `<!-- -->` comment");
    refuses("<!-- {{ x }}><img src=\"/a\" onerror=\"{{ y }}\">-->", "in a `<!-- -->` comment");
    refuses("<? {{ x }} ?>", "in what a browser takes as a comment, up to the next `>`");
    refuses("<!-- {!! x !!} -->", "`{!! !!}` prints whole HTML, so it can't go in a `<!-- -->` comment");
    accepts("<!-- by x -->{{-- {{ x }} --}}<p>{{ x }}</p>");
}

#[test]
fn reads_what_a_browser_takes_as_a_comment() {
    refuses_each(&[
        ("</ a=\"><script>{{ x }}</script>\">", "inside `<script>`"),
        ("</3 <p title=\"><img src=\"/a\" onerror=\"{{ x }}\">\">", "in the value of `onerror`"),
        ("<? <p title=\"><script>{{ x }}</script>\">", "inside `<script>`"),
        ("<?php echo \"> <a href=\"{{ x }}\"> ?>", "at the start of a URL"),
        ("<![CDATA[ <p title=\"><script>{{ x }}</script>\"> ]]>", "inside `<script>`"),
        ("</{{ x }}>", "right after a `</`"),
    ]);
    accepts("<?xml version=\"1.0\"?><p title=\"{{ x }}\">{{ y }}</p>");
    accepts("</>{{ x }}</ ><p>{{ y }}</p>");
    accepts("<?php echo \"<script>\" ?>{{ x }}");
}

#[test]
fn lets_only_a_path_follow_a_checked_url() {
    refuses_each(&[
        ("<a href=\"{{ url(s) }}://{{ h }}\">", "right after `{{ url(..) }}`, this could change the scheme"),
        ("<a href=\"{{ url(s) }}script:{{ h }}\">", "right after `{{ url(..) }}`, this could change the scheme"),
        ("<a href=\"{{ url(s) }}script:alert(1)\">", "only a `/`, `?` or `#` may follow it"),
        ("<a href=\"{{ url(s) }}{{ url(h) }}\">", "right after `{{ url(..) }}`, another value could change the scheme"),
        ("<a href=\"{{ url(s) }}\n:x\">", "1:22: right after `{{ url(..) }}`"),
        ("<a href=\"{{ url(s) }}@if (a):@endif//x\">", "right after `{{ url(..) }}`"),
        ("<a href=\"java{{ url(s) }}\">", "`url(..)` checks a whole address"),
        ("<a href=\"j{{ url(s) }}\">", "put `{{ url(..) }}` first in the value"),
    ]);
    accepts("<a href=\"{{ url(s) }}\">{{ url(t) }}</a><a href=\"{{ url(s) }}/a/{{ b }}\"><a href=\"{{ url(s) }}#{{ b }}\">");
    accepts("<a href=\"{{ url(s) }}?a={{ b }}&amp;c={{ url(d) }}\"><a href=\"  {{ url(s) }}\">");
    accepts("<a href=\"{{ url(s) }}@if (a)/x @endif\"><a title=\"{{ url(s) }}{{ t }}:\">");
}

#[test]
fn refuses_a_value_that_could_name_another_site() {
    refuses(
        "<a href=\"/{{ x }}\">",
        "after a lone `/`, a value that starts with another `/` would name any site, as in `//example.com` (write \
         more of the path first, as in `/posts/{{ id }}`",
    );
    refuses_each(&[
        ("<form method=\"post\" action=\"/{{ x }}\">", "after a lone `/`"),
        ("<a href=\"\\{{ x }}\">", "after a lone `/`"),
        ("<a href=\" \t/\n{{ x }}\">", "after a lone `/`"),
        ("<a href=\"/{{ url(x) }}\">", "after a lone `/`"),
        ("<a href=\"@if (a)/@else/x @endif{{ x }}\">", "after a lone `/`"),
    ]);
    accepts("<a href=\"/a{{ x }}\"><a href=\"//{{ host }}/a\"><a href=\"/?{{ x }}\"><a href=\"./{{ x }}\"><a href=\"?{{ x }}\">");
}

#[test]
fn takes_only_local_paths_where_an_address_loads_into_the_page() {
    for (tag, name) in [
        ("script", "src"),
        ("base", "href"),
        ("link", "href"),
        ("iframe", "src"),
        ("frame", "src"),
        ("object", "data"),
        ("embed", "src"),
        ("my-widget", "src"),
        ("button", "hx-get"),
        ("form", "data-hx-post"),
    ] {
        let with = |value: &str| format!("<{tag} {name}=\"{value}\">@if (a)</{tag}>@endif");
        let with = |value: &str| with(value).replace("@if (a)</base>@endif", "").replace("@if (a)</embed>@endif", "");
        let with = |value: &str| match tag {
            "script" | "iframe" => format!("<{tag} {name}=\"{value}\"></{tag}>"),
            _ => with(value).replace("@if (a)", "").replace("@endif", ""),
        };
        refuses(&with("{{ url(x) }}"), &format!("`url(..)` lets any site through, and what `<{tag} {name}>` loads"));
        refuses(&with("{{ x }}"), "with nothing fixed before it, the value could name any site");
        refuses(&with("/{{ x }}"), "the value could name any site");
        refuses(&with("https://{{ x }}/a.js"), "the value could name any site");
        refuses(&with("h{{ x }}"), "the value could name any site");
        refuses(&with("//cdn.example/{{ x }}"), &format!("write the start of a path on this site before it, as in `{name}=\"/files/"));
        refuses(&with("javascript:{{ x }}"), "the browser runs this URL as code");
        accepts(&with("/js/{{ x }}.js"));
        accepts(&with("js/{{ x }}"));
        accepts(&with("#{{ x }}"));
        accepts(&with("https://cdn.example/a.js"));
    }
    refuses("<svg><script href=\"{{ url(x) }}\"/></svg>", "`url(..)` lets any site through");
    refuses("<svg><script xlink:href=\"{{ url(x) }}\"/></svg>", "`url(..)` lets any site through");
    accepts("<img src=\"{{ url(x) }}\"><video poster=\"{{ url(x) }}\"></video><svg><use href=\"{{ url(x) }}\"/></svg>");
    accepts("<form action=\"{{ url(x) }}\"><button formaction=\"{{ url(y) }}\">a</button></form>");
}

#[test]
fn reads_a_loop_from_where_it_ends() {
    refuses(
        "@foreach (x in xs){{ x }}<@endforeach<p>hi</p>",
        "1:1: this `@foreach` starts and ends in different places: in plain text, and right after a `<` (for a \
         less-than sign, write `&lt;`",
    );
    refuses_each(&[
        ("<p title=\"@foreach (x in xs){{ x }}\" data-x=\"@endforeach\">", "this `@foreach` starts and ends in different places"),
        ("<a href=\"@foreach (x in xs){{ url(x) }}@endforeach\">", "right after `{{ url(..) }}`, another value"),
        ("<a href=\"@foreach (x in xs)/{{ y }}@endforeach\">", "after a lone `/`"),
        ("<a href=\"@foreach (x in xs)j @endforeach{{ y }}\">", "at the start of a URL"),
        ("<a href=\"@foreach (x in xs)j @endforeach @foreach (y in ys)avascript: @endforeach{{ z }}\">", "the browser runs this URL as code"),
        ("<p @foreach (x in xs) title @endforeach=\"{{ y }}\">", "this `=` follows an attribute's name only on some of the ways here"),
        ("<textarea>@foreach (x in xs){{ x }}</@endforeach</textarea>", "this `@foreach` starts and ends in different places"),
    ]);
    accepts("<p @foreach (x in xs) data-a @endforeach>{{ y }}</p>");
    accepts("<ul>@foreach (x in xs)<li class=\"@foreach (y in ys) {{ y }}@endforeach\">{{ x }}</li>@endforeach</ul>");
    accepts("<a href=\"/tags/@foreach (x in xs){{ x }},@endforeach\">");
    accepts("<a href=\"/a/@foreach (x in xs)x/@endforeach{{ y }}\">");
    refuses("<a href=\"@foreach (x in xs)x @endforeach/{{ y }}\">", "after a lone `/`");
}

#[test]
fn follows_every_way_through_the_branches() {
    refuses_each(&[
        ("<a href=\"@if (a)ja @else j @endif avascript:{{ x }}\">", "the browser runs this URL as code"),
        ("<a href=\"@if (a)j @endif{{ url(x) }}\">", "`url(..)` checks a whole address"),
        ("<p @if (a) title @endif=\"{{ x }}\">", "1:24: this `=` follows an attribute's name only on some of the ways here"),
        ("<p @if (a) title @else class @endif=\"{{ x }}\">", "this `=` follows an attribute's name only on some"),
        ("@if (a)<@endif a title=\"<script>{{ x }}</script>\">", "this `@if` starts and ends in different places: in plain text, and right after a `<`"),
        ("<script>@if (a)<@endif/script>{{ x }}", "this `@if` starts and ends in different places"),
        ("<!-- @if (a)--!@endif>{{ x }}", "this `@if` starts and ends in different places"),
        ("<title>@if (a)<@endif/title><script>{{ x }}</script>", "this `@if` starts and ends in different places"),
        ("<svg>@if (a)<g>@endif<title>{{ x }}</title></svg>", "this `@if` starts and ends in different places: inside `<svg>`, and inside `<g>` in an `<svg>`"),
        ("<meta content=\"{{ x }}\" @if (a) http-equiv=\"refresh\" @endif>", "this `<meta>` has a value in its `content`"),
        ("<meta @if (a) http-equiv=\"refresh\" @endif content=\"{{ x }}\">", "with `http-equiv`, it can send the visitor elsewhere"),
    ]);
    accepts("<input @if (a) checked @else disabled @endif>{{ x }}");
    accepts("<input @if (a) checked @elseif (b) disabled @endif value=\"{{ x }}\">");
    accepts("<a href=\"@if (a)/x/@else#@endif{{ x }}\">");
}

#[test]
fn reads_tags_with_the_whitespace_of_html() {
    refuses_each(&[
        ("<p title=\u{a0}\"{{ x }}\">a</p>", "in the unquoted value of `title`"),
        ("<p title=\u{b}\"{{ x }}\">a</p>", "in the unquoted value of `title`"),
        ("<p title=\u{2003}'{{ x }}'>a</p>", "in the unquoted value of `title`"),
        ("<script>var a = \"</script\u{a0}>\"; var b = {{ x }};</script>", "inside `<script>`"),
        ("<p\u{a0}title=\"{{ x }}\">", "in a tag's name"),
        ("<p title=\"a\"\u{a0}onclick=\"{{ x }}\">", "this isn't one of them"),
        ("<a\u{c}href=\"{{ x }}\">", "at the start of a URL"),
    ]);
    accepts("<p\u{c}title\r=\t\"{{ x }}\"\n>{{ y }}</p\r>{{ z }}");
    // A browser takes this as a tag of another name, not as a script.
    accepts("<script\u{a0}>{{ x }}</script>");
}

#[test]
fn refuses_a_comment_start_in_a_script() {
    refuses(
        "<script><!--\ndocument.write('<script src=\"/a.js\"></script>');\nvar id = {{ x }};\n//--></script>",
        "1:12: after `<!--` in a script, a browser may read past the `</script>` that follows (remove the `<!--`",
    );
    refuses("<script>var a = \"<!--<script>\";</script><p title=\"{{ x }}</script>\">", "after `<!--` in a script");
    accepts("<script>if (a <! b) { c-- > d }</script><style><!-- a {} --></style><textarea><!-- a --></textarea>{{ x }}");
}

#[test]
fn reads_svg_and_math_as_a_browser_does() {
    refuses_each(&[
        ("<svg><title><img src=\"/x\" onerror=\"{{ x }}\"></title></svg>", "in the value of `onerror`"),
        ("<svg><title><a title=\"{{ x }}\">a</a></title></svg>", "a browser reads a tag inside the `<title>` of an `<svg>` as HTML again"),
        ("<svg><title><a href=\"/a\">{{ x }}</a></title></svg>", "keep to text in the `<title>`"),
        ("<svg><textarea><img src=\"/x\" onerror=\"{{ x }}\"></textarea></svg>", "`coil check` can't follow what a browser makes of `<textarea>` inside `<svg>`"),
        ("<svg><style><img src=\"/x\" onerror=\"{{ x }}\"></style></svg>", "it is in a `<style>` of an `<svg>`"),
        ("<svg><style><img src=\"/x\"></style></svg>{{ x }}", "a browser ends the `<svg>` at this `<img>`"),
        ("<math><annotation-xml encoding=\"text/html\"><style><img src=\"/x\" onerror=\"{{ x }}\"></style></annotation-xml></math>", "can't follow what a browser makes of `<annotation-xml>` inside `<math>`"),
        ("<svg><script>{{ x }}</script></svg>", "it is in a `<script>` of an `<svg>`, where the browser decodes the escapes"),
        ("<svg><script><g title=\"{{ x }}\"/></script></svg>", "it is in a `<script>` of an `<svg>`"),
        ("<svg><style>a { fill: {{ x }} }</style></svg>", "it is in a `<style>` of an `<svg>`"),
        ("<math><mtext><img src=\"/x\" onerror=\"{{ x }}\"></mtext></math>", "in the value of `onerror`"),
        ("<math><mtext><b>{{ x }}</b></mtext></math>", "a browser reads a tag inside the `<mtext>` of a `<math>` as HTML again"),
        ("<svg><foreignObject><p>{{ x }}</p></foreignObject></svg>", "can't follow what a browser makes of `<foreignobject>`"),
        ("<svg><div>{{ x }}</div></svg>", "1:10: a browser ends the `<svg>` at this `<div>`, and reads what follows as HTML"),
        ("<div><svg></div><script>1//</svg>{{ x }}</script>", "`</div>` doesn't close the `<svg>` that is open in this `<svg>`"),
        ("<svg><g></svg>{{ x }}", "`</svg>` doesn't close the `<g>` that is open in this `<svg>` (inside `<svg>`, close each tag in order, or end it with `/>`)"),
        ("<svg><![CDATA[ {{ x }} ]]></svg>", "in a `<![CDATA[ ]]>` section"),
        ("<svg><![CDATA[ > ]]><script>{{ x }}</script></svg>", "in a `<script>` of an `<svg>`"),
        ("<svg><a><animate attributeName=\"href\" to=\"{{ x }}\"/><text y=\"20\">a</text></a></svg>", "an SVG animation can set any attribute with it"),
        ("<svg><a><set attributeName=\"xlink:href\" to=\"{{ x }}\"/></a></svg>", "an SVG animation can set any attribute"),
        ("<svg><a><animate attributeName=\"href\" values=\"{{ x }}\"/></a></svg>", "an SVG animation can set any attribute"),
        ("<svg><animate attributeName=\"{{ x }}\" to=\"javascript:a\"/></svg>", "an SVG animation can set any attribute"),
        ("<svg><a href=\"{{ x }}\"></a></svg>", "at the start of a URL"),
        ("<svg>@include('a')</svg>", "`@include` prints whole HTML, so it can't go inside `<svg>`, where a browser reads tags in another way"),
        ("<svg>{!! x !!}</svg>", "`{!! !!}` prints whole HTML, so it can't go inside `<svg>`"),
        ("<svg><g>", "the template ends inside `<g>` in an `<svg>`"),
        ("<math><mi>", "the template ends inside `<mi>` in a `<math>`"),
    ]);
    accepts("<svg viewBox=\"0 0 {{ w }} 10\" role=\"img\" aria-label=\"{{ a }}\"><title>{{ t }} &amp; <!-- c --></title><desc>{{ d }}</desc>\
        @foreach (bar in bars)<rect x=\"{{ bar.x }}\" width=\"4\" height=\"{{ bar.h }}\" fill=\"{{ bar.color }}\"/>@endforeach\
        <a href=\"{{ url(link) }}\"><text x=\"1\" y=\"2\">{{ label }}</text></a><g class=\"{{ c }}\"><path d=\"M0 0\"></path></g></svg>{{ after }}");
    accepts("<svg><style>@media (width > 1px) { a { fill: red } }</style><script href=\"/a.js\"/><![CDATA[ <script> ]]></svg><title>{{ t }}</title>");
    accepts("<math><mrow><mi>{{ x }}</mi><mo>+</mo><mn>{{ n }}</mn></mrow></math><svg/><title>{{ t }}</title><svg />{{ u }}");
}

#[test]
fn checks_text_in_a_title_as_tags_too() {
    refuses_each(&[
        ("<title><img src=\"/x\" onerror=\"{{ x }}\"></title>", "in some places a browser reads tags in a `<title>`, and then this value would be in the value of `onerror`"),
        ("<textarea><script>{{ x }}</script></textarea>", "and then this value would be inside `<script>`"),
        ("<textarea><p {{ x }}></textarea>", "and then this value would be inside a `<p>` tag"),
        ("<title>a <{{ x }}</title>", "it comes right after `<`, and the two could make or break the closing tag"),
        ("<textarea></texta{{ x }}rea><script>{{ y }}</script></textarea>", "it comes right after `</texta`"),
        ("<title><script></title>{{ x }}</script>", "in some places a browser reads tags in a `<title>`, and then this `</title>` would be inside `<script>`"),
        ("<textarea><a title=\"</textarea><script>{{ x }}</script>\">", "then this `</textarea>` would be in the value of `title`"),
        ("<textarea><!--</textarea>{{ x }}-->", "then this `</textarea>` would be in a `<!-- -->` comment"),
    ]);
    accepts("<title>{{ a }} &lt; {{ b }} | a < b</title><textarea name=\"a\">\n{{ c }}<b>{{ d }}</b> <p title=\"{{ e }}\">\n</textarea>{{ f }}");
    accepts("<textarea><script>var a = 1;</script><!-- b --></textarea>{{ x }}");
    accepts("<TITLE>{{ a }}</Title ><TextArea>{{ b }}</TEXTAREA\n>{{ c }}");
}

#[test]
fn refuses_values_in_tags_that_a_browser_may_read_either_way() {
    for tag in ["xmp", "iframe", "noembed", "noframes", "noscript"] {
        refuses(
            &format!("<{tag}>{{{{ x }}}}</{tag}>"),
            &format!("inside `<{tag}>`: a browser takes what is there as text or as tags, depending on its settings"),
        );
        refuses(&format!("<{tag}><p title=\"</{tag}><script>{{{{ x }}}}</script>\"></{tag}>"), "inside `<script>`");
        accepts(&format!("<{tag}><p title=\"</{tag}>{{{{ x }}}}"));
        accepts(&format!("<{tag}><script></{tag} a=\"b\">{{{{ x }}}}"));
    }
    refuses("<plaintext><script>{{ x }}</script>", "1:11: `<plaintext>` turns all that follows into text, and nothing ends it");
    refuses("<frameset><xmp><frame onload=\"1//</xmp>{{ x }}\">", "a browser drops most tags inside a `<frameset>`");
    refuses_each(&[
        ("<select><title><script>{{ x }}</script></title></select>", "older browsers drop `<title>` inside a `<select>`, and read what is in it as tags"),
        ("<select><style><script></style>{{ x }}</script></select>", "older browsers drop `<style>` inside a `<select>`"),
        ("<select><template></select></template><style><script></style>{{ x }}", "older browsers drop `<template>` inside a `<select>`"),
        ("<select><svg><title>{{ x }}</title></svg></select>", "older browsers drop `<svg>` inside a `<select>`"),
        ("<select>@include('a')</select>", "`@include` prints whole HTML, so it can't go inside `<select>`, where a browser drops most tags"),
        ("<select><option>a", "the template ends inside a `<select>`"),
    ]);
    accepts("<select name=\"a\">@foreach (x in xs)<option value=\"{{ x.id }}\" @if (x.on) selected @endif>{{ x.name }}</option>@endforeach</select>{{ y }}");
}

#[test]
fn ends_a_template_in_plain_text() {
    refuses("a <", "1:4: the template ends right after a `<` (for a less-than sign, write `&lt;`)");
    refuses("<p", "the template ends in a tag's name");
    refuses("</", "the template ends right after a `</`");
    refuses("<!-", "the template ends in a `<!` declaration");
    refuses("<!-- a", "the template ends in a `<!-- -->` comment");
    refuses("<? a", "the template ends in what a browser takes as a comment");
    refuses("<textarea>", "the template ends inside `<textarea>`");
    refuses("<svg>", "the template ends inside `<svg>`");
    refuses("<{!! b !!}", "`{!! !!}` prints whole HTML, so it can't go right after a `<`");
    refuses("@if (a) <@endif{!! b !!}", "this `@if` starts and ends in different places");
    accepts("a < b &lt;");
}

#[test]
fn refuses_an_entity_at_the_start_of_a_url() {
    refuses(
        "<a href=\"&#106;avascript:{{ x }}\">",
        "1:10: a `&` this early in an address could spell part of a scheme or a `/`, in a way that `coil check` can't \
         read (write the character itself, and keep `&amp;` for after the `?`)",
    );
    refuses_each(&[
        ("<a href=\"java&Tab;script:{{ x }}\">", "1:14: a `&` this early in an address"),
        ("<a href=\"/&#47;{{ x }}\">", "a `&` this early in an address"),
        ("<script src=\"https&#58;//{{ x }}/a.js\"></script>", "a `&` this early in an address"),
        ("<a href=\"&colon;\">", "a `&` this early in an address"),
    ]);
    accepts("<a href=\"/a?b=1&amp;c={{ x }}\"><a href=\"#&amp;{{ x }}\"><a title=\"&amp;{{ x }}\"><a href=\"a/&amp;{{ x }}\">");
}

#[test]
fn lets_values_only_into_attributes_that_it_knows() {
    let unknown = "`coil check` lets values into the attributes that it knows to be harmless, and this isn't one of them \
        (put the value in a `data-` attribute of your own, and read that from a script)";
    refuses("<p made-up=\"{{ x }}\">", &format!("1:13: `{{{{ }}}}` can't go in the value of `made-up`: {unknown}"));
    refuses_each(&[
        ("<meta http-equiv=\"refresh\" content=\"0;url={{ x }}\">", "with `http-equiv`, it can send the visitor elsewhere or change what the page may load"),
        ("<meta content=\"0;url={{ x }}\" HTTP-EQUIV=refresh>", "1:41: this `<meta>` has a value in its `content`"),
        ("<meta content=\"{{ x }}\" http-equiv>", "this `<meta>` has a value in its `content`"),
        ("<meta http-equiv=\"{{ x }}\" content=\"a\">", "it changes how the browser reads or guards the whole page"),
        ("<meta charset=\"{{ x }}\">", "it changes how the browser reads or guards the whole page"),
        ("<img srcset=\"{{ x }}\">", "it holds addresses in a form that isn't checked"),
        ("<a href=\"/a\" ping=\"{{ x }}\">", "it holds addresses in a form that isn't checked"),
        ("<object codebase=\"{{ x }}\"></object>", "it holds addresses in a form that isn't checked"),
        ("<script type=\"{{ x }}\" src=\"/a.js\"></script>", "it decides whether the script runs, and as what"),
        ("<link rel=\"{{ x }}\" href=\"/a\">", "it decides what the link loads into the page"),
        ("<iframe sandbox=\"{{ x }}\" src=\"/a\"></iframe>", "it sets what the framed page may do"),
        ("<iframe srcdoc=\"{{ x }}\"></iframe>", "reads the value as a whole page"),
        ("<button data-hx-on:click=\"{{ x }}\">", "then the attribute runs as code"),
        ("<button hx-on::after-request=\"{{ x }}\">", "then the attribute runs as code"),
        ("<button hx-vals=\"{{ x }}\">", "then the attribute runs as code"),
        ("<button hx-trigger=\"{{ x }}\">", "then the attribute runs as code"),
        ("<button hx-vars=\"{{ x }}\">", "then the attribute runs as code"),
        ("<button data-hx-vals=\"{{ x }}\">", "then the attribute runs as code"),
        ("<button ng-click=\"{{ x }}\">", "then the attribute runs as code"),
        ("<button data-ng-click=\"{{ x }}\">", "then the attribute runs as code"),
        ("<button x-on:click=\"{{ x }}\">", "then the attribute runs as code"),
        ("<button @@click=\"{{ x }}\">", "then the attribute runs as code"),
        ("<button :class=\"{{ x }}\">", "then the attribute runs as code"),
        ("<button v-html=\"{{ x }}\">", "then the attribute runs as code"),
        ("<button _=\"{{ x }}\">", "then the attribute runs as code"),
        ("<button data-bind=\"{{ x }}\">", "then the attribute runs as code"),
        ("<button data-on-click=\"{{ x }}\">", "then the attribute runs as code"),
        ("<button ONCLICK=\"{{ x }}\">", "then the attribute runs as code"),
        ("<button hx-ext=\"{{ x }}\">", "this isn't one of them"),
        ("<button data-hx-ext=\"{{ x }}\">", "this isn't one of them"),
        ("<button formaction=\"{{ x }}\">", "at the start of a URL"),
        ("<body background=\"{{ x }}\">", "it holds addresses in a form that isn't checked"),
        ("<p is=\"{{ x }}\">", "this isn't one of them"),
        ("<p xmlns:xlink=\"{{ x }}\">", "this isn't one of them"),
    ]);
    accepts("<meta name=\"description\" content=\"{{ a }}\"><meta property=\"og:title\" content=\"{{ b }}\">");
    accepts("<p id=\"a-{{ a }}\" class=\"{{ b }}\" title=\"{{ c }}\" lang=\"{{ d }}\" data-id=\"{{ e }}\" data-once=\"{{ f }}\" aria-label=\"{{ g }}\">");
    accepts("<input type=\"{{ a }}\" name=\"{{ b }}\" value=\"{{ c }}\" placeholder=\"{{ d }}\" maxlength=\"{{ e }}\" Value='{{ f }}'>");
    accepts("<img src=\"/a.png\" alt=\"{{ a }}\" width=\"{{ b }}\" height=\"{{ c }}\"><a rel=\"{{ d }}\" target=\"{{ e }}\" download=\"{{ f }}\">");
    accepts("<button hx-get=\"/items/{{ a }}\" hx-target=\"#item-{{ a }}\" hx-confirm=\"Delete {{ b }}?\" data-hx-swap=\"{{ c }}\">");
    accepts("<script nonce=\"{{ a }}\" src=\"/a.js\"></script><td colspan=\"{{ b }}\"></td></p title=\"{{ c }}\">");
}

#[test]
fn gives_a_clear_message_for_a_less_than_sign() {
    refuses(
        "<p>{{ a }} <{{ b }}</p>",
        "1:13: `{{ }}` can't go right after a `<`: the two would make a tag, and the value could name any tag, such as \
         `script` (for a less-than sign, write `&lt;`; for a tag, write its name out)",
    );
    accepts("<p>{{ a }} &lt;{{ b }} < {{ c }}</p>");
}

#[test]
fn leaves_braces_alone_in_a_script() {
    assert_eq!(
        body("<script>const a = `${1}`; if (a < 2 && b > 3) { x = \"{{\"; }</script><p>{{ c }}</p>"),
        [
            r#"out.push_raw("<script>const a = `${1}`; if (a < 2 && b > 3) { x = \"{{\"; }</script><p>");"#,
            r#"out.push_text(&format!("{}", c));"#,
            r#"out.push_raw("</p>");"#,
        ]
    );
    accepts("<SCRIPT>f({!!a})</SCRIPT>{{ b }}");
    refuses("<script>var a = {{ x }};</script>", "if this is the script's own `{{`, write it in two parts");
    refuses("<script></script><p>{{ a", "this never ends");
    refuses("<p>{{ \"</p><script>", "this string never ends");
}

#[test]
fn says_where_in_the_file_a_tag_is_wrong() {
    refuses("{{-- a --}}\n@if (a)\n  <b>\n@endif\n<svg>\n  me@@x <p>", "6:11: a browser ends the `<svg>` at this `<p>`");
    refuses("<style>\n@media a {}\n</style>\n<script>@x <!--", "4:15: after `<!--` in a script");
}
