use crate::element::Element;
use crate::ui::tree::{Pass, Recalled, Tree};

/// Lists sized by their rows settle over a few passes.
const PASSES: usize = 16;

impl<M: Clone + 'static> Tree<M> {
    /// Another tree, made from nothing and laid out, with the state of this one's components. What it takes over is what has
    /// happened, such as the heights a list has learned, and nothing that only saves work.
    pub(crate) fn anew(&mut self, root: &Element<M>, over: Option<&Element<M>>, pass: Pass) -> Tree<M> {
        let mut fresh = Tree {
            screen: self.screen.clone(),
            preferences: self.preferences.clone(),
            natives: self.natives.clone(),
            ..Tree::default()
        };
        fresh.context = fresh.everywhere().cloned().collect();
        let known = self.slots.iter().enumerate().filter_map(|(index, node)| Some((index, node.as_ref()?)));
        fresh.recalled = known
            .filter(|(_, node)| node.kept_for_focus || node.uneven.is_some())
            .map(|(index, node)| {
                let has_focus = node.kept_for_focus && self.child_holding(index, pass.keep).is_some();
                let apart = node.cells.last().copied().filter(|_| has_focus);
                (node.id, Recalled { apart, uneven: node.uneven.clone() })
            })
            .collect();
        fresh.components.states = self.components.states.lend();
        fresh.reconcile_root(root);
        if over.is_some() {
            fresh.reconcile_over(over);
        }
        for _ in 0..PASSES {
            fresh.layout(pass);
            if !fresh.needs_layout(pass.screen) {
                break;
            }
        }
        self.components.states.give_back(std::mem::take(&mut fresh.components.states));
        fresh
    }
}
