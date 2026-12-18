use crate::*;

/// Default deterministic 16-byte author UUID used by [`SceneBuilder::new`].
pub const DEFAULT_AUTHOR_UUID: [u8; 16] = [
    0x72, 0x6d, 0x73, 0x63, 0x65, 0x6e, 0x65, 0x00, 0x40, 0x00, 0x80, 0x00, 0x00, 0x00, 0x00, 0x01,
];

pub(crate) fn block_with_versions(min_version: u8, current_version: u8, data: BlockData) -> Block {
    Block {
        info: BlockInfo {
            offset: 0,
            size: 0,
            unknown: 0,
            min_version,
            current_version,
        },
        data,
        extra_data: Vec::new(),
    }
}

struct StrokeDraft {
    item_id: CrdtId,
    line: Line,
    extra_value_data: Vec<u8>,
}

struct LayerDraft {
    node_id: CrdtId,
    label_timestamp: CrdtId,
    visible_timestamp: CrdtId,
    group_item_id: CrdtId,
    name: String,
    visible: bool,
    strokes: Vec<StrokeDraft>,
}

/// High-level builder for constructing valid reMarkable version 6 [`Scene`] values.
///
/// Emits `Authors`, `Migration`, `Page`, `SceneInfo`, `SceneTree`, root and layer
/// `Node` blocks, root `GroupItem` ordering blocks, and per-layer `LineItem` blocks
/// with monotonically allocated CRDT IDs linked via `left_id`/`right_id`.
///
/// ```
/// use rmscene::{Line, PenColor, PenTool, Point, SceneBuilder};
///
/// let stroke = Line {
///     tool: PenTool::FINELINER,
///     color: PenColor::BLUE,
///     thickness_scale: 1.5,
///     points: vec![
///         Point { x: 10.0, y: 20.0, width: 8, pressure: 200, ..Point::default() },
///         Point { x: 80.0, y: 60.0, width: 8, pressure: 200, ..Point::default() },
///     ],
///     ..Line::default()
/// };
/// let scene = SceneBuilder::new()
///     .with_layer("Layer 1", |layer| {
///         layer.visible(true).line(stroke);
///     })
///     .build();
/// let bytes = scene.to_bytes().unwrap();
/// let parsed = rmscene::parse(&bytes).unwrap();
/// assert_eq!(parsed.layers().len(), 1);
/// assert_eq!(parsed.layers()[0].name, "Layer 1");
/// assert_eq!(parsed.lines().count(), 1);
/// ```
pub struct SceneBuilder {
    author_id: u8,
    author_uuid: Vec<u8>,
    extra_authors: Vec<Author>,
    migration_id: CrdtId,
    next_seq: u64,
    is_device: bool,
    page_info: PageInfo,
    background_visible: bool,
    root_document_visible: bool,
    active_layer: Option<CrdtId>,
    layers: Vec<LayerDraft>,
    extra_blocks: Vec<Block>,
}

impl Default for SceneBuilder {
    fn default() -> Self {
        Self::new()
    }
}

impl SceneBuilder {
    /// Creates a new deterministic scene builder with author ID `1` and [`DEFAULT_AUTHOR_UUID`].
    pub fn new() -> Self {
        Self::with_author(1, DEFAULT_AUTHOR_UUID)
    }

    /// Creates a new scene builder using the given primary author ID and UUID bytes.
    ///
    /// When `author_id == 0`, allocated CRDT sequences start at `11` (with `migration_id`
    /// at `(0, 10)`) so they never collide with [`END_MARKER`] `(0, 0)` or
    /// [`ROOT_NODE_ID`] `(0, 1)`.
    pub fn with_author(author_id: u8, uuid: impl Into<Vec<u8>>) -> Self {
        let (migration_seq, start_seq) = if author_id == 0 { (10, 11) } else { (1, 2) };
        Self {
            author_id,
            author_uuid: uuid.into(),
            extra_authors: Vec::new(),
            migration_id: CrdtId::new(author_id, migration_seq),
            next_seq: start_seq,
            is_device: true,
            page_info: PageInfo {
                loads_count: 1,
                merges_count: 0,
                text_chars_count: 0,
                text_lines_count: 0,
                type_folio_use_count: Some(0),
            },
            background_visible: true,
            root_document_visible: true,
            active_layer: None,
            layers: Vec::new(),
            extra_blocks: Vec::new(),
        }
    }

    /// Replaces the primary author's UUID bytes.
    pub fn author_uuid(mut self, uuid: impl Into<Vec<u8>>) -> Self {
        self.author_uuid = uuid.into();
        self
    }

    /// Adds an additional author entry to the emitted `Authors` block.
    pub fn extra_author(mut self, id: u16, uuid: impl Into<Vec<u8>>) -> Self {
        self.extra_authors.push(Author {
            id,
            uuid: uuid.into(),
            extra_data: Vec::new(),
        });
        self
    }

    /// Sets `MigrationInfo::is_device` (defaults to `true`).
    pub fn is_device(mut self, is_device: bool) -> Self {
        self.is_device = is_device;
        self
    }

    /// Overrides the emitted `PageInfo` block values.
    pub fn page_info(mut self, page_info: PageInfo) -> Self {
        self.page_info = page_info;
        self
    }

    /// Sets `SceneInfo::background_visible` (defaults to `true`).
    pub fn background_visible(mut self, visible: bool) -> Self {
        self.background_visible = visible;
        self
    }

    /// Sets `SceneInfo::root_document_visible` (defaults to `true`).
    pub fn root_document_visible(mut self, visible: bool) -> Self {
        self.root_document_visible = visible;
        self
    }

    /// Sets `SceneInfo::current_layer` explicitly. Defaults to the first added layer
    /// (or [`ROOT_NODE_ID`] when the scene has no layers).
    pub fn active_layer(mut self, node_id: CrdtId) -> Self {
        self.active_layer = Some(node_id);
        self
    }

    /// Appends an additional raw or unknown block to the built scene.
    pub fn extra_block(mut self, block: Block) -> Self {
        self.extra_blocks.push(block);
        self
    }

    /// Allocates and returns the next monotonic CRDT identifier for this scene's author.
    pub fn next_id(&mut self) -> CrdtId {
        let id = CrdtId::new(self.author_id, self.next_seq);
        self.next_seq += 1;
        id
    }

    /// Adds a new named visible layer and returns a [`LayerBuilder`] bound to it.
    pub fn add_layer(&mut self, name: impl Into<String>) -> LayerBuilder<'_> {
        let node_id = self.next_id();
        let label_timestamp = self.next_id();
        let visible_timestamp = self.next_id();
        let group_item_id = self.next_id();
        self.layers.push(LayerDraft {
            node_id,
            label_timestamp,
            visible_timestamp,
            group_item_id,
            name: name.into(),
            visible: true,
            strokes: Vec::new(),
        });
        let index = self.layers.len() - 1;
        LayerBuilder {
            builder: self,
            index,
        }
    }

    /// Adds a named layer and configures it via a closure in fluent builder style.
    pub fn with_layer(
        mut self,
        name: impl Into<String>,
        configure: impl FnOnce(&mut LayerBuilder<'_>),
    ) -> Self {
        let mut layer = self.add_layer(name);
        configure(&mut layer);
        self
    }

    /// Builds a valid v6 [`Scene`] containing all metadata, root/layer nodes,
    /// CRDT-linked group and line items, and any extra blocks.
    pub fn build(mut self) -> Scene {
        let current_layer_id = self
            .active_layer
            .or_else(|| self.layers.first().map(|l| l.node_id))
            .unwrap_or(ROOT_NODE_ID);
        let current_layer_ts = self.next_id();

        let mut authors = Vec::with_capacity(1 + self.extra_authors.len());
        authors.push(Author {
            id: u16::from(self.author_id),
            uuid: self.author_uuid,
            extra_data: Vec::new(),
        });
        authors.extend(self.extra_authors);

        let mut blocks = vec![
            block_with_versions(1, 1, BlockData::Authors(authors)),
            block_with_versions(
                1,
                1,
                BlockData::Migration(MigrationInfo {
                    migration_id: self.migration_id,
                    is_device: self.is_device,
                    unknown: Some(false),
                }),
            ),
            block_with_versions(0, 1, BlockData::Page(self.page_info)),
            block_with_versions(
                0,
                1,
                BlockData::SceneInfo(SceneInfo {
                    current_layer: LwwValue {
                        timestamp: current_layer_ts,
                        value: current_layer_id,
                        ..LwwValue::default()
                    },
                    background_visible: LwwValue {
                        timestamp: END_MARKER,
                        value: self.background_visible,
                        ..LwwValue::default()
                    },
                    root_document_visible: LwwValue {
                        timestamp: END_MARKER,
                        value: self.root_document_visible,
                        ..LwwValue::default()
                    },
                }),
            ),
        ];

        for layer in &self.layers {
            blocks.push(block_with_versions(
                1,
                1,
                BlockData::Tree(SceneTree {
                    tree_id: layer.node_id,
                    node_id: END_MARKER,
                    is_update: true,
                    parent_id: ROOT_NODE_ID,
                    parent_extra_data: Vec::new(),
                }),
            ));
        }

        blocks.push(block_with_versions(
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

        for layer in &self.layers {
            blocks.push(block_with_versions(
                1,
                2,
                BlockData::Node(Box::new(Group {
                    node_id: layer.node_id,
                    label: LwwValue {
                        timestamp: layer.label_timestamp,
                        value_is_ascii: layer.name.is_ascii(),
                        value: layer.name.clone(),
                        ..LwwValue::default()
                    },
                    visible: LwwValue {
                        timestamp: layer.visible_timestamp,
                        value: layer.visible,
                        ..LwwValue::default()
                    },
                    ..Group::default()
                })),
            ));
        }

        let mut prev_group_item_id = END_MARKER;
        for layer in &self.layers {
            blocks.push(block_with_versions(
                1,
                1,
                BlockData::Group(GroupItem {
                    parent_id: ROOT_NODE_ID,
                    item: Item {
                        item_id: layer.group_item_id,
                        left_id: prev_group_item_id,
                        right_id: END_MARKER,
                        deleted_length: 0,
                        value: Some(layer.node_id),
                    },
                    extra_value_data: Vec::new(),
                }),
            ));
            prev_group_item_id = layer.group_item_id;
        }

        for layer in self.layers {
            let mut prev_line_item_id = END_MARKER;
            for stroke in layer.strokes {
                blocks.push(block_with_versions(
                    2,
                    2,
                    BlockData::Line(LineItem {
                        parent_id: layer.node_id,
                        item: Item {
                            item_id: stroke.item_id,
                            left_id: prev_line_item_id,
                            right_id: END_MARKER,
                            deleted_length: 0,
                            value: Some(stroke.line),
                        },
                        extra_value_data: stroke.extra_value_data,
                    }),
                ));
                prev_line_item_id = stroke.item_id;
            }
        }

        blocks.extend(self.extra_blocks);
        Scene { blocks }
    }
}

/// Builder handle for configuring a single layer and appending strokes to it.
pub struct LayerBuilder<'a> {
    builder: &'a mut SceneBuilder,
    index: usize,
}

impl LayerBuilder<'_> {
    /// Returns this layer's allocated `Group::node_id`.
    pub fn node_id(&self) -> CrdtId {
        self.builder.layers[self.index].node_id
    }

    /// Returns this layer's allocated `GroupItem` identifier under the root group.
    pub fn group_item_id(&self) -> CrdtId {
        self.builder.layers[self.index].group_item_id
    }

    /// Updates the layer name.
    pub fn label(&mut self, name: impl Into<String>) -> &mut Self {
        self.builder.layers[self.index].name = name.into();
        self
    }

    /// Sets whether the layer is visible (defaults to `true`).
    pub fn visible(&mut self, visible: bool) -> &mut Self {
        self.builder.layers[self.index].visible = visible;
        self
    }

    /// Marks this layer as `SceneInfo::current_layer`.
    pub fn active(&mut self) -> &mut Self {
        self.builder.active_layer = Some(self.node_id());
        self
    }

    /// Appends a stroke and returns its allocated CRDT item ID.
    pub fn push_line(&mut self, line: Line) -> CrdtId {
        self.push_line_with_extra(line, Vec::new())
    }

    /// Appends a stroke with explicit `LineItem::extra_value_data` and returns its CRDT item ID.
    pub fn push_line_with_extra(&mut self, line: Line, extra_value_data: Vec<u8>) -> CrdtId {
        let item_id = self.builder.next_id();
        self.builder.layers[self.index].strokes.push(StrokeDraft {
            item_id,
            line,
            extra_value_data,
        });
        item_id
    }

    /// Appends a stroke tagged with a Paper Pro RGBA extension (`[0x84, 0x01, B, G, R, A]`)
    /// and returns its CRDT item ID.
    pub fn push_line_with_rgba(&mut self, line: Line, r: u8, g: u8, b: u8, a: u8) -> CrdtId {
        self.push_line_with_extra(line, encode_highlighter_rgba(r, g, b, a).to_vec())
    }

    /// Appends a stroke tagged with a Paper Pro [`Color`] extension and returns its CRDT item ID.
    pub fn push_line_with_color(&mut self, line: Line, color: Color) -> CrdtId {
        self.push_line_with_extra(line, encode_highlighter_color(color).to_vec())
    }

    /// Appends a stroke in fluent builder style.
    pub fn line(&mut self, line: Line) -> &mut Self {
        self.push_line(line);
        self
    }

    /// Appends a stroke with raw `extra_value_data` in fluent builder style.
    pub fn line_with_extra(&mut self, line: Line, extra_value_data: Vec<u8>) -> &mut Self {
        self.push_line_with_extra(line, extra_value_data);
        self
    }

    /// Appends a stroke tagged with a Paper Pro RGBA extension in fluent builder style.
    pub fn line_with_rgba(&mut self, line: Line, r: u8, g: u8, b: u8, a: u8) -> &mut Self {
        self.push_line_with_rgba(line, r, g, b, a);
        self
    }

    /// Appends a stroke tagged with a Paper Pro [`Color`] extension in fluent builder style.
    pub fn line_with_color(&mut self, line: Line, color: Color) -> &mut Self {
        self.push_line_with_color(line, color);
        self
    }

    /// Appends all strokes from an iterator in order.
    pub fn extend_lines<I: IntoIterator<Item = Line>>(&mut self, lines: I) -> &mut Self {
        for line in lines {
            self.push_line(line);
        }
        self
    }
}
