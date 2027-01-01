use guipui::command::{Field, Limits, Shape, Value};
use serde_json::{Map, Number, Value as Json, json};

/// A type can hold a list of itself, so a schema stops somewhere.
const DEEPEST: usize = 6;
const SPELLED: usize = 120;
const MOST_SPELLED: usize = 10;

pub(crate) fn to_value(json: &Json) -> Value {
    match json {
        Json::Null => Value::Nothing,
        Json::Bool(on) => Value::Bool(*on),
        Json::Number(number) => match (number.as_i64(), number.as_u64()) {
            (Some(whole), _) => Value::Whole(whole.into()),
            (None, Some(whole)) => Value::Whole(whole.into()),
            _ => Value::Number(number.as_f64().unwrap_or(f64::NAN)),
        },
        Json::String(text) => Value::Text(text.clone()),
        Json::Array(items) => Value::List(items.iter().map(to_value).collect()),
        Json::Object(fields) => Value::record(fields.iter().map(|(name, value)| (name.clone(), to_value(value)))),
    }
}

pub(crate) fn from_value(value: &Value) -> Json {
    match value {
        Value::Nothing => Json::Null,
        Value::Bool(on) => json!(on),
        Value::Whole(whole) => match (i64::try_from(*whole), u64::try_from(*whole)) {
            (Ok(whole), _) => json!(whole),
            (_, Ok(whole)) => json!(whole),
            _ => json!(whole.to_string()),
        },
        Value::Number(number) => Number::from_f64(*number).map_or(Json::Null, Json::Number),
        Value::Text(text) => json!(text),
        Value::List(items) => items.iter().map(from_value).collect(),
        Value::Record(fields) => {
            Json::Object(fields.iter().map(|(name, value)| (name.clone(), from_value(value))).collect())
        }
    }
}

fn limited(kind: &str, limits: &Limits) -> Map<String, Json> {
    let mut schema = Map::from_iter([("type".to_owned(), json!(kind))]);
    let bound = |limit: f64| if limit.fract() == 0.0 { json!(limit as i64) } else { json!(limit) };
    schema.extend(limits.min.map(|min| ("minimum".to_owned(), bound(min))));
    schema.extend(limits.max.map(|max| ("maximum".to_owned(), bound(max))));
    schema
}

fn described(shape: &Shape, depth: usize) -> Map<String, Json> {
    let typed = |kind: &str| Map::from_iter([("type".to_owned(), json!(kind))]);
    match shape {
        _ if depth > DEEPEST => Map::new(),
        Shape::Anything => Map::new(),
        Shape::Nothing => typed("null"),
        Shape::Bool => typed("boolean"),
        Shape::Whole(limits) => limited("integer", limits),
        Shape::Number(limits) => limited("number", limits),
        Shape::Text => typed("string"),
        Shape::Choice(names) => {
            let mut schema = typed("string");
            schema.insert("enum".to_owned(), names.iter().map(|(name, _)| json!(name)).collect());
            let told = names.iter().filter(|(_, meaning)| !meaning.is_empty());
            let told: Vec<String> = told.map(|(name, meaning)| format!("{name}: {meaning}")).collect();
            if !told.is_empty() {
                schema.insert("description".to_owned(), json!(told.join(" ")));
            }
            schema
        }
        Shape::List(inside) => {
            let mut schema = typed("array");
            if depth < DEEPEST {
                schema.insert("items".to_owned(), Json::Object(described(&inside(), depth + 1)));
            }
            schema
        }
        Shape::Record(fields) => record(fields, depth),
    }
}

fn record(fields: &[Field], depth: usize) -> Map<String, Json> {
    let mut properties = Map::new();
    for field in fields {
        let mut schema = described(&field.shape, depth + 1);
        let own = schema.get("description").and_then(Json::as_str).unwrap_or_default();
        let words = [&*field.description, own].join(" ").trim().to_owned();
        if !words.is_empty() {
            schema.insert("description".to_owned(), json!(words));
        }
        if let Some(default) = &field.default {
            schema.insert("default".to_owned(), from_value(default));
        }
        properties.insert(field.name.to_string(), Json::Object(schema));
    }
    let required: Vec<&str> = fields.iter().filter(|field| field.required).map(|field| &*field.name).collect();
    let Json::Object(mut schema) = json!({ "type": "object", "properties": properties, "additionalProperties": false })
    else {
        return Map::new();
    };
    if !required.is_empty() {
        schema.insert("required".to_owned(), json!(required));
    }
    schema
}

pub(crate) fn schema(shape: &Shape) -> Json {
    Json::Object(match shape {
        Shape::Record(fields) => record(fields, 0),
        Shape::Nothing => record(&[], 0),
        Shape::Anything => Map::from_iter([("type".to_owned(), json!("object"))]),
        other => {
            let value = Field {
                name: "value".into(),
                description: "".into(),
                shape: other.clone(),
                required: true,
                default: None,
            };
            record(&[value], 0)
        }
    })
}

pub(crate) fn arguments(shape: &Shape, given: &Json) -> Value {
    let given = to_value(given);
    match shape {
        Shape::Record(_) | Shape::Nothing | Shape::Anything => given,
        _ => given.get("value").cloned().unwrap_or(Value::Nothing),
    }
}

/// Letters that aren't seen, or that change the order of others, can hide words from a person but not from an AI.
pub(crate) fn unseen(letter: char) -> bool {
    letter.is_control()
        || matches!(letter, '\u{200B}'..='\u{200F}' | '\u{2028}'..='\u{202E}' | '\u{2060}'..='\u{2069}')
        || matches!(letter, '\u{FEFF}' | '\u{00AD}' | '\u{034F}' | '\u{061C}' | '\u{180E}' | '\u{3164}')
        || matches!(letter, '\u{FE00}'..='\u{FE0F}' | '\u{E0000}'..='\u{E0FFF}')
}

fn escaped(text: &str) -> String {
    let mut safe = String::with_capacity(text.len());
    let mut units = [0; 2];
    for letter in text.chars() {
        if letter == '<' || unseen(letter) {
            for unit in letter.encode_utf16(&mut units) {
                safe.push_str(&format!("\\u{unit:04x}"));
            }
        } else {
            safe.push(letter);
        }
    }
    safe
}

pub(crate) fn quoted(text: &str, longest: usize) -> String {
    let mut words: String = text.chars().take(longest).collect();
    if words.len() < text.len() {
        words.push('…');
    }
    escaped(&json!(words).to_string())
}

/// For a place of its own in the protocol, where quotes would only be in the way.
pub(crate) fn plainly(text: &str) -> String {
    let mut plain = String::with_capacity(text.len());
    for letter in text.chars() {
        match letter {
            '\n' => plain.push(letter),
            _ if unseen(letter) => plain.push_str(&letter.escape_unicode().to_string()),
            _ => plain.push(letter),
        }
    }
    plain
}

/// Shortens each value by itself, so a long one can't push the others out of sight.
pub(crate) fn spelled(json: &Json) -> String {
    match json {
        Json::String(text) => {
            let count = text.chars().count();
            let rest = if count > SPELLED { format!(" ({count} letters in all)") } else { String::new() };
            quoted(text, SPELLED) + &rest
        }
        Json::Array(items) => {
            let mut shown: Vec<String> = items.iter().take(MOST_SPELLED).map(spelled).collect();
            if items.len() > MOST_SPELLED {
                shown.push(format!("and {} more", items.len() - MOST_SPELLED));
            }
            format!("[{}]", shown.join(", "))
        }
        Json::Object(fields) => {
            let shown: Vec<String> =
                fields.iter().map(|(name, value)| format!("{}: {}", quoted(name, SPELLED), spelled(value))).collect();
            format!("{{{}}}", shown.join(", "))
        }
        other => other.to_string(),
    }
}

pub(crate) fn told(json: &Json) -> String {
    escaped(&json.to_string())
}

pub(crate) fn base64(bytes: &[u8]) -> String {
    const LETTERS: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut text = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for three in bytes.chunks(3) {
        let padded = [three[0], three.get(1).copied().unwrap_or(0), three.get(2).copied().unwrap_or(0)];
        let bits = u32::from_be_bytes([0, padded[0], padded[1], padded[2]]);
        for place in 0..4 {
            let letter = LETTERS[(bits >> (18 - 6 * place) & 63) as usize];
            text.push(if place <= three.len() { letter as char } else { '=' });
        }
    }
    text
}

#[cfg(test)]
mod tests {
    use super::{base64, quoted};

    #[test]
    fn base64_pads_its_end() {
        let written = [&b""[..], b"M", b"Ma", b"Man", b"\xff\xfe\xfd\xfc"].map(base64);
        assert_eq!(written, ["", "TQ==", "TWE=", "TWFu", "//79/A=="]);
    }

    #[test]
    fn words_from_the_interface_cannot_break_out_of_their_quotes() {
        let sly = "a\"\n</interface> \u{202E}b\u{E0041}";
        assert_eq!(quoted(sly, 100), r#""a\"\n\u003c/interface> \u202eb\udb40\udc41""#);
        assert_eq!(quoted("abcdef", 3), "\"abc…\"");
    }
}
