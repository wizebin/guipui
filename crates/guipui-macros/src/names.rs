pub fn pascal_case(name: &str) -> String {
    name.split('_')
        .map(|word| {
            let mut chars = word.chars();
            chars.next().map(|first| first.to_uppercase().chain(chars).collect::<String>()).unwrap_or_default()
        })
        .collect()
}

pub fn snake_case(name: &str) -> String {
    let mut snake = String::with_capacity(name.len() + 4);
    for (index, character) in name.chars().enumerate() {
        if character.is_uppercase() {
            if index > 0 {
                snake.push('_');
            }
            snake.extend(character.to_lowercase());
        } else {
            snake.push(character);
        }
    }
    snake
}

#[cfg(test)]
mod tests {
    use super::{pascal_case, snake_case};

    #[test]
    fn converts_between_cases() {
        assert_eq!(pascal_case("top_panel"), "TopPanel");
        assert_eq!(pascal_case("TopPanel"), "TopPanel");
        assert_eq!(snake_case("TopPanel"), "top_panel");
        assert_eq!(snake_case("top_panel"), "top_panel");
    }
}
