use std::cell::{Cell, RefCell};

use wasm_bindgen::JsValue;
use web_sys::{Element, Event, Url};

use crate::Wake;
use crate::link::Link;
use crate::web::{document, hear, wake};

thread_local! {
    static IN_HASH: Cell<bool> = const { Cell::new(false) };
    /// None once the browser has gone somewhere by itself.
    static SHOWN: RefCell<Option<Link>> = const { RefCell::new(None) };
}

/// The folder a page says it's in with `<base href>`.
fn root() -> String {
    let said = document().and_then(|page| page.query_selector("base[href]").ok()?);
    let href = said.and_then(|base: Element| base.get_attribute("href"));
    let place = web_sys::window().and_then(|window| window.location().href().ok());
    let base = href.zip(place).and_then(|(href, place)| Url::new_with_base(&href, &place).ok());
    let path = base.map_or_else(|| "/".to_owned(), |base| base.pathname());
    path[..path.rfind('/').map_or(0, |last| last + 1)].to_owned()
}

fn here() -> Option<Link> {
    let location = web_sys::window()?.location();
    let hash = location.hash().ok()?;
    if IN_HASH.get() {
        return Some(Link::parse(hash.trim_start_matches('#')));
    }
    let path = location.pathname().ok()?;
    let within = path.strip_prefix(&root()).unwrap_or(&path);
    let within = within.strip_suffix("index.html").unwrap_or(within);
    Some(Link::parse(&format!("/{within}{}{hash}", location.search().ok()?)))
}

pub fn hear_links(in_hash: bool) {
    IN_HASH.set(in_hash);
    hear(web_sys::window(), "popstate", false, |_: Event| {
        SHOWN.take();
        if let Some(link) = here() {
            wake(Wake::Link(link));
        }
    });
}

fn put(link: &Link, step: bool) -> Option<()> {
    let window = web_sys::window()?;
    let address = if IN_HASH.get() {
        let location = window.location();
        format!("{}{}#{link}", location.pathname().ok()?, location.search().ok()?)
    } else {
        format!("{}{}", root(), link.to_string().trim_start_matches('/'))
    };
    let history = window.history().ok()?;
    let put = if step { web_sys::History::push_state_with_url } else { web_sys::History::replace_state_with_url };
    put(&history, &JsValue::NULL, "", Some(&address)).ok()
}

#[derive(Default)]
pub struct Address {}

impl Address {
    pub fn first(&self) -> Option<Link> {
        here().filter(|link| !link.is_front())
    }

    pub fn show(&mut self, now: Link) {
        let shown = SHOWN.take();
        if shown.as_ref() != Some(&now) && here().as_ref() != Some(&now) {
            // A browser refuses when there's too much of it, and then the next change has another go.
            if put(&now, shown.is_some_and(|shown| !shown.same_page(&now))).is_none() {
                return;
            }
        }
        SHOWN.set(Some(now));
    }
}
