#[path = "bridge.rs"]
pub mod bridge;

use accesskit_bevy as kit;
use kit::{ActionRequest, CustomAction, Node, NodeId, Role, Tree, TreeUpdate};

const CELL: Role = Role::Cell;

fn custom(id: i32, description: String) -> CustomAction {
    CustomAction { id, description: description.into() }
}

fn update(nodes: Vec<(NodeId, Node)>, root: Option<NodeId>, focus: NodeId) -> TreeUpdate {
    let named = |root| Tree { toolkit_name: Some("guipui".to_owned()), ..Tree::new(root) };
    TreeUpdate { nodes, tree: root.map(named), focus }
}

fn target(request: &ActionRequest) -> NodeId {
    request.target
}

fn set_words(run: &mut Node, starts: Vec<u8>, characters: usize) {
    let ends = starts.iter().skip(1).map(|start| *start as usize).chain([characters]);
    // Whatever comes before the first word counts as one.
    let leading = starts.first().filter(|start| **start > 0).copied();
    let lengths = starts.iter().zip(ends).map(|(start, end)| (end - *start as usize) as u8);
    run.set_word_lengths(leading.into_iter().chain(lengths).collect::<Vec<u8>>());
}

#[cfg(test)]
mod tests {
    use super::set_words;
    use accesskit_bevy::{Node, Role};

    #[test]
    fn words_reach_the_older_accesskit_as_lengths() {
        let mut run = Node::new(Role::TextRun);
        set_words(&mut run, vec![2, 5], 9);
        assert_eq!(run.word_lengths(), [2, 3, 4]);
    }
}
