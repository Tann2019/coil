use coil_http::{Method, Request};
use coil_validate::{Errors, Form, MAX_VALUE};

fn form(fields: &[(&str, &str)]) -> Form {
    Form::new(&Request::new(Method::Post, "/").with_form(fields))
}

/// The error of the field `x`, after a rule ran on this value.
fn error(value: &str, rule: fn(Form) -> Form) -> Option<String> {
    let form = rule(form(&[("x", value)]));
    assert_eq!(form.fails(), form.errors().first("x").is_some());
    form.errors().first("x").map(String::from)
}

fn passes(value: &str, rule: fn(Form) -> Form) -> bool {
    error(value, rule).is_none()
}

#[test]
fn a_form_with_no_errors() {
    let form = form(&[("title", "  A title \n")]).required("title").max("title", 7);
    assert!(!form.fails());
    assert!(form.errors().is_empty());
    assert_eq!(form.get("title"), "A title");
    assert_eq!(form.get("other"), "");
}

#[test]
fn messages_name_the_field_in_words() {
    let form = form(&[("post_title", "abc"), ("e-mail", "x"), ("a", "x"), ("b", "x"), ("c", "x"), ("d", "x")])
        .max("post_title", 1)
        .email("e-mail")
        .required("first_name")
        .min("a", 2)
        .same("b", "post_title")
        .one_of("c", &["y"])
        .integer("d");
    let want = [
        ("post_title", "The post title can't be longer than 1 character."),
        ("e-mail", "The e mail needs to be an email address, like name@example.com."),
        ("first_name", "The first name is required."),
        ("a", "The a needs at least 2 characters."),
        ("b", "The b doesn't match the post title."),
        ("c", "Choose one of the options for the c."),
        ("d", "The d needs to be a whole number."),
    ];
    for (field, message) in want {
        assert_eq!(form.errors().first(field), Some(message));
    }
    assert_eq!(form.errors().all().len(), want.len());
}

#[test]
fn each_field_keeps_its_first_error() {
    let mut form = form(&[("x", "ab")]).min("x", 3).email("x").max("x", 1);
    form.fail("x", "Later.");
    assert_eq!(form.errors().first("x"), Some("The x needs at least 3 characters."));
    assert_eq!(form.errors().all().len(), 1);
}

#[test]
fn a_handler_can_fail_a_form() {
    let mut form = form(&[("email", "a@b.co")]).email("email");
    assert!(!form.fails());
    form.fail("email", "That email is taken.");
    assert!(form.fails());
    assert_eq!(form.errors().first("email"), Some("That email is taken."));
    assert_eq!(form.errors().first("other"), None);
}

#[test]
fn required_needs_more_than_spaces() {
    for bad in ["", " ", "\t\r\n ", "\u{a0}\u{3000}"] {
        assert!(!passes(bad, |form| form.required("x")));
    }
    assert!(passes("0", |form| form.required("x")));
    assert!(form(&[]).required("x").fails());
    assert!(form(&[("password", "   ")]).required("password").fails());
}

#[test]
fn lengths_are_in_characters() {
    assert!(passes("ééé\u{1F40D}", |form| form.max("x", 4).min("x", 4)));
    assert!(!passes("ééé\u{1F40D}", |form| form.max("x", 3)));
    assert!(!passes("ééé\u{1F40D}", |form| form.min("x", 5)));
    // A browser sends a line break as two.
    assert!(passes("a\r\nb\r\nc", |form| form.max("x", 5).min("x", 5)));
    assert!(passes("a\n\nb\rc", |form| form.max("x", 6).min("x", 6)));
}

#[test]
fn optional_fields_may_be_empty() {
    for form in [form(&[]), form(&[("x", "")]), form(&[("x", "  ")])] {
        let form = form.min("x", 5).max("x", 9).email("x").integer("x").one_of("x", &["a"]);
        assert!(!form.fails());
    }
}

#[test]
fn emails() {
    for good in ["a@b.co", "first.last+tag@mail.example.com", "o'brien@example.com", "x_y@1-2.org", "a@xn--bcher-kva.example"] {
        assert!(passes(good, |form| form.email("x")), "{good}");
    }
    let long = format!("{}@example.com", "a".repeat(65));
    let longer = format!("a@{}.com", ["b".repeat(63), "b".repeat(63), "b".repeat(63), "b".repeat(63)].join("."));
    let label = format!("a@{}.com", "b".repeat(64));
    for bad in [
        "a", "@", "a@", "@b.co", "a@b", "a@b.", "a@.co", "a@b..co", "a@@b.co", "a@b@c.co", ".a@b.co", "a.@b.co", "a..b@c.co",
        "a b@c.co", "a@b c.co", "a@-b.co", "a@b-.co", "a@b_c.co", "a\n@b.co", "a@b.co\r\nBcc: c@d.co", "a\0@b.co", "é@b.co",
        "a@é.co", "<a@b.co>", "a,b@c.co", "a@b.co,c@d.co", "\"a\"@b.co", &long, &longer, &label,
    ] {
        assert!(!passes(bad, |form| form.email("x")), "{bad:?}");
    }
}

#[test]
fn integers() {
    for good in ["0", "-1", "007", "9223372036854775807", "-9223372036854775808", " 5 "] {
        assert!(passes(good, |form| form.integer("x")), "{good}");
    }
    for bad in ["+1", "1.0", "1e3", "0x1", "1 000", "-", "--1", "9223372036854775808", "٣", "a"] {
        assert!(!passes(bad, |form| form.integer("x")), "{bad}");
    }
}

#[test]
fn one_of_is_exact() {
    assert!(passes("red", |form| form.one_of("x", &["green", "red"])));
    for bad in ["Red", "re", "redd", "green,red"] {
        assert!(!passes(bad, |form| form.one_of("x", &["green", "red"])));
    }
    assert!(!passes("red", |form| form.one_of("x", &[])));
}

#[test]
fn same_also_compares_what_is_missing() {
    let check = |fields: &[(&str, &str)]| !form(fields).same("password_again", "password").fails();
    assert!(check(&[("password", "abc"), ("password_again", "abc")]));
    assert!(!check(&[("password", "abc"), ("password_again", "abd")]));
    assert!(!check(&[("password", "abc"), ("password_again", "abc ")]));
    assert!(!check(&[("password", "abc"), ("password_again", "")]));
    assert!(!check(&[("password", "abc")]));
    assert!(!check(&[("password_again", "abc")]));
    assert!(check(&[]));
}

#[test]
fn old_never_gives_a_secret() {
    let names = ["password", "password_again", "current_password", "Password", "newPassword2", "_token", "api_token", "X_TOKEN"];
    for name in names {
        let form = form(&[(name, "secret")]);
        assert_eq!((form.get(name), form.old(name)), ("secret", ""), "{name}");
    }
    let form = form(&[("email", " a@b.co "), ("password", "x")]).min("password", 5);
    assert_eq!(form.old("email"), "a@b.co");
    assert_eq!(form.old("other"), "");
    // No message repeats a value either.
    assert_eq!(form.errors().first("password"), Some("The password needs at least 5 characters."));
}

#[test]
fn a_password_is_the_one_that_input_gives() {
    let request = Request::new(Method::Post, "/").with_form(&[("password", " a b ")]);
    let form = Form::new(&request).min("password", 5).max("password", 5);
    assert!(!form.fails());
    assert_eq!(Some(form.get("password")), request.input("password").as_deref());
}

#[test]
fn fill_is_only_for_what_was_not_sent() {
    let long = "x".repeat(MAX_VALUE + 1);
    let filled = form(&[("a", "sent"), ("b", "")]).fill("a", "start").fill("b", "start").fill("c", " start ").fill("d", &long);
    assert!(!filled.fails());
    assert_eq!((filled.get("a"), filled.get("b"), filled.get("c")), ("sent", "", "start"));
    assert_eq!(filled.get("d").len(), MAX_VALUE + 1);
    assert_eq!(filled.old("c"), "start");
    assert!(!form(&[]).fill("x", "a").required("x").fails());
    assert_eq!(form(&[]).fill("password", "a").old("password"), "");
}

#[test]
fn the_form_comes_before_the_query_and_the_first_value_counts() {
    let request = Request::new(Method::Post, "/?a=query&b=query").with_form(&[("a", "form"), ("a", "second")]);
    let form = Form::new(&request);
    assert_eq!((form.get("a"), form.get("b")), ("form", "query"));
    for name in ["a", "b"] {
        assert_eq!(Some(form.get(name)), request.input(name).as_deref());
    }
}

#[test]
fn huge_inputs_are_limited() {
    let fits = "x".repeat(MAX_VALUE);
    assert_eq!(form(&[("note", &fits)]).get("note").len(), MAX_VALUE);
    let big = "x".repeat(MAX_VALUE + 1);
    let one = form(&[("long_note", &big), ("a", "b")]).required("long_note");
    assert_eq!((one.get("long_note"), one.get("a")), ("", "b"));
    assert_eq!(one.errors().first("long_note"), Some("The long note is too long."));

    let name = "n".repeat(101);
    let named = form(&[(&name, "x")]);
    assert!(!named.fails());
    assert_eq!(named.get(&name), "");

    let mut request = Request::new(Method::Post, "/");
    request.body = (0..100_000).map(|i| format!("f{i}=1&")).collect::<String>().into_bytes();
    let many = Form::new(&request);
    assert_eq!((many.get("f0"), many.get("f99999")), ("1", ""));
    request.body = (0..=255).cycle().take(1 << 20).collect();
    Form::new(&request);
}

#[test]
fn errors_start_empty() {
    let errors = Errors::default();
    assert!(errors.is_empty());
    assert_eq!(errors.clone().first(""), None);
}

#[test]
fn refuses_a_nul() {
    let request = Request::new(Method::Post, "/").with_form(&[("title", "a\0b"), ("other", "fine")]);
    let form = Form::new(&request);
    assert!(form.fails() && form.get("title").is_empty() && form.get("other") == "fine");
}
