#[derive(Clone, Debug, Default, PartialEq)]
pub struct Person {
    pub name: String,
    pub email: String,
}

impl Person {
    pub fn matches(&self, sought: &str) -> bool {
        let sought = sought.trim().to_lowercase();
        [&self.name, &self.email].iter().any(|words| words.to_lowercase().contains(&sought))
    }
}
