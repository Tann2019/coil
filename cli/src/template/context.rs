//! Follows the HTML around each value, and refuses a value where escaping `& < > " '` wouldn't keep it harmless.
//!
//! It reads tags the way a browser's tokenizer does, as far as that decides where a value lands, and it refuses what
//! it can't follow instead of guessing. Each template starts and ends in plain HTML text, and the branches of an `@if`
//! have to leave off in the same place, so a template can be checked alone.
//!
//! What it holds to:
//!
//! - A value may go in text, in `<title>` and `<textarea>`, and in a quoted attribute that is on the list below. A new
//!   attribute is refused until someone adds it, since a list of harmful ones is never complete.
//! - A value changes nothing but itself: it is refused wherever an empty one and a long one would leave the browser in
//!   different places, such as after `<`, in a comment, or at the start of an address.
//! - Inside `<svg>` and `<math>` a browser reads some tags differently, so tags there have to close in order, and
//!   what would switch back to HTML is refused.

use super::{Fault, Node, Template, fault, parse};

#[derive(Clone, Debug, PartialEq)]
struct State {
    place: Place,
    /// The tags that are open inside an `<svg>` or a `<math>`, which is the first of them. Empty in HTML.
    foreign: Vec<String>,
    /// Whether a `<select>` may be open. Older browsers drop most tags in one.
    in_select: bool,
}

#[derive(Clone, Debug, PartialEq)]
enum Place {
    Text,
    /// Just after a `<`.
    Open,
    /// Just after a `</`.
    EndOpen,
    /// After `<!`, with what followed it so far. It may become a comment, a doctype or a CDATA section.
    Bang(String),
    /// `<!doctype`, up to the `>`.
    Doctype,
    /// Inside `<!-- -->`.
    Comment(Dashes),
    /// `<?..>`, `</3..>` and `<!x..>`, which a browser takes as a comment that ends at the first `>`.
    Bogus,
    /// `<![CDATA[ ]]>` in an `<svg>` or a `<math>`, with how many `]` were just read.
    Cdata(usize),
    TagName(Tag),
    /// In a tag, between attributes.
    Space(Tag),
    /// After a `/` in a tag, where a `>` would end it as `<br/>`.
    Slash(Tag),
    /// In an attribute's name.
    Name(Tag, String),
    /// After an attribute's name, where an `=` may follow. The name is empty if only some branches wrote one.
    Named(Tag, String),
    Equals(Tag, String),
    Quoted(Tag, char, Value),
    Unquoted(Tag, String),
    Raw(Raw),
}

/// Where in a comment's ends the last characters leave it.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Dashes {
    /// Right after `<!--`, where `>` and `->` end it at once.
    Start,
    StartDash,
    None,
    One,
    Two,
    /// After `--!`.
    Bang,
}

#[derive(Clone, Debug, PartialEq)]
struct Tag {
    name: String,
    /// It is `</name>`.
    closes: bool,
    /// For `<meta>`: whether it has `http-equiv`, and whether a value went in its `content`.
    has_http_equiv: bool,
    has_content_value: bool,
}

impl Tag {
    fn new(first: char, closes: bool) -> Tag {
        Tag { name: String::from(first.to_ascii_lowercase()), closes, has_http_equiv: false, has_content_value: false }
    }

    fn shown(&self) -> String {
        format!("<{}{}>", if self.closes { "/" } else { "" }, self.name)
    }
}

#[derive(Clone, Debug, PartialEq)]
struct Value {
    attribute: String,
    /// Each way the value may start so far, if it is an address. Branches can give more than one.
    starts: Vec<Start>,
}

/// What an address has so far.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Start {
    /// This much, which could still become `javascript:`.
    Undecided(String),
    /// One `/` or `\`, which another one would turn into the name of a site.
    Slash,
    /// Letters that aren't the start of a scheme that runs code. A `:` could still make them a scheme.
    Open,
    /// A path on this site.
    Local,
    /// Any site, but nothing that runs code.
    Remote,
    /// Right after a `{{ url(..) }}` that began the value.
    AfterUrl,
    /// It is `javascript:` or the like.
    Code,
}

/// The inside of a tag whose content a browser doesn't read as tags.
#[derive(Clone, Debug, PartialEq)]
struct Raw {
    tag: String,
    /// What may be the start of its closing tag, or of a `<!--` in a script.
    seen: String,
    /// For `<title>` and `<textarea>`: where the same text would lead if it were read as tags. A browser does that
    /// where it doesn't know the tag, so a value there has to be harmless both ways.
    shadow: Option<Box<State>>,
}

/// A message and a hint, for a fault whose place the caller knows.
type Problem = (String, String);

fn problem<T>(message: impl Into<String>, hint: impl Into<String>) -> Result<T, Problem> {
    Err((message.into(), hint.into()))
}

/// Tags whose content is text up to their closing tag. A value is at home only in the first two.
const RAW_TAGS: &[&str] =
    &["title", "textarea", "script", "style", "xmp", "iframe", "noembed", "noframes", "noscript"];
/// Raw tags that an older browser drops inside a `<select>`, and reads their content as tags.
const DROPPED_IN_SELECT: &[&str] = &["title", "style", "xmp", "iframe", "noembed", "noframes", "noscript"];
/// Tags that end an `<svg>` or a `<math>` when a browser meets them inside one.
const BREAKOUT_TAGS: &[&str] = &[
    "b", "big", "blockquote", "body", "br", "center", "code", "dd", "div", "dl", "dt", "em", "embed", "font", "h1",
    "h2", "h3", "h4", "h5", "h6", "head", "hr", "i", "img", "li", "listing", "menu", "meta", "nobr", "ol", "p", "pre",
    "ruby", "s", "small", "span", "strong", "strike", "sub", "sup", "table", "tt", "u", "ul", "var",
];
/// Tags that would hold raw text in HTML, and mean nothing in an `<svg>` or a `<math>`.
const RAW_ONLY_IN_HTML: &[&str] = &["textarea", "xmp", "iframe", "noembed", "noframes", "noscript", "plaintext"];

const CODE_SCHEMES: &[&str] = &["javascript:", "vbscript:", "data:"];
const URL_ATTRIBUTES: &[&str] = &["href", "xlink:href", "src", "action", "formaction", "data", "poster", "cite"];
/// Tags where an address shows a picture, plays a sound, or is a link that a person follows. In any other tag an
/// address may load a page or code into this one, so it has to be a path on this site.
const LINK_TAGS: &[&str] = &[
    "a", "area", "img", "image", "use", "audio", "video", "source", "track", "input", "button", "form", "blockquote",
    "q", "del", "ins",
];
/// What htmx fetches and puts in the page.
const HTMX_URLS: &[&str] = &["hx-get", "hx-post", "hx-put", "hx-patch", "hx-delete"];
const HTMX_PLAIN: &[&str] =
    &["hx-target", "hx-confirm", "hx-prompt", "hx-swap", "hx-select", "hx-indicator", "hx-include", "hx-params"];
/// Attributes in which a browser takes any text as text. `data-*` and `aria-*` are on it too.
const PLAIN_ATTRIBUTES: &[&str] = &[
    // On any tag.
    "class", "id", "title", "lang", "dir", "role", "tabindex", "hidden", "accesskey", "draggable", "spellcheck",
    "translate", "contenteditable", "inputmode", "enterkeyhint", "autocapitalize", "autofocus", "slot", "part",
    "itemprop", "itemscope", "itemtype", "itemid", "itemref", "popover", "inert", "nonce",
    // Forms.
    "name", "value", "type", "placeholder", "for", "form", "min", "max", "step", "minlength", "maxlength", "pattern",
    "size", "rows", "cols", "wrap", "accept", "accept-charset", "autocomplete", "checked", "selected", "disabled",
    "readonly", "required", "multiple", "method", "enctype", "novalidate", "formmethod", "formenctype",
    "formnovalidate", "formtarget", "list", "label", "dirname", "capture",
    // Links, pictures and sound.
    "rel", "target", "download", "hreflang", "media", "sizes", "referrerpolicy", "crossorigin", "integrity", "loading",
    "decoding", "fetchpriority", "alt", "width", "height", "controls", "autoplay", "loop", "muted", "preload",
    "playsinline", "kind", "srclang", "default", "shape", "coords",
    // Tables, lists and the rest.
    "colspan", "rowspan", "span", "headers", "scope", "abbr", "start", "reversed", "datetime", "open", "high", "low",
    "optimum", "summary", "align", "valign", "border", "bgcolor", "color", "cellpadding", "cellspacing", "nowrap",
    "property",
    // SVG shapes.
    "viewbox", "preserveaspectratio", "x", "y", "x1", "y1", "x2", "y2", "cx", "cy", "r", "rx", "ry", "dx", "dy", "d",
    "points", "transform", "fill", "stroke", "stroke-width", "stroke-linecap", "stroke-linejoin", "stroke-dasharray",
    "stroke-dashoffset", "opacity", "fill-opacity", "stroke-opacity", "fill-rule", "clip-rule", "offset",
    "stop-color", "stop-opacity", "font-size", "font-family", "font-weight", "text-anchor", "dominant-baseline",
    "pathlength", "gradientunits", "gradienttransform", "patternunits",
];

/// How often a loop's body is read before its states have to stop changing.
const LOOP_ROUNDS: usize = 8;

pub fn check(template: &Template) -> Result<(), Fault> {
    let start = State { place: Place::Text, foreign: Vec::new(), in_select: false };
    let end = walk(&template.nodes, start)?;
    let at = template.source.text.len();
    const HINT: &str = "close it in this file, since a layout and an include can't see into it";
    if end.place == Place::Open {
        return fault(at, "the template ends right after a `<`", "for a less-than sign, write `&lt;`");
    }
    if end.place != Place::Text || !end.foreign.is_empty() {
        return fault(at, format!("the template ends {}", place(&end)), HINT);
    }
    if end.in_select {
        return fault(at, "the template ends inside a `<select>`", HINT);
    }
    Ok(())
}

fn walk(nodes: &[Node], mut state: State) -> Result<State, Fault> {
    for node in nodes {
        state = match node {
            Node::Text { text, places, .. } => read(text, places, state)?,
            Node::Echo { at, is_url, .. } => {
                let before = place(&state);
                echo(state, *is_url).or_else(|(why, hint)| {
                    fault(*at, format!("`{{{{ }}}}` can't go {before}: {why}"), hint)
                })?
            }
            Node::Markup { at, .. } => {
                needs_html(*at, &state, "`{!! !!}` prints whole HTML", "use `{{ }}`, which escapes")?;
                state
            }
            Node::Csrf { at, .. } => {
                needs_html(*at, &state, "`@csrf` prints an `<input>`", "put it inside the `<form>`, outside any tag")?;
                state
            }
            Node::Include(call) => {
                needs_html(call.at, &state, "`@include` prints whole HTML", "move it outside the tag")?;
                state
            }
            Node::If { branches } => {
                let mut end: Option<State> = None;
                let mut has_else = false;
                for branch in branches {
                    let here = walk(&branch.body, state.clone())?;
                    has_else = branch.condition.is_none();
                    end = Some(match end {
                        None => here,
                        Some(before) => merge(branch.at, "the branches of this `@if` end", before, here)?,
                    });
                }
                match end {
                    None => state,
                    Some(end) if has_else => end,
                    Some(end) => merge(branches[0].at, "this `@if` starts and ends", state, end)?,
                }
            }
            Node::Each { at, body, .. } => walk_loop(*at, body, state)?,
            Node::Unknown { at, word } => {
                if !is_code(&state) {
                    return Err(parse::unknown(*at, word));
                }
                read(&format!("@{word}"), &[(0, *at)], state)?
            }
        };
    }
    Ok(state)
}

/// A loop's body runs any number of times, so each round starts where the last one ended. This reads the body until
/// a round ends in a state that it already started from.
fn walk_loop(at: usize, body: &[Node], state: State) -> Result<State, Fault> {
    let mut entry = state;
    for _ in 0..LOOP_ROUNDS {
        let end = walk(body, entry.clone())?;
        let next = merge(at, "this `@foreach` starts and ends", entry.clone(), end)?;
        if next == entry {
            return Ok(entry);
        }
        entry = next;
    }
    fault(
        at,
        "each round of this `@foreach` leaves the HTML in another place",
        "close each tag and quote in the body of the loop",
    )
}

/// Whether text here is CSS or a script, where an `@word` is the code's own.
fn is_code(state: &State) -> bool {
    match &state.place {
        Place::Raw(raw) => raw.tag == "style" || raw.tag == "script",
        Place::Text => state.foreign.iter().any(|it| it == "style" || it == "script"),
        _ => false,
    }
}

/// The state after either of two ways through. They may differ only in how an attribute is written.
fn merge(at: usize, what: &str, mut a: State, mut b: State) -> Result<State, Fault> {
    if a == b {
        return Ok(a);
    }
    a.in_select |= b.in_select;
    b.in_select = a.in_select;
    if let (Some(x), Some(y)) = (tag_of(&mut a.place), tag_of(&mut b.place))
        && x.name == y.name
        && x.closes == y.closes
    {
        x.has_http_equiv |= y.has_http_equiv;
        x.has_content_value |= y.has_content_value;
        (y.has_http_equiv, y.has_content_value) = (x.has_http_equiv, x.has_content_value);
    }
    if a == b {
        return Ok(a);
    }
    let merged = if a.foreign != b.foreign {
        None
    } else {
        match (&a.place, &b.place) {
            // An `=` next would mean different things, so `step` refuses one after an empty name.
            (Place::Space(x), Place::Named(y, _))
            | (Place::Named(x, _), Place::Space(y))
            | (Place::Named(x, _), Place::Named(y, _))
                if x == y =>
            {
                Some(Place::Named(x.clone(), String::new()))
            }
            (Place::Quoted(x, p, v), Place::Quoted(y, q, w)) if x == y && p == q && v.attribute == w.attribute => {
                let mut starts = v.starts.clone();
                starts.extend(w.starts.iter().cloned());
                starts.sort();
                starts.dedup();
                Some(Place::Quoted(x.clone(), *p, Value { attribute: v.attribute.clone(), starts }))
            }
            _ => None,
        }
    };
    if let Some(place) = merged {
        return Ok(State { place, ..a });
    }
    let is_less_than = a.place == Place::Open || b.place == Place::Open;
    fault(
        at,
        format!("{what} in different places: {}, and {}", place(&a), place(&b)),
        if is_less_than {
            "for a less-than sign, write `&lt;`, and write a whole tag in one block"
        } else {
            "close each tag and quote in the block that opens it"
        },
    )
}

fn tag_of(place: &mut Place) -> Option<&mut Tag> {
    match place {
        Place::TagName(tag)
        | Place::Space(tag)
        | Place::Slash(tag)
        | Place::Name(tag, _)
        | Place::Named(tag, _)
        | Place::Equals(tag, _)
        | Place::Quoted(tag, _, _)
        | Place::Unquoted(tag, _) => Some(tag),
        _ => None,
    }
}

/// For what prints whole HTML, which is checked as if it started in plain HTML text.
fn needs_html(at: usize, state: &State, what: &str, hint: &str) -> Result<(), Fault> {
    if state.place != Place::Text {
        return fault(at, format!("{what}, so it can't go {}", place(state)), hint);
    }
    if let Some(root) = state.foreign.first() {
        return fault(
            at,
            format!("{what}, so it can't go inside `<{root}>`, where a browser reads tags in another way"),
            format!("write what goes in the `<{root}>` in this file, or move the whole `<{root}>` to the other one"),
        );
    }
    if state.in_select {
        return fault(
            at,
            format!("{what}, so it can't go inside `<select>`, where a browser drops most tags"),
            "write the `<option>`s in this file",
        );
    }
    Ok(())
}

/// Where a state is, for a message.
fn place(state: &State) -> String {
    match &state.place {
        Place::Text => match (state.foreign.first(), state.foreign.last()) {
            (Some(root), Some(top)) if state.foreign.len() > 1 => format!("inside `<{top}>` in {}", a(root)),
            (Some(root), _) => format!("inside `<{root}>`"),
            _ => String::from("in plain text"),
        },
        Place::Open => String::from("right after a `<`"),
        Place::EndOpen => String::from("right after a `</`"),
        Place::Bang(_) | Place::Doctype => String::from("in a `<!` declaration"),
        Place::Comment(_) => String::from("in a `<!-- -->` comment"),
        Place::Bogus => String::from("in what a browser takes as a comment, up to the next `>`"),
        Place::Cdata(_) => String::from("in a `<![CDATA[ ]]>` section"),
        Place::TagName(_) => String::from("in a tag's name"),
        Place::Space(tag) | Place::Slash(tag) | Place::Name(tag, _) | Place::Named(tag, _) => {
            format!("inside a `{}` tag", tag.shown())
        }
        Place::Equals(_, name) | Place::Unquoted(_, name) => format!("in the unquoted value of `{name}`"),
        Place::Quoted(_, _, value) => format!("in the value of `{}`", value.attribute),
        Place::Raw(raw) => format!("inside `<{}>`", raw.tag),
    }
}

/// `an <svg>` or `a <math>`.
fn a(root: &str) -> String {
    format!("{} `<{root}>`", if root == "svg" { "an" } else { "a" })
}

/// The state after a value, or why it can't go here.
fn echo(mut state: State, is_url: bool) -> Result<State, Problem> {
    if let Some(code) = state.foreign.iter().find(|it| *it == "script" || *it == "style") {
        let root = state.foreign.first().map_or("svg", String::as_str);
        return problem(
            format!(
                "it is in a `<{code}>` of {}, where the browser decodes the escapes and then takes the text as code",
                a(root)
            ),
            "put the value in a quoted `data-` attribute, and read that from a script",
        );
    }
    match &mut state.place {
        Place::Text => {}
        Place::Open | Place::EndOpen | Place::TagName(_) => {
            return problem(
                "the two would make a tag, and the value could name any tag, such as `script`",
                "for a less-than sign, write `&lt;`; for a tag, write its name out",
            );
        }
        Place::Bang(_) | Place::Doctype => {
            return problem("a value has no meaning there", "write the declaration out");
        }
        Place::Comment(_) | Place::Bogus => {
            return problem(
                "the value could end the comment, as `--` does before a `>`, and the rest would be read as HTML",
                "use `{{-- --}}` for a comment, which leaves nothing in the page, or move the value out of it",
            );
        }
        Place::Cdata(_) => {
            return problem("nothing is escaped there, so the value would show its escapes", "move the value out of it");
        }
        Place::Space(_) | Place::Slash(_) | Place::Name(..) | Place::Named(..) => {
            return problem(
                "the value could add any attribute, such as `onclick`",
                "write the attribute out, as in `title=\"{{ value }}\"`, or use `@if` for one like `checked`",
            );
        }
        Place::Equals(_, name) | Place::Unquoted(_, name) => {
            return problem(
                "a space in the value would start another attribute",
                format!("add quotes, as in `{name}=\"{{{{ value }}}}\"`"),
            );
        }
        Place::Quoted(tag, _, value) => echo_in_attribute(tag, value, is_url)?,
        Place::Raw(raw) => echo_in_raw(raw, is_url)?,
    }
    Ok(state)
}

fn echo_in_raw(raw: &mut Raw, is_url: bool) -> Result<(), Problem> {
    match raw.tag.as_str() {
        "script" => {
            return problem(
                "a script doesn't decode HTML escapes, and the value could end a string or run as code",
                "put the value in a quoted `data-` attribute, and read that from the script; if this is the \
                 script's own `{{`, write it in two parts, as in `\"{\" + \"{\"`",
            );
        }
        "style" => {
            return problem(
                "CSS doesn't decode HTML escapes, and the value could add rules of its own",
                "choose between classes with `@if`",
            );
        }
        "title" | "textarea" => {}
        tag => {
            return problem(
                "a browser takes what is there as text or as tags, depending on its settings, and no escaping fits \
                 both",
                format!("move the value out of the `<{tag}>`"),
            );
        }
    }
    if !raw.seen.is_empty() {
        return problem(
            format!("it comes right after `{}`, and the two could make or break the closing tag", raw.seen),
            "for a less-than sign, write `&lt;`",
        );
    }
    let Some(shadow) = raw.shadow.take() else {
        return Ok(());
    };
    let before = place(&shadow);
    match echo(*shadow, is_url) {
        Ok(after) => {
            raw.shadow = Some(Box::new(after));
            Ok(())
        }
        Err((why, hint)) => problem(
            format!(
                "in some places a browser reads tags in a `<{}>`, and then this value would be {before}, where {why}",
                raw.tag
            ),
            hint,
        ),
    }
}

/// What an attribute does with a value.
enum Rule {
    Plain,
    /// An address. `is_local` if it has to be a path on this site.
    Url {
        is_local: bool,
    },
    Refused(&'static str, String),
}

fn echo_in_attribute(tag: &mut Tag, value: &mut Value, is_url: bool) -> Result<(), Problem> {
    let name = value.attribute.as_str();
    let is_local = match rule(tag, name) {
        Rule::Refused(why, hint) => return problem(why, hint),
        Rule::Plain => {
            if tag.name == "meta" && name == "content" {
                tag.has_content_value = true;
            }
            return Ok(());
        }
        Rule::Url { is_local } => is_local,
    };
    // The worst of the ways comes first, since its message says the most.
    let mut before = std::mem::take(&mut value.starts);
    before.sort_by_key(|it| *it != Start::Code);
    let mut starts = Vec::new();
    for start in before {
        starts.push(echo_in_url(&tag.name, name, start, is_url, is_local)?);
    }
    starts.sort();
    starts.dedup();
    value.starts = starts;
    Ok(())
}

fn echo_in_url(tag: &str, name: &str, start: Start, is_url: bool, is_local: bool) -> Result<Start, Problem> {
    if start == Start::Code {
        return problem("the browser runs this URL as code", "use a plain URL, and a script with an event listener");
    }
    if is_local {
        if start == Start::Local {
            return Ok(start);
        }
        let hint = format!("write the start of a path on this site before it, as in `{name}=\"/files/{{{{ name }}}}\"`");
        if is_url {
            return problem(
                format!(
                    "`url(..)` lets any site through, and what `<{tag} {name}>` loads from one becomes part of this \
                     page"
                ),
                hint,
            );
        }
        return problem(
            format!(
                "with nothing fixed before it, the value could name any site, and what `<{tag} {name}>` loads from \
                 one becomes part of this page"
            ),
            hint,
        );
    }
    match start {
        Start::Undecided(text) if is_url && text.is_empty() => Ok(Start::AfterUrl),
        Start::Undecided(_) if is_url => problem(
            "`url(..)` checks a whole address, and here the text before it would become part of the scheme",
            "put `{{ url(..) }}` first in the value, or write the start of a path before it instead",
        ),
        Start::Undecided(_) => problem(
            "at the start of a URL, the value could be `javascript:`, which runs as code",
            "wrap it, as in `{{ url(value) }}`, or write the start of the path before it",
        ),
        Start::Slash => problem(
            "after a lone `/`, a value that starts with another `/` would name any site, as in `//example.com`",
            "write more of the path first, as in `/posts/{{ id }}`, or build the whole address and wrap it, as in \
             `{{ url(address) }}`",
        ),
        Start::AfterUrl => problem(
            "right after `{{ url(..) }}`, another value could change the scheme or the site that it checked",
            "put a `/`, `?` or `#` between them, or build the whole address in one `url(..)`",
        ),
        Start::Open | Start::Remote => Ok(Start::Remote),
        Start::Local | Start::Code => Ok(start),
    }
}

/// Whether a value may go in an attribute. `name` is in lowercase.
fn rule(tag: &Tag, name: &str) -> Rule {
    const DATA: &str = "put the value in a `data-` attribute of your own, and read that from a script";
    let refused = |why: &'static str, hint: &str| Rule::Refused(why, String::from(hint));
    // htmx, AngularJS and others read `data-hx-get` like `hx-get`.
    let bare = name.strip_prefix("data-").unwrap_or(name);
    let is_data = bare.len() != name.len();

    let runs_as_code = (!is_data && (name.starts_with("on") || name.starts_with("v-")))
        || bare.starts_with("hx-on")
        || ["hx-vals", "hx-vars", "hx-trigger", "hx-headers", "hx-request"].contains(&bare)
        || ["x-", "ng-", "ng:", "ng_"].iter().any(|it| bare.starts_with(it))
        || (!is_data && (name == "_" || name.starts_with([':', '@', '#', '*', '(', '['])))
        || (is_data && (bare == "bind" || bare.starts_with("bind-") || bare.starts_with("bind:") || bare == "script"))
        || (is_data && (bare == "on" || bare.starts_with("on-") || bare.starts_with("on:") || bare.starts_with("on.")));
    if runs_as_code {
        return refused("the browser decodes the escapes, and then the attribute runs as code", DATA);
    }
    match name {
        "style" => {
            return refused(
                "the browser decodes the escapes, and the value could add CSS of its own",
                "choose between classes with `@if`, or put the value in a `data-` attribute",
            );
        }
        "srcdoc" => {
            return refused(
                "the browser decodes the escapes, and then reads the value as a whole page",
                "use `src`, with a route that renders the page",
            );
        }
        "srcset" | "imagesrcset" | "ping" | "codebase" | "archive" | "background" | "manifest" => {
            return refused(
                "it holds addresses in a form that isn't checked",
                "use `src` or `href`, where an address is checked, or write this one out",
            );
        }
        "to" | "from" | "by" | "values" | "attributename" => {
            return refused(
                "an SVG animation can set any attribute with it, such as an `href` to `javascript:`",
                "write the animation out, and choose between whole tags with `@if`",
            );
        }
        "http-equiv" | "charset" => {
            return refused(
                "it changes how the browser reads or guards the whole page",
                "write it out, as in `<meta charset=\"utf-8\">`",
            );
        }
        "sandbox" | "allow" | "csp" => {
            return refused("it sets what the framed page may do", "write it out");
        }
        _ => {}
    }
    match (tag.name.as_str(), name) {
        ("script", "type") => {
            return refused("it decides whether the script runs, and as what", "write the type out");
        }
        ("link", "rel") => {
            return refused(
                "it decides what the link loads into the page, such as a stylesheet",
                "write the `rel` out, and choose between whole tags with `@if`",
            );
        }
        ("meta", "content") if tag.has_http_equiv => {
            return refused(
                "with `http-equiv`, it can send the visitor elsewhere or change what the page may load",
                "write the content out, or set a header in the response",
            );
        }
        ("meta", "content") => return Rule::Plain,
        _ => {}
    }
    if URL_ATTRIBUTES.contains(&name) {
        return Rule::Url { is_local: !LINK_TAGS.contains(&tag.name.as_str()) };
    }
    if HTMX_URLS.contains(&bare) {
        return Rule::Url { is_local: true };
    }
    let is_plain =
        PLAIN_ATTRIBUTES.contains(&name) || is_data || name.starts_with("aria-") || HTMX_PLAIN.contains(&name);
    if is_plain && !(is_data && bare.starts_with("hx-") && !HTMX_PLAIN.contains(&bare)) {
        return Rule::Plain;
    }
    refused(
        "`coil check` lets values into the attributes that it knows to be harmless, and this isn't one of them",
        DATA,
    )
}

/// Whether an attribute's value is an address, which is read from its first character.
fn is_address(name: &str) -> bool {
    URL_ATTRIBUTES.contains(&name) || HTMX_URLS.contains(&name.strip_prefix("data-").unwrap_or(name))
}

/// `places` has where each piece of the text is in the file, for the place of a fault.
fn read(text: &str, places: &[(usize, usize)], mut state: State) -> Result<State, Fault> {
    for (offset, c) in text.char_indices() {
        state = match step(state, c) {
            Ok(state) => state,
            Err((message, hint)) => {
                let piece = places.iter().rev().find(|it| it.0 <= offset).copied().unwrap_or((0, 0));
                return Err(Fault { at: piece.1 + (offset - piece.0), message, hint });
            }
        };
    }
    Ok(state)
}

fn is_space(c: char) -> bool {
    // HTML's whitespace. A browser turns a lone `\r` into `\n` first.
    c.is_ascii_whitespace()
}

fn step(mut state: State, c: char) -> Result<State, Problem> {
    let place = std::mem::replace(&mut state.place, Place::Text);
    state.place = match place {
        Place::Text if c == '<' => Place::Open,
        Place::Text => Place::Text,
        Place::Open => match c {
            '<' => Place::Open,
            '!' => Place::Bang(String::new()),
            '/' => Place::EndOpen,
            '?' => Place::Bogus,
            c if c.is_ascii_alphabetic() => Place::TagName(Tag::new(c, false)),
            _ => Place::Text,
        },
        Place::EndOpen => match c {
            '>' => Place::Text,
            c if c.is_ascii_alphabetic() => Place::TagName(Tag::new(c, true)),
            _ => Place::Bogus,
        },
        Place::Bang(mut seen) => {
            seen.push(c);
            let starts = |whole: &str| whole.get(..seen.len()).is_some_and(|it| it.eq_ignore_ascii_case(&seen));
            if seen == "--" {
                Place::Comment(Dashes::Start)
            } else if seen.eq_ignore_ascii_case("doctype") {
                Place::Doctype
            } else if seen == "[CDATA[" {
                // Only an `<svg>` or a `<math>` has these. Elsewhere it is a comment that ends at the first `>`.
                if state.foreign.is_empty() { Place::Bogus } else { Place::Cdata(0) }
            } else if "--".starts_with(&seen) || starts("doctype") || "[CDATA[".starts_with(&seen) {
                Place::Bang(seen)
            } else if c == '>' {
                Place::Text
            } else {
                Place::Bogus
            }
        }
        Place::Doctype if c == '>' => Place::Text,
        Place::Doctype => Place::Doctype,
        Place::Bogus if c == '>' => Place::Text,
        Place::Bogus => Place::Bogus,
        Place::Cdata(brackets) => match c {
            ']' => Place::Cdata((brackets + 1).min(2)),
            '>' if brackets == 2 => Place::Text,
            _ => Place::Cdata(0),
        },
        Place::Comment(dashes) => match (dashes, c) {
            (Dashes::Start | Dashes::StartDash | Dashes::Two | Dashes::Bang, '>') => Place::Text,
            (Dashes::Start, '-') => Place::Comment(Dashes::StartDash),
            (Dashes::StartDash | Dashes::One | Dashes::Two, '-') => Place::Comment(Dashes::Two),
            (Dashes::None | Dashes::Bang, '-') => Place::Comment(Dashes::One),
            (Dashes::Two, '!') => Place::Comment(Dashes::Bang),
            _ => Place::Comment(Dashes::None),
        },
        Place::TagName(mut tag) => match c {
            '>' => return after_tag(state, tag, false),
            '/' => Place::Slash(tag),
            c if is_space(c) => Place::Space(tag),
            c => {
                tag.name.push(c.to_ascii_lowercase());
                Place::TagName(tag)
            }
        },
        Place::Slash(tag) if c == '>' => return after_tag(state, tag, true),
        Place::Slash(tag) => {
            state.place = Place::Space(tag);
            return step(state, c);
        }
        Place::Space(tag) => match c {
            '>' => return after_tag(state, tag, false),
            '/' => Place::Slash(tag),
            c if is_space(c) => Place::Space(tag),
            c => Place::Name(tag, String::from(c.to_ascii_lowercase())),
        },
        Place::Name(mut tag, mut name) => {
            if c == '=' || c == '/' || c == '>' || is_space(c) {
                after_name(&mut tag, &name)?;
            }
            match c {
                '=' => Place::Equals(tag, name),
                '/' => Place::Slash(tag),
                '>' => return after_tag(state, tag, false),
                c if is_space(c) => Place::Named(tag, name),
                c => {
                    name.push(c.to_ascii_lowercase());
                    Place::Name(tag, name)
                }
            }
        }
        Place::Named(tag, name) => match c {
            '=' if name.is_empty() => {
                return problem(
                    "this `=` follows an attribute's name only on some of the ways here, and on the others the \
                     browser would take the value as a name",
                    "write the name, the `=` and the value in the same block",
                );
            }
            '=' => Place::Equals(tag, name),
            '/' => Place::Slash(tag),
            '>' => return after_tag(state, tag, false),
            c if is_space(c) => Place::Named(tag, name),
            c => Place::Name(tag, String::from(c.to_ascii_lowercase())),
        },
        Place::Equals(tag, name) => match c {
            '"' | '\'' => {
                let starts = if is_address(&name) { vec![Start::Undecided(String::new())] } else { Vec::new() };
                Place::Quoted(tag, c, Value { attribute: name, starts })
            }
            '>' => return after_tag(state, tag, false),
            c if is_space(c) => Place::Equals(tag, name),
            _ => Place::Unquoted(tag, name),
        },
        Place::Quoted(tag, quote, _) if c == quote => Place::Space(tag),
        Place::Quoted(tag, quote, mut value) => {
            let mut starts = Vec::new();
            for start in value.starts {
                starts.push(after_start(start, c)?);
            }
            starts.sort();
            starts.dedup();
            value.starts = starts;
            Place::Quoted(tag, quote, value)
        }
        Place::Unquoted(tag, name) => match c {
            '>' => return after_tag(state, tag, false),
            c if is_space(c) => Place::Space(tag),
            _ => Place::Unquoted(tag, name),
        },
        Place::Raw(raw) => in_raw(raw, c)?,
    };
    Ok(state)
}

/// Notes an attribute whose name is now whole.
fn after_name(tag: &mut Tag, name: &str) -> Result<(), Problem> {
    if tag.name == "meta" && name == "http-equiv" {
        tag.has_http_equiv = true;
        if tag.has_content_value {
            return problem(
                "this `<meta>` has a value in its `content`, and with `http-equiv` that can send the visitor \
                 elsewhere or change what the page may load",
                "write the content out, or set a header in the response",
            );
        }
    }
    Ok(())
}

/// The state after a tag's `>`. `is_closed` if a `/` came right before it.
fn after_tag(mut state: State, tag: Tag, is_closed: bool) -> Result<State, Problem> {
    state.place = Place::Text;
    let name = tag.name.as_str();
    if let Some(root) = state.foreign.first().cloned() {
        let top = state.foreign.last().cloned().unwrap_or_default();
        let nesting = format!("inside `<{root}>`, close each tag in order, or end it with `/>`");
        if tag.closes {
            if top != name {
                return problem(format!("`</{name}>` doesn't close the `<{top}>` that is open in this `<{root}>`"), nesting);
            }
            state.foreign.pop();
            return Ok(state);
        }
        let holds_text = match root.as_str() {
            "svg" => ["title", "desc"].contains(&top.as_str()),
            _ => ["mi", "mo", "mn", "ms", "mtext"].contains(&top.as_str()),
        };
        if holds_text && state.foreign.len() > 1 {
            return problem(
                format!("a browser reads a tag inside the `<{top}>` of {} as HTML again", a(&root)),
                format!("keep to text in the `<{top}>`, and close it before this tag"),
            );
        }
        if BREAKOUT_TAGS.contains(&name) {
            return problem(
                format!("a browser ends the `<{root}>` at this `<{name}>`, and reads what follows as HTML"),
                format!("close the `</{root}>` first, or use the tags of `<{root}>` itself"),
            );
        }
        let switches = if root == "svg" { "foreignobject" } else { "annotation-xml" };
        if name == switches || RAW_ONLY_IN_HTML.contains(&name) {
            return problem(
                format!("`coil check` can't follow what a browser makes of `<{name}>` inside `<{root}>`"),
                format!("move it out of the `<{root}>`"),
            );
        }
        if !is_closed {
            state.foreign.push(tag.name);
        }
        return Ok(state);
    }
    if tag.closes {
        if name == "select" {
            state.in_select = false;
        }
        return Ok(state);
    }
    if state.in_select && (DROPPED_IN_SELECT.contains(&name) || ["svg", "math", "template"].contains(&name)) {
        return problem(
            format!("older browsers drop `<{name}>` inside a `<select>`, and read what is in it as tags"),
            "close the `</select>` first",
        );
    }
    match name {
        "svg" | "math" if !is_closed => state.foreign.push(tag.name),
        "select" => state.in_select = true,
        "frameset" => {
            return problem(
                "a browser drops most tags inside a `<frameset>`, and `coil check` can't follow that",
                "use `<iframe>` in a page with a `<body>`",
            );
        }
        "plaintext" => {
            return problem(
                "`<plaintext>` turns all that follows into text, and nothing ends it",
                "use `<pre>`, and `&lt;` for a less-than sign",
            );
        }
        _ if RAW_TAGS.contains(&name) => {
            let shadow = (name == "title" || name == "textarea").then(|| {
                Box::new(State { place: Place::Text, foreign: Vec::new(), in_select: false })
            });
            state.place = Place::Raw(Raw { tag: tag.name, seen: String::new(), shadow });
        }
        _ => {}
    }
    Ok(state)
}

/// Looks for `</script` and the like.
fn in_raw(mut raw: Raw, c: char) -> Result<Place, Problem> {
    let close = format!("</{}", raw.tag);
    if raw.seen == close && (c == '>' || c == '/' || is_space(c)) {
        let ends_well = match &raw.shadow {
            None => true,
            Some(shadow) => {
                let is_same = matches!(&shadow.place, Place::TagName(tag) if tag.closes && tag.name == raw.tag);
                is_same && shadow.foreign.is_empty()
            }
        };
        if !ends_well {
            let shadow = raw.shadow.as_deref().map(place).unwrap_or_default();
            return problem(
                format!(
                    "in some places a browser reads tags in a `<{0}>`, and then this `</{0}>` would be {shadow}",
                    raw.tag
                ),
                format!("finish what the text in the `<{}>` starts, or write `&lt;` for its `<`", raw.tag),
            );
        }
        let tag = Tag { name: raw.tag, closes: true, has_http_equiv: false, has_content_value: false };
        return Ok(match c {
            '>' => Place::Text,
            '/' => Place::Slash(tag),
            _ => Place::Space(tag),
        });
    }
    if let Some(shadow) = raw.shadow.take() {
        raw.shadow = Some(Box::new(step(*shadow, c)?));
    }
    let is_script = raw.tag == "script";
    raw.seen.push(c.to_ascii_lowercase());
    if !(close.starts_with(&raw.seen) || (is_script && "<!--".starts_with(&raw.seen))) {
        raw.seen = String::from(if c == '<' { "<" } else { "" });
    }
    if is_script && raw.seen == "<!--" {
        return problem(
            "after `<!--` in a script, a browser may read past the `</script>` that follows",
            "remove the `<!--`, or write it as `<\\!--` if it is in a string",
        );
    }
    Ok(Place::Raw(raw))
}

/// An address's start after one more character of the template's own.
fn after_start(start: Start, c: char) -> Result<Start, Problem> {
    const ENTITY: (&str, &str) = (
        "a `&` this early in an address could spell part of a scheme or a `/`, in a way that `coil check` can't read",
        "write the character itself, and keep `&amp;` for after the `?`",
    );
    // A browser drops tabs and line ends anywhere in an address, and spaces and control characters around it.
    let is_dropped = c <= ' ';
    let is_scheme_part = c.is_ascii_alphanumeric() || c == '+' || c == '-' || c == '.';
    Ok(match start {
        Start::Local | Start::Remote | Start::Code => start,
        Start::AfterUrl => match c {
            '/' | '?' | '#' => Start::Remote,
            _ => {
                return problem(
                    "right after `{{ url(..) }}`, this could change the scheme or the site that it checked",
                    "only a `/`, `?` or `#` may follow it, or the end of the value",
                );
            }
        },
        _ if is_dropped => start,
        _ if c == '&' => return problem(ENTITY.0, ENTITY.1),
        Start::Slash => match c {
            '/' | '\\' => Start::Remote,
            _ => Start::Local,
        },
        Start::Open => match c {
            ':' => Start::Remote,
            _ if is_scheme_part => Start::Open,
            _ => Start::Local,
        },
        Start::Undecided(mut text) => {
            if text.is_empty() && (c == '/' || c == '\\') {
                return Ok(Start::Slash);
            }
            // A scheme starts with a letter.
            if text.is_empty() && !c.is_ascii_alphabetic() {
                return Ok(Start::Local);
            }
            text.push(c.to_ascii_lowercase());
            if CODE_SCHEMES.contains(&text.as_str()) {
                Start::Code
            } else if CODE_SCHEMES.iter().any(|it| it.starts_with(&text)) {
                Start::Undecided(text)
            } else if c == ':' {
                Start::Remote
            } else if is_scheme_part {
                Start::Open
            } else {
                Start::Local
            }
        }
    })
}
