//! Markdown, shown with the theme. Needs the `markdown` feature.

use std::ops::Range;
use std::sync::Arc;

use guipui::access::Role;
use guipui::component::{Callback, Cx, component};
use guipui::element::{Element, column, hscroll, rich, row, text};
use guipui::paint::Paint;
use guipui::style::{Align, Justify, Length, TextAlign};
use guipui::text::rich::{RichText, TextStyle};
use pulldown_cmark::{Alignment, CodeBlockKind, Event, Options, Parser, Tag, TagEnd};

use crate::code::MONOSPACE;
use crate::controls::divider;
use crate::icons::check;
use crate::language::Language;
use crate::theme::{Theme, theme};

/// Lists and quotes deeper than this are shown at this depth, as each takes some of the stack to lay out.
const DEEPEST: usize = 12;
const LINE: f32 = 1.4;
const HEADINGS: [f32; 6] = [1.7, 1.4, 1.2, 1.1, 1.0, 1.0];
const LETTERS: Range<usize> = 4..40;
/// Longer words than this are broken in a table.
const LONGEST_WORD: usize = 24;
/// About how wide a letter is, for its height.
const ADVANCE: f32 = 0.62;
const CELL_PAD: f32 = 10.0;

/// Begin with `MarkdownProps::new`, and change what should be different.
pub struct MarkdownProps<M> {
    pub source: Arc<str>,
    /// None is the theme's.
    pub text_size: Option<f32>,
    /// Given the address of a link, or of a picture, which is shown as a link. It's whatever the source says, so look at it
    /// before opening it.
    pub on_link: Callback<String, M>,
}

impl<M> MarkdownProps<M> {
    pub fn new(source: impl Into<Arc<str>>, on_link: Callback<String, M>) -> MarkdownProps<M> {
        MarkdownProps { source: source.into(), text_size: None, on_link }
    }
}

impl<M> Clone for MarkdownProps<M> {
    fn clone(&self) -> MarkdownProps<M> {
        MarkdownProps { source: self.source.clone(), text_size: self.text_size, on_link: self.on_link.clone() }
    }
}

impl<M> PartialEq for MarkdownProps<M> {
    fn eq(&self, other: &MarkdownProps<M>) -> bool {
        self.source == other.source && self.text_size == other.text_size && self.on_link == other.on_link
    }
}

#[derive(Clone, Debug, PartialEq)]
enum Block {
    Words(RichText),
    Heading(usize, RichText),
    Code(Arc<str>, Option<Language>),
    Quote(Vec<Block>),
    List(Option<u64>, Vec<Item>),
    Table(Vec<Alignment>, Vec<Vec<RichText>>),
    Rule,
}

#[derive(Clone, Debug, Default, PartialEq)]
struct Item {
    done: Option<bool>,
    blocks: Vec<Block>,
}

/// What's been begun and not ended.
enum Open {
    Page(Vec<Block>),
    Quote(Vec<Block>),
    List(Option<u64>, Vec<Item>),
    Item(Item),
}

struct Reader<'theme> {
    theme: &'theme Theme,
    open: Vec<Open>,
    /// How many lists and quotes were too deep to begin.
    flat: usize,
    words: RichText,
    styles: Vec<TextStyle>,
    code: Option<(String, Option<Language>)>,
    table: Option<(Vec<Alignment>, Vec<Vec<RichText>>)>,
}

impl Reader<'_> {
    fn style(&self) -> TextStyle {
        self.styles.last().cloned().unwrap_or_default()
    }

    fn styled(&mut self, style: TextStyle) {
        self.styles.push(style.over(&self.style()));
    }

    fn say(&mut self, words: &str) {
        match &mut self.code {
            Some((source, _)) => source.push_str(words),
            None => {
                let style = self.style();
                self.words = std::mem::take(&mut self.words).styled(words, style);
            }
        }
    }

    fn put(&mut self, block: Block) {
        match self.open.last_mut() {
            Some(Open::Page(blocks) | Open::Quote(blocks)) => blocks.push(block),
            Some(Open::Item(item)) => item.blocks.push(block),
            Some(Open::List(_, items)) => items.push(Item { done: None, blocks: vec![block] }),
            None => {}
        }
    }

    /// The words of an item in a tight list are in no paragraph.
    fn end_words(&mut self) {
        let words = std::mem::take(&mut self.words);
        let length = words.text().trim_end().len();
        if length > 0 {
            self.put(Block::Words(words.slice(0..length)));
        }
    }

    fn open(&mut self, open: Open) {
        self.end_words();
        if self.open.len() > DEEPEST * 2 {
            self.flat += 1;
        } else {
            self.open.push(open);
        }
    }

    fn close(&mut self) {
        self.end_words();
        if self.flat > 0 {
            self.flat -= 1;
            return;
        }
        match self.open.pop() {
            Some(Open::Quote(blocks)) => self.put(Block::Quote(blocks)),
            Some(Open::List(start, items)) => self.put(Block::List(start, items)),
            Some(Open::Item(item)) => match self.open.last_mut() {
                Some(Open::List(_, items)) => items.push(item),
                _ => item.blocks.into_iter().for_each(|block| self.put(block)),
            },
            Some(Open::Page(_)) | None => {}
        }
    }

    fn start(&mut self, tag: Tag<'_>) {
        match tag {
            Tag::BlockQuote(_) => self.open(Open::Quote(Vec::new())),
            Tag::List(start) => self.open(Open::List(start, Vec::new())),
            Tag::Item => self.open(Open::Item(Item::default())),
            Tag::CodeBlock(kind) => {
                self.end_words();
                let named = match &kind {
                    CodeBlockKind::Fenced(named) => named.split([' ', ',']).next().unwrap_or_default(),
                    CodeBlockKind::Indented => "",
                };
                self.code = Some((String::new(), Language::named(named)));
            }
            Tag::Table(aligned) => {
                self.end_words();
                self.table = Some((aligned, Vec::new()));
            }
            Tag::TableHead | Tag::TableRow => {
                if let Some((_, rows)) = &mut self.table {
                    rows.push(Vec::new());
                }
            }
            Tag::Paragraph | Tag::Heading { .. } | Tag::HtmlBlock => self.end_words(),
            Tag::Emphasis => self.styled(TextStyle::new().italic()),
            Tag::Strong => self.styled(TextStyle::new().bold()),
            Tag::Strikethrough => self.styled(TextStyle::new().strike()),
            Tag::Link { dest_url, .. } | Tag::Image { dest_url, .. } => {
                self.styled(TextStyle::new().color(self.theme.accent).underline().link(&*dest_url));
            }
            _ => {}
        }
    }

    fn end(&mut self, tag: TagEnd) {
        match tag {
            TagEnd::BlockQuote(_) | TagEnd::List(_) | TagEnd::Item => self.close(),
            TagEnd::CodeBlock => {
                if let Some((source, language)) = self.code.take() {
                    self.put(Block::Code(source.trim_end_matches('\n').into(), language));
                }
            }
            TagEnd::Table => {
                if let Some((aligned, rows)) = self.table.take() {
                    self.put(Block::Table(aligned, rows));
                }
            }
            TagEnd::TableCell => {
                let words = std::mem::take(&mut self.words);
                if let Some(cells) = self.table.as_mut().and_then(|(_, rows)| rows.last_mut()) {
                    cells.push(words);
                }
            }
            TagEnd::Heading(level) => {
                let words = std::mem::take(&mut self.words);
                self.put(Block::Heading(level as usize, words));
            }
            TagEnd::Paragraph | TagEnd::HtmlBlock => self.end_words(),
            TagEnd::Emphasis | TagEnd::Strong | TagEnd::Strikethrough | TagEnd::Link | TagEnd::Image => {
                self.styles.pop();
            }
            _ => {}
        }
    }

    fn hear(&mut self, event: Event<'_>) {
        match event {
            Event::Start(tag) => self.start(tag),
            Event::End(tag) => self.end(tag),
            Event::Text(words) => self.say(&words),
            Event::Code(words) => {
                self.styled(TextStyle::new().font(MONOSPACE).highlight(self.theme.raised));
                self.say(&words);
                self.styles.pop();
            }
            Event::InlineHtml(tag) if is_break(&tag) => self.say("\n"),
            Event::Html(words) | Event::InlineHtml(words) => self.say(&words),
            Event::SoftBreak => self.say(" "),
            Event::HardBreak => self.say("\n"),
            Event::Rule => {
                self.end_words();
                self.put(Block::Rule);
            }
            Event::TaskListMarker(done) => {
                if let Some(Open::Item(item)) = self.open.last_mut() {
                    item.done = Some(done);
                }
            }
            _ => {}
        }
    }
}

fn is_break(tag: &str) -> bool {
    let inside = tag.trim_start_matches('<').trim_end_matches('>').trim_end_matches('/');
    inside.trim().eq_ignore_ascii_case("br")
}

fn blocks_of(source: &str, theme: &Theme) -> Vec<Block> {
    let open = vec![Open::Page(Vec::new())];
    let words = RichText::new();
    let mut reader = Reader { theme, open, flat: 0, words, styles: Vec::new(), code: None, table: None };
    let options = Options::ENABLE_TABLES | Options::ENABLE_STRIKETHROUGH | Options::ENABLE_TASKLISTS;
    for event in Parser::new_ext(source, options) {
        reader.hear(event);
    }
    match reader.open.into_iter().next() {
        Some(Open::Page(blocks)) => blocks,
        _ => Vec::new(),
    }
}

struct Look<'around, M> {
    theme: &'around Theme,
    size: f32,
    on_link: &'around Callback<String, M>,
}

impl<M: Clone + Send + Sync + 'static> Look<'_, M> {
    fn words(&self, words: &RichText, size: f32) -> Element<M> {
        let on_link = self.on_link.clone();
        let words = rich(words.clone()).font_size(size).line_height(LINE).color(self.theme.text).selectable();
        words.on_link(move |to| on_link.call(to.to_owned()))
    }

    fn blocks(&self, blocks: &[Block]) -> Element<M> {
        column().gap(self.size * 0.7).children(blocks.iter().map(|block| self.block(block)))
    }

    fn block(&self, block: &Block) -> Element<M> {
        match block {
            Block::Words(words) => self.words(words, self.size),
            Block::Heading(level, words) => {
                let size = self.size * HEADINGS[level.clamp(&1, &6) - 1];
                self.words(words, size).weight(600).role(Role::Heading).level(*level)
            }
            Block::Code(source, language) => self.code(source, language.as_ref()),
            Block::Quote(blocks) => {
                let bar = row().width(3).shrink(0).background(self.theme.line);
                row().gap(12).child(bar).child(self.blocks(blocks).expand(1).width(Length::Fill(1.0)))
            }
            Block::List(start, items) => {
                let of = items.len();
                let item = |(place, item): (usize, &Item)| self.item(*start, place, item).position(place + 1, of);
                column().gap(self.size * 0.35).role(Role::List).children(items.iter().enumerate().map(item))
            }
            Block::Table(aligned, rows) => self.table(aligned, rows),
            Block::Rule => divider(self.theme),
        }
    }

    fn code(&self, source: &Arc<str>, language: Option<&Language>) -> Element<M> {
        let size = self.size * 0.92;
        let shown = text(source.clone()).font(MONOSPACE).font_size(size).color(self.theme.text).no_wrap().selectable();
        let shown = match language {
            Some(language) => shown.spans(language.tinted(source, self.theme)),
            None => shown,
        };
        hscroll().paint(self.theme.boxed(self.theme.surface, self.theme.line)).pad(12).child(shown.shrink(0))
    }

    fn item(&self, start: Option<u64>, place: usize, item: &Item) -> Element<M> {
        let sign = match (item.done, start) {
            (Some(done), _) => self.tick(done),
            (None, Some(start)) => self.sign(format!("{}.", start.saturating_add(place as u64))),
            (None, None) => self.sign("•".to_owned()),
        };
        // As tall as a line of the words beside it.
        let line = self.sign(" ".to_owned()).decorative();
        let sign = row().min_width(self.size * 1.4).shrink(0).align(Align::Center).child(line).child(sign);
        let blocks = self.blocks(&item.blocks).expand(1).width(Length::Fill(1.0));
        row().gap(4).role(Role::ListItem).child(sign.justify(Justify::End).pad_xy(4, 0)).child(blocks)
    }

    fn sign(&self, sign: String) -> Element<M> {
        text(sign).font_size(self.size).line_height(LINE).color(self.theme.muted).no_wrap()
    }

    fn tick(&self, done: bool) -> Element<M> {
        let theme = self.theme;
        let (fill, edge) = if done { (theme.accent, theme.accent) } else { (theme.background, theme.line) };
        column()
            .size(self.size, self.size)
            .center_content()
            .paint(Paint { radius: 3.0, ..theme.boxed(fill, edge) })
            .role(Role::Checkbox)
            .label(if done { "Done" } else { "Not done" })
            .checked(done)
            .child(done.then(|| check(self.size * 0.7, theme.on_accent)))
    }

    fn table(&self, aligned: &[Alignment], rows: &[Vec<RichText>]) -> Element<M> {
        // Each row is laid out alone, so a column's share and least width are worked out once for all of them.
        let sizes = |place: usize| {
            let cells = || rows.iter().filter_map(|cells| cells.get(place)).map(RichText::text);
            let letters = cells().map(|words| words.chars().count()).max().unwrap_or(0);
            let word = cells().flat_map(str::split_whitespace).map(|word| word.chars().count()).max().unwrap_or(0);
            let least = word.min(LONGEST_WORD) as f32 * self.size * ADVANCE + CELL_PAD * 2.0;
            (letters.clamp(LETTERS.start, LETTERS.end) as f32, least)
        };
        let columns: Vec<(f32, f32)> = (0..aligned.len()).map(sizes).collect();
        let cell = |head: bool, place: usize, words: &RichText| {
            let align = match aligned.get(place) {
                Some(Alignment::Right) => TextAlign::End,
                Some(Alignment::Center) => TextAlign::Center,
                _ => TextAlign::Start,
            };
            let words = self.words(words, self.size).text_align(align).weight(if head { 600 } else { 400 });
            let (share, least) = columns.get(place).copied().unwrap_or((1.0, 0.0));
            let role = if head { Role::ColumnHeader } else { Role::Cell };
            column().width(Length::Fill(share)).min_width(least).pad_xy(CELL_PAD, 6).role(role).child(words)
        };
        let line = |(number, cells): (usize, &Vec<RichText>)| {
            let cells = cells.iter().enumerate().map(|(place, words)| cell(number == 0, place, words));
            let line = row().role(Role::Row).children(cells);
            column().child((number > 0).then(|| divider(self.theme))).child(line)
        };
        let width: f32 = columns.iter().map(|(_, least)| least).sum();
        let table = column().min_width(width).expand(1).role(Role::Grid).children(rows.iter().enumerate().map(line));
        hscroll().paint(self.theme.boxed(self.theme.background, self.theme.line)).child(table.shrink(0))
    }
}

fn render<M: Clone + Send + Sync + 'static>(cx: &mut Cx, props: &MarkdownProps<M>) -> Element<M> {
    let theme = theme(cx);
    let source = props.source.clone();
    let blocks = cx.memo("blocks", (source.clone(), theme), || blocks_of(&source, &theme));
    let look = Look { theme: &theme, size: props.text_size.unwrap_or(theme.text_size), on_link: &props.on_link };
    look.blocks(&blocks).selection_group()
}

/// Shows Markdown: headings, lists, tasks, quotes, tables, code in its colours, and links. What's in HTML is shown as it's written,
/// and a picture as a link to it, so nothing is fetched or run.
pub fn markdown<M: Clone + Send + Sync + 'static>(props: MarkdownProps<M>) -> Element<M> {
    component(render::<M>, props)
}
