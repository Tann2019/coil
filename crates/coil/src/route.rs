//! Routes, and which one a request gets.

use crate::{Ctx, Error};
use coil_http::{Method, Pairs, Response};

pub type Reply = Result<Response, Error>;
pub type Handler = fn(&mut Ctx) -> Reply;

/// What a route asks of a visitor before its handler runs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Guard {
    /// Logged in. Others go to `/login`.
    Auth,
    /// Not logged in. Others go to `/`.
    Guest,
    /// Nothing: the route takes a change with no CSRF token, as a webhook does.
    NoCsrf,
}

impl Guard {
    pub fn as_str(self) -> &'static str {
        match self {
            Guard::Auth => "Auth",
            Guard::Guest => "Guest",
            Guard::NoCsrf => "NoCsrf",
        }
    }
}

#[derive(Clone)]
pub struct Route {
    pub method: Method,
    /// As `/posts/{post}`. A `{name}` is a whole segment, and matches any one that isn't empty.
    pub pattern: &'static str,
    /// The handler's path, as `posts::show`.
    pub name: &'static str,
    pub handler: Handler,
    pub guards: &'static [Guard],
}

/// Writes `pub fn routes() -> Vec<Route>`.
///
/// ```
/// mod posts {
///     use coil::prelude::*;
///
///     pub fn index(_ctx: &mut Ctx) -> Reply {
///         Ok(Response::text("all posts"))
///     }
///     pub fn store(_ctx: &mut Ctx) -> Reply {
///         Ok(Response::redirect("/posts"))
///     }
/// }
///
/// coil::routes! {
///     get  "/posts" => posts::index;
///     post "/posts" => posts::store, [Auth];
/// }
///
/// assert_eq!(routes()[1].name, "posts::store");
/// ```
#[macro_export]
macro_rules! routes {
    ($($method:ident $pattern:literal => $first:ident $(:: $rest:ident)* $(, [$($guard:ident),* $(,)?])?;)*) => {
        pub fn routes() -> ::std::vec::Vec<$crate::Route> {
            ::std::vec![$(
                $crate::Route {
                    method: $crate::__route_method!($method),
                    pattern: $pattern,
                    name: ::std::concat!(::std::stringify!($first) $(, "::", ::std::stringify!($rest))*),
                    handler: $first $(:: $rest)*,
                    guards: &[$($($crate::Guard::$guard),*)?],
                }
            ),*]
        }
    };
}

#[doc(hidden)]
#[macro_export]
macro_rules! __route_method {
    (get) => { $crate::Method::Get };
    (head) => { $crate::Method::Head };
    (post) => { $crate::Method::Post };
    (put) => { $crate::Method::Put };
    (patch) => { $crate::Method::Patch };
    (delete) => { $crate::Method::Delete };
    (options) => { $crate::Method::Options };
}

pub(crate) enum Found<'a> {
    /// The route, and what its `{name}` segments matched.
    Route(&'a Route, Pairs),
    /// Only routes with other methods match. This is their list, for `Allow`.
    OtherMethods(String),
    Nothing,
}

/// Finds the route for a decoded path. A slash at its end is ignored.
pub(crate) fn find<'a>(routes: &'a [Route], method: Method, path: &str) -> Found<'a> {
    let path = match path.strip_suffix('/') {
        Some(rest) if !rest.is_empty() => rest,
        _ => path,
    };
    let mut best = best_for(routes, method, path);
    if best.is_none() && method == Method::Head {
        best = best_for(routes, Method::Get, path);
    }
    if let Some((route, params)) = best {
        return Found::Route(route, params);
    }
    let allowed = allowed_methods(routes, path);
    if allowed.is_empty() { Found::Nothing } else { Found::OtherMethods(allowed) }
}

fn best_for<'a>(routes: &'a [Route], method: Method, path: &str) -> Option<(&'a Route, Pairs)> {
    let mut best: Option<(&'a Route, Pairs)> = None;
    for route in routes {
        if route.method != method {
            continue;
        }
        let Some(params) = match_path(route.pattern, path) else {
            continue;
        };
        let wins = match &best {
            None => true,
            Some((other, _)) => is_more_exact(route.pattern, other.pattern),
        };
        if wins {
            best = Some((route, params));
        }
    }
    best
}

/// `post`, if the segment is `{post}`.
fn param_name(segment: &str) -> Option<&str> {
    segment.strip_prefix('{')?.strip_suffix('}')
}

fn match_path(pattern: &str, path: &str) -> Option<Pairs> {
    let mut params: Pairs = Vec::new();
    let mut wanted = pattern.split('/');
    let mut given = path.split('/');
    loop {
        match (wanted.next(), given.next()) {
            (None, None) => return Some(params),
            (Some(want), Some(have)) => match param_name(want) {
                Some(_) if have.is_empty() => return None,
                Some(name) => params.push((name.to_string(), have.to_string())),
                None if want == have => {}
                None => return None,
            },
            _ => return None,
        }
    }
}

/// Whether `one` has a written segment at the first place where only one of two patterns does. Both match one path.
fn is_more_exact(one: &str, other: &str) -> bool {
    for (a, b) in one.split('/').zip(other.split('/')) {
        match (param_name(a), param_name(b)) {
            (None, Some(_)) => return true,
            (Some(_), None) => return false,
            _ => {}
        }
    }
    false
}

fn allowed_methods(routes: &[Route], path: &str) -> String {
    let mut methods: Vec<Method> = Vec::new();
    for route in routes {
        if match_path(route.pattern, path).is_some() {
            add_method(&mut methods, route.method);
            if route.method == Method::Get {
                add_method(&mut methods, Method::Head);
            }
            add_method(&mut methods, Method::Options);
        }
    }
    let mut out = String::new();
    for method in methods {
        if !out.is_empty() {
            out.push_str(", ");
        }
        out.push_str(method.as_str());
    }
    out
}

fn add_method(methods: &mut Vec<Method>, method: Method) {
    if !methods.contains(&method) {
        methods.push(method);
    }
}

#[cfg(all(test, not(feature = "rattle")))]
mod tests {
    use super::*;

    fn ok(_: &mut Ctx) -> Reply {
        Ok(Response::status(200))
    }

    fn route(method: Method, pattern: &'static str) -> Route {
        Route { method, pattern, name: pattern, handler: ok, guards: &[] }
    }

    fn found(routes: &[Route], method: Method, path: &str) -> String {
        match find(routes, method, path) {
            Found::Route(route, params) => {
                let params: Vec<String> = params.iter().map(|(name, value)| format!(" {name}={value}")).collect();
                format!("{} {}{}", route.method.as_str(), route.pattern, params.concat())
            }
            Found::OtherMethods(allowed) => format!("405 {allowed}"),
            Found::Nothing => "404".to_string(),
        }
    }

    #[test]
    fn written_segments_win_in_any_order() {
        let mut routes = vec![
            route(Method::Get, "/{a}/{b}"),
            route(Method::Get, "/posts/{post}"),
            route(Method::Get, "/{a}/new"),
            route(Method::Get, "/posts/new"),
        ];
        for _ in 0..2 {
            assert_eq!(found(&routes, Method::Get, "/posts/new"), "GET /posts/new");
            assert_eq!(found(&routes, Method::Get, "/posts/7"), "GET /posts/{post} post=7");
            assert_eq!(found(&routes, Method::Get, "/x/new"), "GET /{a}/new a=x");
            assert_eq!(found(&routes, Method::Get, "/x/y z"), "GET /{a}/{b} a=x b=y z");
            routes.reverse();
        }
    }

    #[test]
    fn the_first_of_two_equal_routes_wins() {
        let routes = [route(Method::Get, "/{first}"), route(Method::Get, "/{second}")];
        assert_eq!(found(&routes, Method::Get, "/x"), "GET /{first} first=x");
    }

    #[test]
    fn segments_have_to_be_there() {
        let routes = [route(Method::Get, "/"), route(Method::Get, "/posts/{post}"), route(Method::Get, "/a/b")];
        assert_eq!(found(&routes, Method::Get, "/"), "GET /");
        assert_eq!(found(&routes, Method::Get, "/a/b/"), "GET /a/b");
        for path in ["", "/posts", "/posts/", "/posts//", "/posts/1/2", "/a//b", "/A/b", "//a/b", "a/b", "/a/b//", "/{post}"] {
            assert_eq!(found(&routes, Method::Get, path), "404", "{path}");
        }
    }

    #[test]
    fn tells_other_methods() {
        let routes = [
            route(Method::Get, "/posts"),
            route(Method::Post, "/posts"),
            route(Method::Delete, "/posts/{post}"),
            route(Method::Get, "/posts/{post}"),
            route(Method::Post, "/only"),
        ];
        assert_eq!(found(&routes, Method::Put, "/posts"), "405 GET, HEAD, OPTIONS, POST");
        assert_eq!(found(&routes, Method::Post, "/posts/1"), "405 DELETE, OPTIONS, GET, HEAD");
        assert_eq!(found(&routes, Method::Head, "/only"), "405 POST, OPTIONS");
        assert_eq!(found(&routes, Method::Head, "/posts"), "GET /posts");
    }

    #[test]
    fn a_head_route_wins_over_get() {
        let routes = [route(Method::Get, "/a"), route(Method::Head, "/a")];
        assert_eq!(found(&routes, Method::Head, "/a"), "HEAD /a");
    }
}
