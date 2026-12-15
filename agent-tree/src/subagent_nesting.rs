use std::collections::HashMap;

use crate::agent_discovery::AgentNode;

/// A sub-agent read from disk, with the Agent tool call id that launched it.
pub struct SubagentFile {
    pub node: AgentNode,
    pub parent_tool_use_id: Option<String>,
}

// PUBLIC API

/// Puts each sub-agent under the sub-agent whose Agent call launched it; the rest sit under the main session.
pub fn nest_subagents(subagents: Vec<SubagentFile>) -> Vec<AgentNode> {
    let owner_of_tool_use: HashMap<&str, usize> = subagents
        .iter()
        .enumerate()
        .flat_map(|(index, subagent)| {
            subagent
                .node
                .summary
                .agent_tool_use_ids
                .iter()
                .map(move |id| (id.as_str(), index))
        })
        .collect();

    let mut top_level = Vec::new();
    let mut nested_under: Vec<Vec<usize>> = vec![Vec::new(); subagents.len()];
    for (index, subagent) in subagents.iter().enumerate() {
        let launching_subagent = subagent
            .parent_tool_use_id
            .as_deref()
            .and_then(|id| owner_of_tool_use.get(id).copied())
            .filter(|&owner| owner != index);
        match launching_subagent {
            Some(owner) => nested_under[owner].push(index),
            None => top_level.push(index),
        }
    }

    let mut taken: Vec<Option<AgentNode>> = subagents
        .into_iter()
        .map(|subagent| Some(subagent.node))
        .collect();
    let mut result: Vec<AgentNode> = top_level
        .into_iter()
        .filter_map(|index| attach_children(index, &nested_under, &mut taken))
        .collect();
    result.sort_by_key(|node| node.last_write);
    result
}

/// Taking each node out of `taken` means a node is attached at most once, so a cycle cannot recurse.
fn attach_children(
    index: usize,
    nested_under: &[Vec<usize>],
    taken: &mut [Option<AgentNode>],
) -> Option<AgentNode> {
    let mut node = taken.get_mut(index)?.take()?;
    for &child in &nested_under[index] {
        if let Some(child_node) = attach_children(child, nested_under, taken) {
            node.children.push(child_node);
        }
    }
    Some(node)
}
