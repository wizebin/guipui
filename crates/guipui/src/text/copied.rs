//! Copied text with its styles: one form for another field like it, and HTML for other applications.

use std::fmt::Write;

use crate::paint::Color;
use crate::text::rich::{HOLE, RichText, TextSpan, TextStyle};

pub const KIND: &str = "application/x-guipui-text";
pub const HTML: &str = "text/html";

fn kept(words: &str) -> String {
    words.replace('\\', "\\\\").replace('\t', "\\t").replace('\n', "\\n")
}

fn read(words: &str) -> String {
    let mut letters = words.chars();
    let mut found = String::new();
    while let Some(letter) = letters.next() {
        found.extend(match letter {
            '\\' => letters.next().map(|letter| match letter {
                't' => '\t',
                'n' => '\n',
                other => other,
            }),
            other => Some(other),
        });
    }
    found
}

fn color(color: Color) -> String {
    format!("{},{},{},{}", color.red, color.green, color.blue, color.alpha)
}

fn read_color(words: &str) -> Option<Color> {
    let parts: Vec<f32> = words.split(',').filter_map(|part| part.parse().ok()).collect();
    let &[red, green, blue, alpha] = &parts[..] else { return None };
    parts.iter().all(|part| part.is_finite()).then_some(Color::srgba(red, green, blue, alpha))
}

/// A line for each span, an empty one, and then the text.
pub fn written(words: &RichText) -> String {
    let mut written = String::new();
    for TextSpan { part, style } in words.spans() {
        let mut said = vec![part.start.to_string(), part.end.to_string()];
        let mut say = |name: &str, value: Option<String>| {
            said.extend(value.map(|value| format!("{name}={value}")));
        };
        say("color", style.color.map(color));
        say("highlight", style.highlight.map(color));
        say("weight", style.weight.map(|weight| weight.to_string()));
        say("italic", style.italic.map(|italic| italic.to_string()));
        say("size", style.size.map(|size| size.to_string()));
        say("font", style.font.as_deref().map(kept));
        say("underline", style.underline.map(|underline| underline.to_string()));
        say("strike", style.strike.map(|strike| strike.to_string()));
        say("link", style.link.as_deref().map(kept));
        written.push_str(&said.join("\t"));
        written.push('\n');
    }
    written.push('\n');
    written.push_str(words.text());
    written
}

/// It comes from the clipboard, so it can be anything at all.
pub fn read_back(written: &str) -> Option<RichText> {
    let (spans, text) = match written.strip_prefix('\n') {
        Some(text) => ("", text),
        None => written.split_once("\n\n")?,
    };
    let mut words = RichText::from(text);
    for span in spans.lines() {
        let mut said = span.split('\t');
        let (start, end): (usize, usize) = (said.next()?.parse().ok()?, said.next()?.parse().ok()?);
        text.get(start..end)?;
        let mut style = TextStyle::new();
        for (name, value) in said.filter_map(|said| said.split_once('=')) {
            match name {
                "color" => style.color = read_color(value),
                "highlight" => style.highlight = read_color(value),
                "weight" => style.weight = value.parse().ok(),
                "italic" => style.italic = value.parse().ok(),
                "size" => style.size = value.parse().ok().filter(|size: &f32| size.is_finite() && *size > 0.0),
                "font" => style.font = Some(read(value).into()),
                "underline" => style.underline = value.parse().ok(),
                "strike" => style.strike = value.parse().ok(),
                "link" => style.link = Some(read(value).into()),
                _ => {}
            }
        }
        words.style(start..end, style);
    }
    Some(words)
}

fn escaped(words: &str) -> String {
    let words = words.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;");
    words.replace(HOLE, "").replace('\n', "<br>")
}

fn css(style: &TextStyle) -> String {
    let mut css = String::new();
    let hue = |color: Color| {
        let [red, green, blue] = [color.red, color.green, color.blue].map(|part| (part * 255.0).round() as u8);
        format!("rgba({red},{green},{blue},{})", color.alpha)
    };
    let mut say = |name: &str, value: Option<String>| {
        if let Some(value) = value {
            let _ = write!(css, "{name}:{value};");
        }
    };
    say("color", style.color.map(hue));
    say("background-color", style.highlight.map(hue));
    say("font-weight", style.weight.map(|weight| weight.to_string()));
    say("font-style", style.italic.map(|italic| if italic { "italic" } else { "normal" }.to_owned()));
    say("font-size", style.size.map(|size| format!("{size}px")));
    let family = |font: &str| format!("'{}'", font.replace(['\'', '\\'], ""));
    say("font-family", style.font.as_deref().map(family));
    let lines = [(style.underline, "underline"), (style.strike, "line-through")];
    let lines: Vec<&str> = lines.into_iter().filter(|(on, _)| *on == Some(true)).map(|(_, name)| name).collect();
    say("text-decoration", (!lines.is_empty()).then(|| lines.join(" ")));
    css
}

pub fn html(words: &RichText) -> String {
    let (text, mut done) = (words.text(), 0);
    let mut html = String::from("<meta charset=\"utf-8\">");
    for TextSpan { part, style } in words.spans() {
        html.push_str(&escaped(&text[done..part.start]));
        let (css, shown) = (escaped(&css(style)), escaped(&text[part.clone()]));
        let _ = match &style.link {
            Some(link) => write!(html, "<a href=\"{}\" style=\"{css}\">{shown}</a>", escaped(link)),
            None => write!(html, "<span style=\"{css}\">{shown}</span>"),
        };
        done = part.end;
    }
    html.push_str(&escaped(&text[done..]));
    html
}

#[cfg(test)]
mod tests {
    use super::{html, read_back, written};
    use crate::paint::Color;
    use crate::text::rich::{RichText, TextStyle};

    #[test]
    fn styles_come_back_as_they_were() {
        let everything = TextStyle::new().bold().italic().size(20).font("A\tB\\n").underline().strike();
        let everything = everything.color(Color::srgba(0.1, 0.2, 0.3, 0.4)).highlight(Color::WHITE).link("to\nhere=1");
        for words in [
            RichText::new(),
            RichText::from("\n\nplain\n\n"),
            RichText::from("é ").styled("all of it", everything).and("\n\nmore").styled("!", TextStyle::new().bold()),
        ] {
            assert_eq!(read_back(&written(&words)), Some(words));
        }
    }

    #[test]
    fn nonsense_is_refused() {
        for nonsense in ["", "x", "0\t9\n\nabc", "1\t2\n\né", "2\t1\n\nabc", "0\n\nabc"] {
            assert_eq!(read_back(nonsense), None, "{nonsense:?}");
        }
        let odd =
            read_back("0\t1\tsize=NaN\tcolor=1,2\tweight=-4\tshape=round\n\nabc").expect("what's odd is left out");
        assert_eq!(odd, RichText::from("abc"));
    }

    #[test]
    fn html_holds_nothing_that_was_only_words() {
        let words = RichText::from("<b>&").styled("\"x\"\ny", TextStyle::new().bold().link("a\"><script>"));
        let html = html(&words);
        assert!(html.ends_with(
            "&lt;b&gt;&amp;<a href=\"a&quot;&gt;&lt;script&gt;\" style=\"font-weight:700;\">&quot;x&quot;<br>y</a>"
        ));
    }
}
