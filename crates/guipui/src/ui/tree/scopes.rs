//! Where the keys around an element belong.

use std::sync::Arc;

use crate::id::NodeId;

/// Whichever component wrote a key, `ROOT` for what no component did, or a row of a list.
#[derive(Clone, Copy, PartialEq)]
enum Maker {
    Of(NodeId),
    Row,
}

struct Scope {
    maker: Maker,
    id: NodeId,
    component: bool,
    outer: Option<Scopes>,
}

/// The nearest first.
#[derive(Clone)]
pub(super) struct Scopes(Arc<Scope>);

impl Scopes {
    pub(super) fn root(id: NodeId) -> Scopes {
        Scopes(Arc::new(Scope { maker: Maker::Of(NodeId::ROOT), id, component: false, outer: None }))
    }

    fn with(&self, maker: Maker, id: NodeId, component: bool) -> Scopes {
        Scopes(Arc::new(Scope { maker, id, component, outer: Some(self.clone()) }))
    }

    pub(super) fn rows(&self, list: NodeId) -> Scopes {
        self.with(Maker::Row, list, false)
    }

    pub(super) fn component(&self, id: NodeId) -> Scopes {
        self.with(Maker::Of(id), id, true)
    }

    pub(super) fn keyed(&self, maker: NodeId, id: NodeId) -> Scopes {
        self.with(Maker::Of(maker), id, false)
    }

    pub(super) fn id(&self) -> NodeId {
        self.0.id
    }

    fn outward(&self) -> impl Iterator<Item = &Scopes> {
        std::iter::successors(Some(self), |scopes| scopes.0.outer.as_ref())
    }

    /// Where a key belongs that this component wrote, wherever it's shown. A list may show one element in many rows, so
    /// in a row it's only looked for within that.
    pub(super) fn of(&self, maker: NodeId) -> NodeId {
        let within = self.outward().take_while(|scopes| scopes.0.maker != Maker::Row);
        within.into_iter().find(|scopes| scopes.0.maker == Maker::Of(maker)).map_or(self.0.id, Scopes::id)
    }

    /// As it was around a component.
    pub(super) fn around(&self, component: NodeId) -> Scopes {
        let own = self.outward().find(|scopes| scopes.0.component && scopes.0.id == component);
        own.and_then(|scopes| scopes.0.outer.clone()).unwrap_or_else(|| self.clone())
    }
}
