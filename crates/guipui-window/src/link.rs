//! Links into an application.

#[cfg(not(target_arch = "wasm32"))]
use std::ffi::OsString;
use std::fmt::{self, Display, Formatter, Write};

/// Where in an application a link goes: `https://example.com/cube?side=2#code` and `ourapp://cube?side=2#code` are the
/// same. Anyone can make one, so what's in it is only ever a wish: show things for it, and never do them.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct Link {
    segments: Vec<String>,
    query: Vec<(String, String)>,
    fragment: Option<String>,
}

impl Link {
    /// `path` is plain words, such as `people/Zoë`. An empty one is the front page.
    pub fn new(path: &str) -> Link {
        let segments = path.split('/').filter(|segment| !segment.is_empty()).map(str::to_owned).collect();
        Link { segments, ..Link::default() }
    }

    /// Adds to the query.
    pub fn with(mut self, key: impl Into<String>, value: impl Display) -> Link {
        self.query.push((key.into(), value.to_string()));
        self
    }

    /// Adds the fragment, which is what's after `#`.
    pub fn at(mut self, fragment: impl Into<String>) -> Link {
        self.fragment = Some(fragment.into()).filter(|fragment| !fragment.is_empty());
        self
    }

    /// Reads a whole address or only what's after the host.
    pub fn parse(address: &str) -> Link {
        let (rest, fragment) = address.split_once('#').unwrap_or((address, ""));
        let (path, query) = rest.split_once('?').unwrap_or((rest, ""));
        let path = match path.split_once(':') {
            Some((scheme, after)) if is_scheme(scheme) => {
                let within = after.trim_start_matches('/');
                let has_host = ["http", "https"].iter().any(|web| scheme.eq_ignore_ascii_case(web));
                if has_host { within.split_once('/').map_or("", |(_, path)| path) } else { within }
            }
            _ => path,
        };
        let pairs = query.split('&').filter(|pair| !pair.is_empty()).map(|pair| {
            let (key, value) = pair.split_once('=').unwrap_or((pair, ""));
            (decoded(&key.replace('+', " ")), decoded(&value.replace('+', " ")))
        });
        Link {
            segments: path.split('/').filter(|segment| !segment.is_empty()).map(decoded).collect(),
            query: pairs.collect(),
            fragment: Some(decoded(fragment)).filter(|fragment| !fragment.is_empty()),
        }
    }

    /// The parts of the path.
    pub fn segments(&self) -> impl ExactSizeIterator<Item = &str> {
        self.segments.iter().map(String::as_str)
    }

    pub fn segment(&self, place: usize) -> Option<&str> {
        self.segments.get(place).map(String::as_str)
    }

    /// The first with this key.
    pub fn get(&self, key: &str) -> Option<&str> {
        self.all(key).next()
    }

    pub fn all<'link>(&'link self, key: &str) -> impl Iterator<Item = &'link str> {
        self.query.iter().filter(move |(own, _)| own == key).map(|(_, value)| value.as_str())
    }

    pub fn query(&self) -> impl ExactSizeIterator<Item = (&str, &str)> {
        self.query.iter().map(|(key, value)| (key.as_str(), value.as_str()))
    }

    pub fn fragment(&self) -> Option<&str> {
        self.fragment.as_deref()
    }

    pub fn is_front(&self) -> bool {
        *self == Link::default()
    }

    #[cfg_attr(not(target_arch = "wasm32"), expect(dead_code, reason = "only a browser has an address to keep up"))]
    pub(crate) fn same_page(&self, other: &Link) -> bool {
        self.segments == other.segments
    }
}

/// `/cube?side=2#code`, with what has to be escaped so.
impl Display for Link {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> fmt::Result {
        if self.segments.is_empty() {
            formatter.write_char('/')?;
        }
        for segment in &self.segments {
            write!(formatter, "/{}", Escaped(segment))?;
        }
        for (place, (key, value)) in self.query.iter().enumerate() {
            write!(formatter, "{}{}", if place == 0 { '?' } else { '&' }, Escaped(key))?;
            if !value.is_empty() {
                write!(formatter, "={}", Escaped(value))?;
            }
        }
        self.fragment.iter().try_for_each(|fragment| write!(formatter, "#{}", Escaped(fragment)))
    }
}

struct Escaped<'text>(&'text str);

impl Display for Escaped<'_> {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> fmt::Result {
        self.0.bytes().try_for_each(|byte| match byte {
            b'a'..=b'z' | b'A'..=b'Z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => formatter.write_char(byte.into()),
            _ => write!(formatter, "%{byte:02X}"),
        })
    }
}

/// The first of a program's arguments that's a link with its own scheme.
#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn address_among(scheme: &str, arguments: impl Iterator<Item = OsString>) -> Option<String> {
    let own = |argument: &String| argument.split_once(':').is_some_and(|(said, _)| said.eq_ignore_ascii_case(scheme));
    arguments.filter_map(|argument| argument.into_string().ok()).find(own)
}

pub(crate) fn is_scheme(scheme: &str) -> bool {
    scheme.starts_with(|letter: char| letter.is_ascii_alphabetic())
        && scheme.chars().all(|letter| letter.is_ascii_alphanumeric() || "+-.".contains(letter))
}

fn decoded(text: &str) -> String {
    let bytes = text.as_bytes();
    let hex = |at: usize| bytes.get(at).and_then(|byte| char::from(*byte).to_digit(16));
    let mut decoded = Vec::with_capacity(bytes.len());
    let mut at = 0;
    while let Some(byte) = bytes.get(at) {
        match (byte, hex(at + 1), hex(at + 2)) {
            (b'%', Some(high), Some(low)) => {
                decoded.push((high * 16 + low) as u8);
                at += 3;
            }
            _ => {
                decoded.push(*byte);
                at += 1;
            }
        }
    }
    String::from_utf8_lossy(&decoded).into_owned()
}

#[cfg(test)]
mod tests {
    use std::ffi::OsString;

    use super::{Link, address_among};

    #[test]
    fn the_web_and_the_desktop_say_the_same() {
        let link = Link::new("cube/top").with("side", 2).at("code");
        for address in [
            "https://example.com/cube/top?side=2#code",
            "ourapp://cube/top?side=2#code",
            "ourapp:///cube/top/?side=2#code",
            "ourapp:cube/top?side=2#code",
            "/cube/top?side=2#code",
        ] {
            assert_eq!(Link::parse(address), link, "{address}");
        }
        assert_eq!(link.to_string(), "/cube/top?side=2#code");
        assert_eq!((link.segment(1), link.get("side"), link.fragment()), (Some("top"), Some("2"), Some("code")));
        for front in ["", "/", "https://example.com", "https://example.com/", "ourapp://", "/?#"] {
            assert!(Link::parse(front).is_front(), "{front}");
        }
    }

    #[test]
    fn only_an_argument_with_the_scheme_is_a_link() {
        let given = ["--quiet", "/tmp/a:b", "other://x", "OurApp://people/3"].map(OsString::from);
        assert_eq!(address_among("ourapp", given.into_iter()).as_deref(), Some("OurApp://people/3"));
        assert_eq!(address_among("ourapp", ["people".into()].into_iter()), None);
    }

    #[test]
    fn anything_can_be_in_one_and_comes_back() {
        let odd = "50% & a/b? #\u{5e9}\u{1f600}+=\n";
        let mut link = Link::new("notes").with("words", odd).with("words", "").with(odd, "more").at(odd);
        link.segments.push(odd.to_owned());
        assert_eq!(Link::parse(&link.to_string()), link);
        assert_eq!(Link::parse(&format!("ourapp:/{link}")), link);
        assert_eq!(link.all("words").collect::<Vec<_>>(), [odd, ""]);
        assert_eq!(
            Link::parse("/time/12:30?a+b=c%20d&&flag&bad=%zz%").to_string(),
            "/time/12%3A30?a%20b=c%20d&flag&bad=%25zz%25"
        );
    }
}
