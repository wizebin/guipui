#[path = "bridge.rs"]
pub mod bridge;

use accesskit as kit;
use kit::{ActionRequest, CustomAction, Node, NodeId, Role, TreeId, TreeInfo, TreeUpdate};

const CELL: Role = Role::GridCell;

fn custom(id: i32, description: String) -> CustomAction {
    CustomAction { id, description }
}

fn update(nodes: Vec<(NodeId, Node)>, root: Option<NodeId>, focus: NodeId) -> TreeUpdate {
    let named = |root| TreeInfo { toolkit_name: Some("guipui".to_owned()), ..TreeInfo::new(root) };
    TreeUpdate { nodes, tree: root.map(named), tree_id: TreeId::ROOT, focus }
}

fn target(request: &ActionRequest) -> NodeId {
    request.target_node
}

fn set_words(run: &mut Node, starts: Vec<u8>, _characters: usize) {
    run.set_word_starts(starts);
}
