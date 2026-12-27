use std::fs;
use std::path::Path;

use guipui::VERSION;

#[test]
fn people_are_told_to_install_this_version() {
    let top = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    for page in ["README.md", "docs/guide.md"] {
        let text = fs::read_to_string(top.join(page)).unwrap();
        let after = |sign: &str| text.split(sign).skip(1).map(str::to_owned).collect::<Vec<_>>();
        let tags = [after("--tag v"), after("tag = \"v")].concat();
        assert!(!tags.is_empty(), "{page}");
        for tag in tags {
            let said = tag.split([' ', '"', '\n']).next();
            assert_eq!(said, Some(VERSION), "{page}: scripts/set-version.sh changes them all");
        }
    }
}
