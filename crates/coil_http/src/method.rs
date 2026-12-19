//! The methods that a route can have.

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Method {
    Get,
    Head,
    Post,
    Put,
    Patch,
    Delete,
    Options,
}

impl Method {
    /// Reads a method as HTTP writes it, in capitals.
    pub fn parse(text: &str) -> Option<Method> {
        match text {
            "GET" => Some(Method::Get),
            "HEAD" => Some(Method::Head),
            "POST" => Some(Method::Post),
            "PUT" => Some(Method::Put),
            "PATCH" => Some(Method::Patch),
            "DELETE" => Some(Method::Delete),
            "OPTIONS" => Some(Method::Options),
            _ => None,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Method::Get => "GET",
            Method::Head => "HEAD",
            Method::Post => "POST",
            Method::Put => "PUT",
            Method::Patch => "PATCH",
            Method::Delete => "DELETE",
            Method::Options => "OPTIONS",
        }
    }

    /// Whether it only reads, and so needs no CSRF token.
    pub fn is_safe(self) -> bool {
        match self {
            Method::Get | Method::Head | Method::Options => true,
            Method::Post | Method::Put | Method::Patch | Method::Delete => false,
        }
    }
}

#[cfg(all(test, not(feature = "rattle")))]
mod tests {
    use super::*;

    #[test]
    fn round_trips_and_knows_the_safe_ones() {
        let all = [
            (Method::Get, true),
            (Method::Head, true),
            (Method::Post, false),
            (Method::Put, false),
            (Method::Patch, false),
            (Method::Delete, false),
            (Method::Options, true),
        ];
        for (method, safe) in all {
            assert_eq!(Method::parse(method.as_str()), Some(method));
            assert_eq!(method.is_safe(), safe);
        }
        for text in ["", "get", "GET ", "TRACE", "CONNECT"] {
            assert_eq!(Method::parse(text), None);
        }
    }
}
