use std::sync::Arc;

/// Made into a `String` first, as most words are.
pub struct Owned;

/// Shared as it is, with nothing copied.
pub struct Shared;

/// Words to show: anything that makes a `String`, or an `Arc<str>`. The marker only tells the two apart, and is worked out.
#[diagnostic::on_unimplemented(
    message = "`{Self}` can't be shown as text",
    note = "anything with `Display` can be given as `format!(\"{{}}\", it)`"
)]
pub trait IntoText<Marker> {
    fn into_text(self) -> Arc<str>;
}

impl<Words: Into<String>> IntoText<Owned> for Words {
    fn into_text(self) -> Arc<str> {
        self.into().into()
    }
}

impl IntoText<Shared> for Arc<str> {
    fn into_text(self) -> Arc<str> {
        self
    }
}

impl IntoText<Shared> for &Arc<str> {
    fn into_text(self) -> Arc<str> {
        self.clone()
    }
}
