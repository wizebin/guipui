/// Words that can't be in an Android application's id, being Java's or Kotlin's.
const RESERVED: &[&str] = &[
    "abstract",
    "as",
    "boolean",
    "break",
    "byte",
    "case",
    "catch",
    "char",
    "class",
    "const",
    "continue",
    "default",
    "do",
    "double",
    "else",
    "enum",
    "extends",
    "false",
    "final",
    "float",
    "for",
    "fun",
    "goto",
    "if",
    "implements",
    "import",
    "in",
    "int",
    "interface",
    "is",
    "long",
    "native",
    "new",
    "null",
    "object",
    "package",
    "private",
    "protected",
    "public",
    "return",
    "short",
    "static",
    "super",
    "switch",
    "synchronized",
    "this",
    "throw",
    "throws",
    "transient",
    "true",
    "try",
    "typealias",
    "typeof",
    "val",
    "var",
    "void",
    "volatile",
    "when",
    "while",
];

/// What an application is called in each of the places it has a name.
#[derive(Debug, PartialEq, Eq)]
pub struct Named {
    pub package: String,
    pub library: String,
    pub title: String,
    pub id: String,
}

impl Named {
    pub fn new(package: &str, id: Option<&str>) -> Result<Named, String> {
        let allowed = |letter: char| letter.is_ascii_alphanumeric() || letter == '-' || letter == '_';
        if !package.starts_with(|letter: char| letter.is_ascii_alphabetic()) || !package.chars().all(allowed) {
            return Err(format!("{package:?} can't be a package: use letters, digits and -"));
        }
        let library = package.replace('-', "_");
        let spaced = library.replace('_', " ");
        let mut letters = spaced.chars();
        let title = letters.next().map(|first| first.to_uppercase().chain(letters).collect()).unwrap_or_default();
        // Apple takes no _ in one, and Android no -.
        let id = id.map_or_else(|| format!("com.example.{}", library.replace('_', "").to_lowercase()), str::to_owned);
        check(&id)?;
        Ok(Named { package: package.to_owned(), library, title, id })
    }
}

fn check(id: &str) -> Result<(), String> {
    let good = |part: &str| {
        part.starts_with(|letter: char| letter.is_ascii_alphabetic())
            && part.chars().all(|letter| letter.is_ascii_alphanumeric())
            && !RESERVED.contains(&part)
    };
    if id.contains('.') && id.split('.').all(good) {
        return Ok(());
    }
    Err(format!(
        "{id:?} can't be an id on both phones: it's words of letters and digits with dots between, as com.example.app"
    ))
}

pub fn package_in(manifest: &str) -> Option<String> {
    let mut lines = manifest.lines().map(str::trim).skip_while(|line| *line != "[package]").skip(1);
    let named = lines.by_ref().take_while(|line| !line.starts_with('[')).find_map(|line| {
        let (key, value) = line.split_once('=')?;
        (key.trim() == "name").then_some(value)
    })?;
    named.split('"').nth(1).map(str::to_owned)
}

#[cfg(test)]
mod tests {
    use super::{Named, package_in};

    #[test]
    fn each_place_gets_a_name_it_can_have() {
        let named = Named::new("card-game", None).unwrap();
        assert_eq!((named.library.as_str(), named.title.as_str()), ("card_game", "Card game"));
        assert_eq!(named.id, "com.example.cardgame");
        assert!(Named::new("3d", None).is_err());
        assert!(Named::new("a b", None).is_err());
        for bad in ["cards", "com.example.card-game", "com.new.cards", "com..cards", "com.3d.cards"] {
            assert!(Named::new("cards", Some(bad)).is_err(), "{bad}");
        }
    }

    #[test]
    fn the_package_is_found_in_its_manifest() {
        let manifest =
            "[lib]\nname = \"other\"\n\n[package]\nversion = \"1\"\nname = \"cards\" # ours\n[dependencies]\n";
        assert_eq!(package_in(manifest).as_deref(), Some("cards"));
        assert_eq!(package_in("[workspace]\nmembers = []"), None);
    }
}
