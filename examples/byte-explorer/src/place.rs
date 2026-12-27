/// Reads an offset as a person writes one: `0x1F0`, `1F0h` or `$1F0` for hex, `496` for decimal, and `+16` or `-0x10`
/// from where they are. Anything with a letter from A to F is hex too.
pub fn read_place(words: &str, here: u64) -> Option<u64> {
    let words = words.trim();
    if let Some(ahead) = words.strip_prefix('+') {
        return here.checked_add(read_number(ahead)?);
    }
    if let Some(back) = words.strip_prefix('-') {
        return here.checked_sub(read_number(back)?);
    }
    read_number(words)
}

fn read_number(words: &str) -> Option<u64> {
    let plain: String =
        words.chars().filter(|letter| !matches!(letter, ' ' | '_' | ',')).collect::<String>().to_ascii_lowercase();
    let marked = plain.strip_prefix("0x").or_else(|| plain.strip_prefix('$')).or_else(|| plain.strip_suffix('h'));
    let (digits, base) = match marked {
        Some(digits) => (digits, 16),
        None if plain.contains(|letter: char| letter.is_ascii_alphabetic()) => (plain.as_str(), 16),
        None => (plain.as_str(), 10),
    };
    let clean = !digits.is_empty() && digits.chars().all(|letter| letter.is_ascii_hexdigit());
    clean.then(|| u64::from_str_radix(digits, base).ok()).flatten()
}

/// Reads bytes written in hex, with or without spaces between them.
pub fn read_hex(words: &str) -> Option<Vec<u8>> {
    let mut digits = Vec::new();
    for part in words.split(|letter: char| letter.is_whitespace() || matches!(letter, ',' | ':' | '-')) {
        let part = part.strip_prefix("0x").or_else(|| part.strip_prefix("0X")).unwrap_or(part);
        for letter in part.chars() {
            digits.push(letter.to_digit(16)? as u8);
        }
    }
    let whole = !digits.is_empty() && digits.len().is_multiple_of(2);
    whole.then(|| digits.chunks(2).map(|pair| pair[0] << 4 | pair[1]).collect())
}

pub fn written(offset: u64) -> String {
    format!("0x{offset:X}")
}

/// A whole number with gaps between its thousands.
pub fn grouped(number: u64) -> String {
    let digits = number.to_string();
    let mut words = String::with_capacity(digits.len() * 4 / 3);
    for (place, digit) in digits.chars().enumerate() {
        if place > 0 && (digits.len() - place).is_multiple_of(3) {
            words.push(',');
        }
        words.push(digit);
    }
    words
}

pub fn size(bytes: u64) -> String {
    const UNITS: [&str; 5] = ["KB", "MB", "GB", "TB", "PB"];
    if bytes < 1000 {
        return if bytes == 1 { "1 byte".to_owned() } else { format!("{bytes} bytes") };
    }
    let mut amount = bytes as f64 / 1000.0;
    let mut unit = 0;
    while amount >= 999.95 && unit + 1 < UNITS.len() {
        amount /= 1000.0;
        unit += 1;
    }
    format!("{amount:.1} {}", UNITS[unit])
}

#[cfg(test)]
mod tests;
