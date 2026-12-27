use std::path::Path;

pub fn short(path: &Path, home: Option<&Path>) -> String {
    match home.and_then(|home| path.strip_prefix(home).ok()) {
        Some(rest) if rest.as_os_str().is_empty() => "~".to_owned(),
        Some(rest) => Path::new("~").join(rest).display().to_string(),
        None => path.display().to_string(),
    }
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::short;

    #[test]
    #[cfg(unix)]
    fn home_is_shown_short() {
        let home = Some(Path::new("/home/someone"));
        assert_eq!(short(Path::new("/home/someone/Desktop"), home), "~/Desktop");
        assert_eq!(short(Path::new("/home/someone"), home), "~");
        assert_eq!(short(Path::new("/tmp/shots"), home), "/tmp/shots");
    }
}
