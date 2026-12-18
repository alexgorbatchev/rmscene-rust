use crate::{builder::block_with_versions, *};
use std::collections::{HashMap, HashSet};

/// Summary metadata for a top-level layer in a [`Scene`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LayerInfo {
    pub node_id: CrdtId,
    pub group_item_id: Option<CrdtId>,
    pub name: String,
    pub visible: bool,
    pub line_count: usize,
    pub highlighter_count: usize,
}

impl LayerInfo {
    /// Total number of active strokes (both ordinary lines and highlighters) in this layer.
    pub fn stroke_count(&self) -> usize {
        self.line_count + self.highlighter_count
    }
}

pub(crate) fn order_crdt_items(items: &[(CrdtId, CrdtId, CrdtId)]) -> Vec<usize> {
    let n = items.len();
    let mut index_by_id = HashMap::with_capacity(n);
    for (idx, (item_id, _, _)) in items.iter().enumerate() {
        index_by_id.entry(*item_id).or_insert(idx);
    }

    let mut placed: Vec<usize> = Vec::with_capacity(n);
    let mut is_placed = vec![false; n];

    for _ in 0..n {
        let next = (0..n)
            .find(|&i| {
                if is_placed[i] {
                    return false;
                }
                let (_, left, right) = items[i];
                let left_ready = index_by_id.get(&left).is_none_or(|&idx| is_placed[idx]);
                let right_ready = index_by_id.get(&right).is_none_or(|&idx| is_placed[idx]);
                left_ready && right_ready
            })
            .or_else(|| (0..n).find(|&i| !is_placed[i]))
            .expect("unplaced item remains");

        let (item_id, left_id, right_id) = items[next];
        let left_pos = placed.iter().position(|&p| items[p].0 == left_id);
        let right_pos = placed.iter().position(|&p| items[p].0 == right_id);

        match (left_pos, right_pos) {
            (Some(l), Some(r)) if l < r => {
                let mut pos = l + 1;
                while pos < r && items[placed[pos]].0 < item_id {
                    pos += 1;
                }
                placed.insert(pos, next);
            }
            (Some(l), _) => {
                let mut pos = l + 1;
                while pos < placed.len() && items[placed[pos]].0 < item_id {
                    pos += 1;
                }
                placed.insert(pos, next);
            }
            (None, Some(r)) => {
                let mut pos = r;
                while pos > 0
                    && items[placed[pos - 1]].0 > item_id
                    && items[placed[pos - 1]].2 == right_id
                {
                    pos -= 1;
                }
                placed.insert(pos, next);
            }
            (None, None) => placed.push(next),
        }
        is_placed[next] = true;
    }

    placed
}

#[derive(Clone)]
struct ResolvedNode {
    label: LwwValue<String>,
    visible: LwwValue<bool>,
}

pub(crate) struct SceneIndex {
    nodes: HashMap<CrdtId, ResolvedNode>,
    parent_of: HashMap<CrdtId, CrdtId>,
    /// Ordered top-level layers as `(layer_node_id, Option<root_group_item_id>)`.
    top_layers: Vec<(CrdtId, Option<CrdtId>)>,
    top_layer_set: HashSet<CrdtId>,
}

impl SceneIndex {
    pub(crate) fn analyze(scene: &Scene) -> Self {
        let mut nodes: HashMap<CrdtId, ResolvedNode> = HashMap::new();
        let mut node_order: Vec<CrdtId> = Vec::new();
        let mut parent_of: HashMap<CrdtId, CrdtId> = HashMap::new();
        let mut root_group_items: Vec<(CrdtId, CrdtId, CrdtId, CrdtId)> = Vec::new();

        for block in &scene.blocks {
            match &block.data {
                BlockData::Tree(tree) => {
                    parent_of.insert(tree.tree_id, tree.parent_id);
                }
                BlockData::Node(group) => {
                    if let Some(existing) = nodes.get_mut(&group.node_id) {
                        if group.label.timestamp >= existing.label.timestamp {
                            existing.label = group.label.clone();
                        }
                        if group.visible.timestamp >= existing.visible.timestamp {
                            existing.visible = group.visible.clone();
                        }
                    } else {
                        node_order.push(group.node_id);
                        nodes.insert(
                            group.node_id,
                            ResolvedNode {
                                label: group.label.clone(),
                                visible: group.visible.clone(),
                            },
                        );
                    }
                }
                BlockData::Group(group_item) => {
                    if group_item.item.deleted_length == 0
                        && let Some(child_id) = group_item.item.value
                    {
                        parent_of.insert(child_id, group_item.parent_id);
                        if group_item.parent_id == ROOT_NODE_ID {
                            root_group_items.push((
                                group_item.item.item_id,
                                group_item.item.left_id,
                                group_item.item.right_id,
                                child_id,
                            ));
                        }
                    }
                }
                _ => {}
            }
        }

        let crdt_tuples: Vec<(CrdtId, CrdtId, CrdtId)> = root_group_items
            .iter()
            .map(|&(id, left, right, _)| (id, left, right))
            .collect();
        let ordered_indices = order_crdt_items(&crdt_tuples);

        let mut top_layers = Vec::new();
        let mut top_layer_set = HashSet::new();

        for idx in ordered_indices {
            let (group_item_id, _, _, node_id) = root_group_items[idx];
            if top_layer_set.insert(node_id) {
                top_layers.push((node_id, Some(group_item_id)));
            }
        }

        // Discover any top-level nodes attached to root via SceneTree or standalone without GroupItem.
        for node_id in node_order {
            if node_id == ROOT_NODE_ID || top_layer_set.contains(&node_id) {
                continue;
            }
            let parent = parent_of.get(&node_id).copied();
            if parent.is_none() || parent == Some(ROOT_NODE_ID) {
                top_layer_set.insert(node_id);
                top_layers.push((node_id, None));
            }
        }

        Self {
            nodes,
            parent_of,
            top_layers,
            top_layer_set,
        }
    }

    pub(crate) fn owning_layer(&self, mut id: CrdtId) -> Option<CrdtId> {
        let mut visited = HashSet::new();
        while visited.insert(id) {
            if self.top_layer_set.contains(&id) {
                return Some(id);
            }
            let &parent = self.parent_of.get(&id)?;
            if parent == ROOT_NODE_ID {
                return None;
            }
            id = parent;
        }
        None
    }

    pub(crate) fn subtree_nodes(&self, layer_id: CrdtId) -> HashSet<CrdtId> {
        let mut set = HashSet::new();
        set.insert(layer_id);
        for &node_id in self.nodes.keys().chain(self.parent_of.keys()) {
            if self.owning_layer(node_id) == Some(layer_id) {
                set.insert(node_id);
            }
        }
        set
    }

    pub(crate) fn is_visible(&self, node_id: CrdtId) -> bool {
        self.nodes.get(&node_id).is_none_or(|n| n.visible.value)
    }

    pub(crate) fn layer_name(&self, node_id: CrdtId) -> &str {
        self.nodes
            .get(&node_id)
            .map_or("", |n| n.label.value.as_str())
    }

    pub(crate) fn layers_by_names(&self, names: &[String]) -> HashSet<CrdtId> {
        self.top_layers
            .iter()
            .filter_map(|&(node_id, _)| {
                let name = self.layer_name(node_id);
                names.iter().any(|wanted| wanted == name).then_some(node_id)
            })
            .collect()
    }
}

/// Lists all top-level layers in CRDT order with their names, visibility, and stroke counts.
pub fn list_layers(scene: &Scene) -> Vec<LayerInfo> {
    let idx = SceneIndex::analyze(scene);
    let mut line_counts: HashMap<CrdtId, usize> = HashMap::new();
    let mut hl_counts: HashMap<CrdtId, usize> = HashMap::new();

    for item in scene.line_items() {
        if item.item.deleted_length != 0 {
            continue;
        }
        let Some(line) = &item.item.value else {
            continue;
        };
        if let Some(layer_id) = idx.owning_layer(item.parent_id) {
            if line.tool.is_highlighter() {
                *hl_counts.entry(layer_id).or_insert(0) += 1;
            } else {
                *line_counts.entry(layer_id).or_insert(0) += 1;
            }
        }
    }

    idx.top_layers
        .iter()
        .map(|&(node_id, group_item_id)| LayerInfo {
            node_id,
            group_item_id,
            name: idx.layer_name(node_id).to_owned(),
            visible: idx.is_visible(node_id),
            line_count: line_counts.get(&node_id).copied().unwrap_or(0),
            highlighter_count: hl_counts.get(&node_id).copied().unwrap_or(0),
        })
        .collect()
}

/// Finds the first layer with the given name.
pub fn find_layer_by_name(scene: &Scene, name: &str) -> Option<LayerInfo> {
    list_layers(scene).into_iter().find(|l| l.name == name)
}

/// Finds a layer by its `Group::node_id`.
pub fn find_layer_by_id(scene: &Scene, node_id: CrdtId) -> Option<LayerInfo> {
    list_layers(scene)
        .into_iter()
        .find(|l| l.node_id == node_id)
}

/// Returns all active `LineItem`s belonging to `node_id` (including nested subgroups)
/// in CRDT sequence order.
pub fn layer_line_items(scene: &Scene, node_id: CrdtId) -> Vec<&LineItem> {
    let idx = SceneIndex::analyze(scene);
    if !idx.top_layer_set.contains(&node_id) {
        return Vec::new();
    }
    let subtree = idx.subtree_nodes(node_id);
    let mut items: Vec<&LineItem> = scene
        .line_items()
        .filter(|item| {
            item.item.deleted_length == 0
                && item.item.value.is_some()
                && subtree.contains(&item.parent_id)
        })
        .collect();
    let crdt: Vec<(CrdtId, CrdtId, CrdtId)> = items
        .iter()
        .map(|item| (item.item.item_id, item.item.left_id, item.item.right_id))
        .collect();
    let order = order_crdt_items(&crdt);
    let mut ordered = Vec::with_capacity(items.len());
    // Reorder by index without cloning LineItems.
    let mut slots: Vec<Option<&LineItem>> = items.drain(..).map(Some).collect();
    for pos in order {
        if let Some(item) = slots[pos].take() {
            ordered.push(item);
        }
    }
    ordered
}

/// Extracts a single layer (by name) into a standalone, valid v6 [`Scene`],
/// preserving preamble metadata, valid CRDT structure, and unknown blocks.
pub fn extract_layer_by_name(scene: &Scene, name: &str) -> Option<Scene> {
    let layer = find_layer_by_name(scene, name)?;
    extract_layer_by_id(scene, layer.node_id)
}

/// Extracts a single layer (by `Group::node_id`) into a standalone, valid v6 [`Scene`],
/// preserving preamble metadata, valid CRDT structure, and unknown blocks.
pub fn extract_layer_by_id(scene: &Scene, node_id: CrdtId) -> Option<Scene> {
    let idx = SceneIndex::analyze(scene);
    if !idx.top_layer_set.contains(&node_id) {
        return None;
    }
    let subtree = idx.subtree_nodes(node_id);
    let mut blocks = Vec::new();

    for block in &scene.blocks {
        match &block.data {
            BlockData::Authors(_)
            | BlockData::Migration(_)
            | BlockData::Page(_)
            | BlockData::Unknown { .. } => {
                blocks.push(block.clone());
            }
            BlockData::SceneInfo(info) => {
                let mut cloned = block.clone();
                if let BlockData::SceneInfo(ref mut target) = cloned.data {
                    target.current_layer.value = node_id;
                    let _ = info;
                }
                blocks.push(cloned);
            }
            BlockData::Tree(tree) if subtree.contains(&tree.tree_id) => {
                blocks.push(block.clone());
            }
            BlockData::Node(group)
                if group.node_id == ROOT_NODE_ID || subtree.contains(&group.node_id) =>
            {
                blocks.push(block.clone());
            }
            BlockData::Group(group_item) => {
                if group_item.parent_id == ROOT_NODE_ID
                    && group_item.item.deleted_length == 0
                    && group_item.item.value == Some(node_id)
                {
                    let mut cloned = block.clone();
                    if let BlockData::Group(ref mut target) = cloned.data {
                        target.item.left_id = END_MARKER;
                        target.item.right_id = END_MARKER;
                    }
                    blocks.push(cloned);
                } else if subtree.contains(&group_item.parent_id) {
                    blocks.push(block.clone());
                }
            }
            BlockData::Line(line_item) if subtree.contains(&line_item.parent_id) => {
                blocks.push(block.clone());
            }
            _ => {}
        }
    }

    Some(Scene { blocks })
}

/// Removes the named layer from `scene`, relinking sibling layer `GroupItem` CRDT
/// neighbors and preserving all other layers and unknown blocks.
pub fn remove_layer_by_name(scene: &Scene, name: &str) -> Option<Scene> {
    let layer = find_layer_by_name(scene, name)?;
    remove_layer_by_id(scene, layer.node_id)
}

/// Removes the layer with `node_id` from `scene`, relinking sibling layer `GroupItem`
/// CRDT neighbors and preserving all other layers and unknown blocks.
pub fn remove_layer_by_id(scene: &Scene, node_id: CrdtId) -> Option<Scene> {
    let idx = SceneIndex::analyze(scene);
    let pos = idx.top_layers.iter().position(|&(id, _)| id == node_id)?;
    let removed_group_item_id = idx.top_layers[pos].1;
    let prev_group_item_id = idx.top_layers[..pos]
        .iter()
        .rev()
        .find_map(|&(_, gid)| gid)
        .unwrap_or(END_MARKER);
    let next_group_item_id = idx.top_layers[pos + 1..]
        .iter()
        .find_map(|&(_, gid)| gid)
        .unwrap_or(END_MARKER);
    let fallback_current_layer = idx
        .top_layers
        .iter()
        .find(|&&(id, _)| id != node_id)
        .map_or(ROOT_NODE_ID, |&(id, _)| id);
    let subtree = idx.subtree_nodes(node_id);

    let mut blocks = Vec::with_capacity(scene.blocks.len());
    for block in &scene.blocks {
        match &block.data {
            BlockData::Tree(tree) if subtree.contains(&tree.tree_id) => continue,
            BlockData::Node(group) if subtree.contains(&group.node_id) => continue,
            BlockData::Group(group_item)
                if (group_item.parent_id == ROOT_NODE_ID
                    && group_item.item.value == Some(node_id))
                    || subtree.contains(&group_item.parent_id) =>
            {
                continue;
            }
            BlockData::Line(line_item) if subtree.contains(&line_item.parent_id) => continue,
            BlockData::Group(group_item)
                if group_item.parent_id == ROOT_NODE_ID
                    && removed_group_item_id.is_some_and(|removed| {
                        group_item.item.left_id == removed || group_item.item.right_id == removed
                    }) =>
            {
                let mut cloned = block.clone();
                if let BlockData::Group(ref mut target) = cloned.data {
                    if Some(target.item.left_id) == removed_group_item_id {
                        target.item.left_id = prev_group_item_id;
                    }
                    if Some(target.item.right_id) == removed_group_item_id {
                        target.item.right_id = next_group_item_id;
                    }
                }
                blocks.push(cloned);
            }
            BlockData::SceneInfo(info) if info.current_layer.value == node_id => {
                let mut cloned = block.clone();
                if let BlockData::SceneInfo(ref mut target) = cloned.data {
                    target.current_layer.value = fallback_current_layer;
                }
                blocks.push(cloned);
            }
            _ => blocks.push(block.clone()),
        }
    }

    Some(Scene { blocks })
}

struct IdAllocator {
    author_id: u8,
    next_seq: u64,
}

impl IdAllocator {
    fn from_scene(scene: &Scene) -> Self {
        let author_id = scene
            .blocks
            .iter()
            .find_map(|b| match &b.data {
                BlockData::Authors(authors) => authors
                    .first()
                    .and_then(|a| u8::try_from(a.id).ok())
                    .filter(|&id| id != 0),
                _ => None,
            })
            .unwrap_or(1);

        let mut max_seq: u64 = if author_id == 0 { 10 } else { 1 };
        let mut observe = |id: CrdtId| {
            if id.part1 == author_id && id.part2 > max_seq {
                max_seq = id.part2;
            }
        };

        for block in &scene.blocks {
            match &block.data {
                BlockData::Migration(m) => observe(m.migration_id),
                BlockData::Tree(t) => {
                    observe(t.tree_id);
                    observe(t.node_id);
                    observe(t.parent_id);
                }
                BlockData::Node(g) => {
                    observe(g.node_id);
                    observe(g.label.timestamp);
                    observe(g.visible.timestamp);
                    if let Some(a) = &g.anchor_id {
                        observe(a.timestamp);
                        observe(a.value);
                    }
                    if let Some(a) = &g.anchor_type {
                        observe(a.timestamp);
                    }
                    if let Some(a) = &g.anchor_threshold {
                        observe(a.timestamp);
                    }
                    if let Some(a) = &g.anchor_origin_x {
                        observe(a.timestamp);
                    }
                }
                BlockData::Group(g) => {
                    observe(g.parent_id);
                    observe(g.item.item_id);
                    observe(g.item.left_id);
                    observe(g.item.right_id);
                    if let Some(v) = g.item.value {
                        observe(v);
                    }
                }
                BlockData::Line(l) => {
                    observe(l.parent_id);
                    observe(l.item.item_id);
                    observe(l.item.left_id);
                    observe(l.item.right_id);
                    if let Some(line) = &l.item.value {
                        observe(line.timestamp);
                        if let Some(m) = line.move_id {
                            observe(m);
                        }
                    }
                }
                BlockData::SceneInfo(s) => {
                    observe(s.current_layer.timestamp);
                    observe(s.current_layer.value);
                    observe(s.background_visible.timestamp);
                    observe(s.root_document_visible.timestamp);
                }
                BlockData::Authors(_) | BlockData::Page(_) | BlockData::Unknown { .. } => {}
            }
        }

        Self {
            author_id,
            next_seq: max_seq.saturating_add(1),
        }
    }

    fn next(&mut self) -> CrdtId {
        let id = CrdtId::new(self.author_id, self.next_seq);
        self.next_seq = self.next_seq.saturating_add(1);
        id
    }
}

fn unknown_block_eq(a: &Block, b: &Block) -> bool {
    a.info.unknown == b.info.unknown
        && a.info.min_version == b.info.min_version
        && a.info.current_version == b.info.current_version
        && a.data == b.data
        && a.extra_data == b.extra_data
}

fn append_unique_unknown_blocks(dest: &mut Vec<Block>, source: &Scene) {
    for block in &source.blocks {
        if matches!(block.data, BlockData::Unknown { .. })
            && !dest
                .iter()
                .any(|existing| unknown_block_eq(existing, block))
        {
            dest.push(block.clone());
        }
    }
}

fn collect_remapped_layer_contents(
    source: &Scene,
    source_idx: &SceneIndex,
    source_layer_id: CrdtId,
    target_layer_id: CrdtId,
    alloc: &mut IdAllocator,
) -> (Block, Vec<Block>, Vec<Block>, Vec<Block>) {
    let source_subtree = source_idx.subtree_nodes(source_layer_id);
    let mut node_remap: HashMap<CrdtId, CrdtId> = HashMap::new();
    node_remap.insert(source_layer_id, target_layer_id);

    // Map any nested subgroup nodes to fresh unique CRDT IDs.
    let mut subgroup_ids: Vec<CrdtId> = Vec::new();
    for block in &source.blocks {
        if let BlockData::Node(group) = &block.data
            && group.node_id != source_layer_id
            && source_subtree.contains(&group.node_id)
            && !node_remap.contains_key(&group.node_id)
        {
            node_remap.insert(group.node_id, alloc.next());
            subgroup_ids.push(group.node_id);
        }
    }

    // Build updated target layer Node block from resolved source metadata.
    let source_label = source_idx
        .nodes
        .get(&source_layer_id)
        .map(|n| n.label.clone())
        .unwrap_or_default();
    let source_visible = source_idx
        .nodes
        .get(&source_layer_id)
        .map(|n| n.visible.clone())
        .unwrap_or(LwwValue {
            value: true,
            ..LwwValue::default()
        });

    let layer_node_block = block_with_versions(
        1,
        2,
        BlockData::Node(Box::new(Group {
            node_id: target_layer_id,
            label: LwwValue {
                timestamp: alloc.next(),
                value_is_ascii: source_label.value.is_ascii(),
                ..source_label
            },
            visible: LwwValue {
                timestamp: alloc.next(),
                ..source_visible
            },
            ..Group::default()
        })),
    );

    // Build subgroup SceneTree, Node, and GroupItem blocks.
    let mut subgroup_trees = Vec::new();
    let mut subgroup_nodes = Vec::new();
    let mut subgroup_group_items = Vec::new();

    for &old_sub_id in &subgroup_ids {
        let new_sub_id = node_remap[&old_sub_id];
        let old_parent = source_idx
            .parent_of
            .get(&old_sub_id)
            .copied()
            .unwrap_or(source_layer_id);
        let new_parent = node_remap
            .get(&old_parent)
            .copied()
            .unwrap_or(target_layer_id);

        subgroup_trees.push(block_with_versions(
            1,
            1,
            BlockData::Tree(SceneTree {
                tree_id: new_sub_id,
                node_id: END_MARKER,
                is_update: true,
                parent_id: new_parent,
                parent_extra_data: Vec::new(),
            }),
        ));

        if let Some(orig) = source_idx.nodes.get(&old_sub_id) {
            subgroup_nodes.push(block_with_versions(
                1,
                2,
                BlockData::Node(Box::new(Group {
                    node_id: new_sub_id,
                    label: LwwValue {
                        timestamp: alloc.next(),
                        ..orig.label.clone()
                    },
                    visible: LwwValue {
                        timestamp: alloc.next(),
                        ..orig.visible.clone()
                    },
                    ..Group::default()
                })),
            ));
        }

        subgroup_group_items.push((new_parent, new_sub_id));
    }

    // Group subgroup GroupItems per parent and link left_id/right_id cleanly.
    let mut last_group_by_parent: HashMap<CrdtId, CrdtId> = HashMap::new();
    let mut group_blocks = Vec::with_capacity(subgroup_group_items.len());
    for (new_parent, new_sub_id) in subgroup_group_items {
        let left_id = last_group_by_parent
            .get(&new_parent)
            .copied()
            .unwrap_or(END_MARKER);
        let item_id = alloc.next();
        group_blocks.push(block_with_versions(
            1,
            1,
            BlockData::Group(GroupItem {
                parent_id: new_parent,
                item: Item {
                    item_id,
                    left_id,
                    right_id: END_MARKER,
                    deleted_length: 0,
                    value: Some(new_sub_id),
                },
                extra_value_data: Vec::new(),
            }),
        ));
        last_group_by_parent.insert(new_parent, item_id);
    }

    // Gather active line blocks in the source subtree, grouped by parent and ordered via CRDT.
    let mut by_parent: HashMap<CrdtId, Vec<&Block>> = HashMap::new();
    let mut parent_order: Vec<CrdtId> = Vec::new();
    for block in &source.blocks {
        if let BlockData::Line(line_item) = &block.data
            && line_item.item.deleted_length == 0
            && line_item.item.value.is_some()
            && source_subtree.contains(&line_item.parent_id)
        {
            if !by_parent.contains_key(&line_item.parent_id) {
                parent_order.push(line_item.parent_id);
            }
            by_parent
                .entry(line_item.parent_id)
                .or_default()
                .push(block);
        }
    }

    let mut line_blocks = Vec::new();
    for old_parent in parent_order {
        let new_parent = node_remap
            .get(&old_parent)
            .copied()
            .unwrap_or(target_layer_id);
        let raw_blocks = &by_parent[&old_parent];
        let crdt: Vec<(CrdtId, CrdtId, CrdtId)> = raw_blocks
            .iter()
            .map(|b| match &b.data {
                BlockData::Line(l) => (l.item.item_id, l.item.left_id, l.item.right_id),
                _ => unreachable!(),
            })
            .collect();
        let order = order_crdt_items(&crdt);
        let mut prev_line_id = END_MARKER;
        for pos in order {
            let mut cloned = raw_blocks[pos].clone();
            if let BlockData::Line(ref mut l) = cloned.data {
                let item_id = alloc.next();
                l.parent_id = new_parent;
                l.item.item_id = item_id;
                l.item.left_id = prev_line_id;
                l.item.right_id = END_MARKER;
                l.item.deleted_length = 0;
                prev_line_id = item_id;
            }
            line_blocks.push(cloned);
        }
    }

    let mut structural = subgroup_trees;
    structural.extend(subgroup_nodes);
    (layer_node_block, structural, group_blocks, line_blocks)
}

fn replace_layer_inner(
    base: &Scene,
    target_layer_id: CrdtId,
    source: &Scene,
    source_layer_id: CrdtId,
) -> Option<Scene> {
    let base_idx = SceneIndex::analyze(base);
    if !base_idx.top_layer_set.contains(&target_layer_id) {
        return None;
    }
    let source_idx = SceneIndex::analyze(source);
    if !source_idx.top_layer_set.contains(&source_layer_id) {
        return None;
    }

    let target_subtree = base_idx.subtree_nodes(target_layer_id);
    let mut alloc = IdAllocator::from_scene(base);
    let (layer_node_block, subgroup_structural, subgroup_groups, new_lines) =
        collect_remapped_layer_contents(
            source,
            &source_idx,
            source_layer_id,
            target_layer_id,
            &mut alloc,
        );

    let mut out_blocks = Vec::with_capacity(base.blocks.len() + new_lines.len());
    let mut inserted_node = false;

    for block in &base.blocks {
        match &block.data {
            BlockData::Tree(tree)
                if tree.tree_id != target_layer_id && target_subtree.contains(&tree.tree_id) =>
            {
                continue;
            }
            BlockData::Node(group) if group.node_id == target_layer_id => {
                if !inserted_node {
                    out_blocks.push(layer_node_block.clone());
                    out_blocks.extend(subgroup_structural.iter().cloned());
                    inserted_node = true;
                }
            }
            BlockData::Node(group) if target_subtree.contains(&group.node_id) => continue,
            BlockData::Group(group_item) if target_subtree.contains(&group_item.parent_id) => {
                continue;
            }
            BlockData::Line(line_item) if target_subtree.contains(&line_item.parent_id) => {
                continue;
            }
            _ => out_blocks.push(block.clone()),
        }
    }

    if !inserted_node {
        out_blocks.push(layer_node_block);
        out_blocks.extend(subgroup_structural);
    }
    out_blocks.extend(subgroup_groups);
    out_blocks.extend(new_lines);
    append_unique_unknown_blocks(&mut out_blocks, source);

    Some(Scene { blocks: out_blocks })
}

fn append_layer_inner(base: &Scene, source: &Scene, source_layer_id: CrdtId) -> Option<Scene> {
    let source_idx = SceneIndex::analyze(source);
    if !source_idx.top_layer_set.contains(&source_layer_id) {
        return None;
    }
    let base_idx = SceneIndex::analyze(base);
    let mut alloc = IdAllocator::from_scene(base);

    let mut out_blocks = base.blocks.clone();

    // Ensure minimal v6 header/root structure if merging into an empty or partial scene.
    let has_authors = out_blocks
        .iter()
        .any(|b| matches!(b.data, BlockData::Authors(_)));
    let has_migration = out_blocks
        .iter()
        .any(|b| matches!(b.data, BlockData::Migration(_)));
    let has_root_node = out_blocks
        .iter()
        .any(|b| matches!(&b.data, BlockData::Node(g) if g.node_id == ROOT_NODE_ID));

    let mut prefix = Vec::new();
    if !has_authors {
        let authors = source
            .blocks
            .iter()
            .find(|b| matches!(b.data, BlockData::Authors(_)))
            .cloned()
            .unwrap_or_else(|| {
                block_with_versions(
                    1,
                    1,
                    BlockData::Authors(vec![Author {
                        id: u16::from(alloc.author_id),
                        uuid: DEFAULT_AUTHOR_UUID.to_vec(),
                        extra_data: Vec::new(),
                    }]),
                )
            });
        prefix.push(authors);
    }
    if !has_migration {
        let migration = source
            .blocks
            .iter()
            .find(|b| matches!(b.data, BlockData::Migration(_)))
            .cloned()
            .unwrap_or_else(|| {
                block_with_versions(
                    1,
                    1,
                    BlockData::Migration(MigrationInfo {
                        migration_id: CrdtId::new(alloc.author_id, 1),
                        is_device: true,
                        unknown: Some(false),
                    }),
                )
            });
        prefix.push(migration);
    }
    if !has_root_node {
        prefix.push(block_with_versions(
            1,
            2,
            BlockData::Node(Box::new(Group {
                node_id: ROOT_NODE_ID,
                label: LwwValue::default(),
                visible: LwwValue {
                    timestamp: END_MARKER,
                    value: true,
                    ..LwwValue::default()
                },
                ..Group::default()
            })),
        ));
    }
    if !prefix.is_empty() {
        prefix.extend(out_blocks);
        out_blocks = prefix;
    }

    let new_layer_id = alloc.next();
    let new_group_item_id = alloc.next();
    let last_group_item_id = base_idx
        .top_layers
        .iter()
        .rev()
        .find_map(|&(_, gid)| gid)
        .unwrap_or(END_MARKER);

    let (layer_node_block, subgroup_structural, subgroup_groups, new_lines) =
        collect_remapped_layer_contents(
            source,
            &source_idx,
            source_layer_id,
            new_layer_id,
            &mut alloc,
        );

    out_blocks.push(block_with_versions(
        1,
        1,
        BlockData::Tree(SceneTree {
            tree_id: new_layer_id,
            node_id: END_MARKER,
            is_update: true,
            parent_id: ROOT_NODE_ID,
            parent_extra_data: Vec::new(),
        }),
    ));
    out_blocks.push(layer_node_block);
    out_blocks.extend(subgroup_structural);
    out_blocks.push(block_with_versions(
        1,
        1,
        BlockData::Group(GroupItem {
            parent_id: ROOT_NODE_ID,
            item: Item {
                item_id: new_group_item_id,
                left_id: last_group_item_id,
                right_id: END_MARKER,
                deleted_length: 0,
                value: Some(new_layer_id),
            },
            extra_value_data: Vec::new(),
        }),
    ));
    out_blocks.extend(subgroup_groups);
    out_blocks.extend(new_lines);
    append_unique_unknown_blocks(&mut out_blocks, source);

    Some(Scene { blocks: out_blocks })
}

/// Replaces the layer named `target_name` in `base` in place using the matching layer
/// from `replacement` (or the sole layer in `replacement` when it contains only one layer).
///
/// Preserves non-target layers, their CRDT ordering, and unknown blocks while assigning
/// non-colliding monotonic CRDT IDs to the replaced layer's strokes.
pub fn replace_layer_by_name(
    base: &Scene,
    target_name: &str,
    replacement: &Scene,
) -> Option<Scene> {
    let target = find_layer_by_name(base, target_name)?;
    let source_layer = find_layer_by_name(replacement, target_name).or_else(|| {
        let layers = list_layers(replacement);
        (layers.len() == 1).then(|| layers.into_iter().next().expect("checked len"))
    })?;
    replace_layer_inner(base, target.node_id, replacement, source_layer.node_id)
}

/// Replaces the layer `target_node_id` in `base` in place using `source_node_id` from
/// `replacement` (defaulting to a matching `target_node_id` or the sole layer in `replacement`).
pub fn replace_layer_by_id(
    base: &Scene,
    target_node_id: CrdtId,
    replacement: &Scene,
    source_node_id: Option<CrdtId>,
) -> Option<Scene> {
    let resolved_source = match source_node_id {
        Some(id) => id,
        None => {
            find_layer_by_id(replacement, target_node_id)
                .or_else(|| {
                    let layers = list_layers(replacement);
                    (layers.len() == 1).then(|| layers.into_iter().next().expect("checked len"))
                })?
                .node_id
        }
    };
    replace_layer_inner(base, target_node_id, replacement, resolved_source)
}

/// Merges the layer named `layer_name` from `source` into `base`: replaces the layer in
/// place if `base` already has a layer with that name, or appends it to the end of `base`'s
/// layer sequence otherwise.
///
/// ```
/// use rmscene::{Line, PenColor, PenTool, Point, SceneBuilder};
///
/// let stroke = Line {
///     tool: PenTool::FINELINER,
///     color: PenColor::BLACK,
///     points: vec![Point { x: 0.0, y: 0.0, ..Point::default() }],
///     ..Line::default()
/// };
/// let base = SceneBuilder::new()
///     .with_layer("Base", |l| { l.line(stroke.clone()); })
///     .build();
/// let patch = SceneBuilder::new()
///     .with_layer("Overlay", |l| { l.line(stroke); })
///     .build();
/// let merged = base.merge_layer(&patch, "Overlay").unwrap();
/// assert_eq!(merged.layers().len(), 2);
/// ```
pub fn merge_layer(base: &Scene, source: &Scene, layer_name: &str) -> Option<Scene> {
    let source_layer = find_layer_by_name(source, layer_name)?;
    if let Some(existing) = find_layer_by_name(base, layer_name) {
        replace_layer_inner(base, existing.node_id, source, source_layer.node_id)
    } else {
        append_layer_inner(base, source, source_layer.node_id)
    }
}

/// Merges every layer from `overlay` into `base` in order: matching-name layers replace
/// in place while new layers are appended, preserving untouched layers and unknown blocks.
pub fn merge_scene(base: &Scene, overlay: &Scene) -> Scene {
    let mut current = base.clone();
    for layer in list_layers(overlay) {
        if let Some(existing) = find_layer_by_name(&current, &layer.name) {
            if let Some(updated) =
                replace_layer_inner(&current, existing.node_id, overlay, layer.node_id)
            {
                current = updated;
            }
        } else if let Some(updated) = append_layer_inner(&current, overlay, layer.node_id) {
            current = updated;
        }
    }
    append_unique_unknown_blocks(&mut current.blocks, overlay);
    current
}
