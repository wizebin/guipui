//! What a code editor colours.

use std::collections::HashSet;
use std::fmt::{Debug, Formatter};
use std::ops::Range;
use std::sync::{Arc, LazyLock};

use guipui::paint::Color;
use guipui::text::rich::{TextSpan, TextStyle};

use crate::theme::Theme;

/// What a piece of code is, which says its colour.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Part {
    Plain,
    Keyword,
    Type,
    Text,
    Number,
    Comment,
    Tag,
    Own(Color),
}

impl Part {
    pub fn color(self, theme: &Theme) -> Color {
        let (light, dark) = match self {
            Part::Own(color) => return color,
            Part::Plain => return theme.text,
            Part::Comment => return theme.muted,
            Part::Keyword => (0x9a_2fb0, 0xd0_9bf0),
            Part::Type => (0x0b_6e83, 0x6f_cbdc),
            Part::Text => (0x2c_7a2c, 0x9f_d08a),
            Part::Number => (0xa6_4b0a, 0xf0_a875),
            Part::Tag => (0x1f_5fd0, 0x7d_b4ff),
        };
        Color::hex(if theme.is_dark() { dark } else { light })
    }
}

pub type Parts = Vec<(Part, Range<usize>)>;

#[derive(Clone, Debug, Default, PartialEq)]
struct Words {
    keywords: HashSet<Arc<str>>,
    types: HashSet<Arc<str>>,
    ignore_case: bool,
    capital_types: bool,
    tags: bool,
    block_comment: Option<(Arc<str>, Arc<str>)>,
    quotes: Vec<(Arc<str>, bool)>,
    quoted_letters: bool,
}

#[derive(Clone)]
enum Reader {
    Words(Arc<Words>),
    Parser(Arc<dyn Fn(&str) -> Parts + Send + Sync>),
}

#[derive(Clone)]
pub struct Language {
    pub name: Arc<str>,
    pub line_comment: Option<Arc<str>>,
    pub indent: Arc<str>,
    reader: Reader,
}

impl Debug for Language {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> std::fmt::Result {
        write!(formatter, "Language({:?})", self.name)
    }
}

impl PartialEq for Language {
    fn eq(&self, other: &Language) -> bool {
        let same = match (&self.reader, &other.reader) {
            (Reader::Words(one), Reader::Words(other)) => Arc::ptr_eq(one, other) || one == other,
            (Reader::Parser(one), Reader::Parser(other)) => Arc::ptr_eq(one, other),
            _ => false,
        };
        same && (&self.name, &self.line_comment, &self.indent) == (&other.name, &other.line_comment, &other.indent)
    }
}

impl Default for Language {
    fn default() -> Language {
        Language::new("Plain text")
    }
}

fn set<Word: Into<Arc<str>>>(words: impl IntoIterator<Item = Word>) -> HashSet<Arc<str>> {
    words.into_iter().map(Into::into).collect()
}

fn listed(words: &str) -> impl Iterator<Item = &str> {
    words.split_whitespace()
}

impl Language {
    pub fn new(name: impl Into<Arc<str>>) -> Language {
        let reader = Reader::Words(Arc::default());
        Language { name: name.into(), line_comment: None, indent: "    ".into(), reader }
    }

    /// `parse` is given all of the source each time it changes. Keep it: two made apart are never equal.
    pub fn parsed(name: impl Into<Arc<str>>, parse: impl Fn(&str) -> Parts + Send + Sync + 'static) -> Language {
        Language { reader: Reader::Parser(Arc::new(parse)), ..Language::new(name) }
    }

    fn with(mut self, change: impl FnOnce(&mut Words)) -> Language {
        if let Reader::Words(words) = &mut self.reader {
            change(Arc::make_mut(words));
        }
        self
    }

    pub fn keywords<Word: Into<Arc<str>>>(self, keywords: impl IntoIterator<Item = Word>) -> Language {
        self.with(|words| words.keywords.extend(set(keywords)))
    }

    pub fn types<Word: Into<Arc<str>>>(self, types: impl IntoIterator<Item = Word>) -> Language {
        self.with(|words| words.types.extend(set(types)))
    }

    /// Takes any word with a capital letter for a type.
    pub fn capital_types(self) -> Language {
        self.with(|words| words.capital_types = true)
    }

    pub fn ignore_case(self) -> Language {
        self.with(|words| words.ignore_case = true)
    }

    pub fn comment(mut self, sign: impl Into<Arc<str>>) -> Language {
        self.line_comment = Some(sign.into());
        self
    }

    pub fn block_comment(self, start: impl Into<Arc<str>>, end: impl Into<Arc<str>>) -> Language {
        self.with(|words| words.block_comment = Some((start.into(), end.into())))
    }

    pub fn quote(self, quote: impl Into<Arc<str>>) -> Language {
        self.with(|words| words.quotes.push((quote.into(), false)))
    }

    pub fn long_quote(self, quote: impl Into<Arc<str>>) -> Language {
        self.with(|words| words.quotes.push((quote.into(), true)))
    }

    pub fn quoted_letters(self) -> Language {
        self.with(|words| words.quoted_letters = true)
    }

    pub fn tags(self) -> Language {
        self.with(|words| words.tags = true)
    }

    pub fn indent(mut self, indent: impl Into<Arc<str>>) -> Language {
        self.indent = indent.into();
        self
    }

    pub fn rust() -> Language {
        static RUST: LazyLock<Language> = LazyLock::new(|| {
            let keywords = "as async await break const continue crate dyn else enum false fn for if impl in let loop \
                            match mod move mut pub ref return self static struct super trait true type use while";
            let rust = Language::new("Rust").keywords(listed(keywords)).capital_types().tags();
            rust.comment("//").block_comment("/*", "*/").long_quote("\"").quoted_letters()
        });
        RUST.clone()
    }

    pub fn javascript() -> Language {
        static JAVASCRIPT: LazyLock<Language> = LazyLock::new(|| {
            let keywords = "as async await break case catch class const continue default delete do else enum export \
                            extends false finally for from function if implements import in instanceof interface let \
                            new null of return static super switch this throw true try type typeof undefined var \
                            void while yield";
            let types = "any bigint boolean never number object string symbol unknown";
            let script = Language::new("JavaScript").keywords(listed(keywords)).types(listed(types)).capital_types();
            let script = script.tags().comment("//").block_comment("/*", "*/").indent("  ");
            script.quote("\"").quote("'").long_quote("`")
        });
        JAVASCRIPT.clone()
    }

    pub fn python() -> Language {
        static PYTHON: LazyLock<Language> = LazyLock::new(|| {
            let keywords = "False None True and as assert async await break class continue def del elif else except \
                            finally for from global if import in is lambda match nonlocal not or pass raise return \
                            try while with yield";
            let types = "bool bytes dict float int list object set str tuple";
            let python = Language::new("Python").keywords(listed(keywords)).types(listed(types)).capital_types();
            python.comment("#").long_quote("\"\"\"").long_quote("'''").quote("\"").quote("'")
        });
        PYTHON.clone()
    }

    pub fn sql() -> Language {
        static SQL: LazyLock<Language> = LazyLock::new(|| {
            let keywords = "add all alter and as asc begin between by case check commit constraint create default \
                            delete desc distinct drop else end exists foreign from full group having if in index \
                            inner insert into is join key left like limit not null offset on or order outer primary \
                            references returning right rollback select set table then transaction union unique \
                            update using values view when where with";
            let types = "bigint blob boolean char date decimal double float int integer json jsonb numeric real \
                         serial smallint text time timestamp timestamptz uuid varchar";
            let sql = Language::new("SQL").keywords(listed(keywords)).types(listed(types)).ignore_case();
            sql.comment("--").block_comment("/*", "*/").long_quote("'").quote("\"").indent("  ")
        });
        SQL.clone()
    }

    pub fn json() -> Language {
        static JSON: LazyLock<Language> =
            LazyLock::new(|| Language::new("JSON").keywords(["true", "false", "null"]).quote("\"").indent("  "));
        JSON.clone()
    }

    /// The one a block of code in Markdown says it's in, such as `rs` or `python`.
    pub fn named(name: &str) -> Option<Language> {
        match name.to_ascii_lowercase().as_str() {
            "rust" | "rs" => Some(Language::rust()),
            "javascript" | "js" | "jsx" | "typescript" | "ts" | "tsx" => Some(Language::javascript()),
            "python" | "py" => Some(Language::python()),
            "sql" => Some(Language::sql()),
            "json" => Some(Language::json()),
            _ => None,
        }
    }

    /// What each piece that isn't plain is, in order.
    pub fn parts(&self, source: &str) -> Parts {
        match &self.reader {
            Reader::Words(words) => words.parts(source, self.line_comment.as_deref()),
            Reader::Parser(parse) => parse(source),
        }
    }

    /// The same as colours, for showing code in a `rich` text.
    pub fn tinted(&self, source: &str, theme: &Theme) -> Vec<TextSpan> {
        let parts = self.parts(source).into_iter();
        parts.map(|(part, bytes)| TextSpan::new(bytes, TextStyle::new().color(part.color(theme)))).collect()
    }
}

fn is_word(letter: char) -> bool {
    letter.is_alphanumeric() || letter == '_'
}

fn length_while(from: &str, keeps: impl Fn(char) -> bool) -> usize {
    from.find(|letter| !keeps(letter)).unwrap_or(from.len())
}

fn quoted(from: &str, quote: &str, long: bool) -> usize {
    let mut at = quote.len();
    while let Some(letter) = from[at..].chars().next() {
        match letter {
            '\n' if !long => return at,
            '\\' => at += 1 + from[at + 1..].chars().next().map_or(0, char::len_utf8),
            _ if from[at..].starts_with(quote) => return at + quote.len(),
            _ => at += letter.len_utf8(),
        }
    }
    from.len()
}

impl Words {
    fn known(&self, word: &str) -> Part {
        let lower = self.ignore_case.then(|| word.to_lowercase());
        let word = lower.as_deref().unwrap_or(word);
        if self.keywords.contains(word) {
            Part::Keyword
        } else if self.types.contains(word) || (self.capital_types && word.starts_with(char::is_uppercase)) {
            Part::Type
        } else {
            Part::Plain
        }
    }

    fn next(&self, from: &str, comment: Option<&str>, tag: bool) -> (Part, usize) {
        let first = from.chars().next().unwrap_or(' ');
        if comment.is_some_and(|sign| !sign.is_empty() && from.starts_with(sign)) {
            return (Part::Comment, length_while(from, |letter| letter != '\n'));
        }
        if let Some((start, end)) = self.block_comment.as_ref().filter(|(start, _)| from.starts_with(&**start)) {
            let inside = &from[start.len()..];
            return (Part::Comment, inside.find(&**end).map_or(from.len(), |at| start.len() + at + end.len()));
        }
        if let Some((quote, long)) = self.quotes.iter().find(|(quote, _)| from.starts_with(&**quote)) {
            return (Part::Text, quoted(from, quote, *long));
        }
        if self.quoted_letters && first == '\'' {
            let end = if from[1..].starts_with('\\') { from[2..].find('\'').map(|at| at + 3) } else { None };
            let plain = || from.char_indices().nth(2).filter(|(_, letter)| *letter == '\'').map(|(at, _)| at + 1);
            return end.or_else(plain).map_or((Part::Plain, 1), |length| (Part::Text, length));
        }
        if first.is_ascii_digit() {
            return (Part::Number, length_while(from, is_word));
        }
        if !is_word(first) {
            return (Part::Plain, first.len_utf8());
        }
        let length = length_while(from, is_word);
        (if tag { Part::Tag } else { self.known(&from[..length]) }, length)
    }

    fn parts(&self, source: &str, comment: Option<&str>) -> Parts {
        let mut parts = Vec::new();
        let mut at = 0;
        while at < source.len() {
            let before = &source[..at];
            let tag = self.tags && (before.ends_with("</") || before.ends_with(" <"));
            let (part, length) = self.next(&source[at..], comment, tag);
            if part != Part::Plain {
                parts.push((part, at..at + length));
            }
            at += length.max(1);
        }
        parts
    }
}

#[cfg(test)]
mod tests {
    use super::{Language, Part};

    fn of<'source>(language: &Language, source: &'source str, wanted: Part) -> Vec<&'source str> {
        let parts = language.parts(source).into_iter();
        parts.filter(|(part, _)| *part == wanted).map(|(_, bytes)| &source[bytes]).collect()
    }

    #[test]
    fn each_part_of_the_source_is_told_apart() {
        let source = "let name = \"a \\\" b\"; // done\n<row gap=8>{'x'}</row>\n&'a str /* é\n*/ '\\n'";
        let rust = Language::rust();
        assert_eq!(of(&rust, source, Part::Keyword), ["let"]);
        assert_eq!(of(&rust, source, Part::Text), ["\"a \\\" b\"", "'x'", "'\\n'"]);
        assert_eq!(of(&rust, source, Part::Comment), ["// done", "/* é\n*/"]);
        assert_eq!(of(&rust, source, Part::Number), ["8"]);
    }

    #[test]
    fn a_language_is_made_from_a_few_words() {
        let recipe = Language::new("Recipe").keywords(["mix", "bake"]).types(["flour"]).ignore_case().comment("#");
        let source = "Mix the FLOUR # then rest\nbakes, bake";
        assert_eq!(of(&recipe, source, Part::Keyword), ["Mix", "bake"]);
        assert_eq!(of(&recipe, source, Part::Type), ["FLOUR"]);
        assert_eq!(of(&recipe, source, Part::Comment), ["# then rest"]);
        assert_eq!(recipe, recipe.clone());
        assert_ne!(recipe, recipe.clone().keywords(["rest"]));
    }

    #[test]
    fn a_quote_left_open_ends_with_its_line_unless_it_can_be_long() {
        let python = Language::python();
        assert_eq!(of(&python, "a = 'open\nb = 1", Part::Text), ["'open"]);
        assert_eq!(of(&python, "\"\"\"a\n\"b\"\n\"\"\" + 1", Part::Text), ["\"\"\"a\n\"b\"\n\"\"\""]);
        assert_eq!(of(&Language::sql(), "select 'it\n' FROM t", Part::Keyword), ["select", "FROM"]);
        for source in ["\"\\", "'", "'\\", "/*", "`é"] {
            for language in [Language::rust(), Language::javascript(), python.clone(), Language::json()] {
                language.parts(source);
            }
        }
    }

    #[test]
    fn a_parser_of_your_own_tells_apart_what_it_likes() {
        let shouting = Language::parsed("Shouting", |source| {
            let found = source.match_indices('!').map(|(at, sign)| (Part::Tag, at..at + sign.len()));
            found.collect()
        });
        assert_eq!(of(&shouting, "hey! you!", Part::Tag), ["!", "!"]);
        assert_eq!(shouting, shouting.clone());
    }
}
