use std::fmt;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum TagType {
    Byte1 = 1,
    Byte4 = 4,
    Byte8 = 8,
    Length4 = 12,
    Id = 15,
}

/// CRDT end-of-sequence sentinel (`CrdtId(0, 0)`).
pub const END_MARKER: CrdtId = CrdtId { part1: 0, part2: 0 };

/// Root group node identifier in reMarkable v6 scenes (`CrdtId(0, 1)`).
pub const ROOT_NODE_ID: CrdtId = CrdtId { part1: 0, part2: 1 };

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct CrdtId {
    pub part1: u8,
    pub part2: u64,
}
impl CrdtId {
    pub const ZERO: Self = END_MARKER;
    pub const ROOT: Self = ROOT_NODE_ID;

    pub const fn new(part1: u8, part2: u64) -> Self {
        Self { part1, part2 }
    }
    pub fn is_zero(self) -> bool {
        self.part1 == 0 && self.part2 == 0
    }
}
impl fmt::Display for CrdtId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "CrdtId({}, {})", self.part1, self.part2)
    }
}

/// Last-writer-wins value, retaining extensions on both the wrapper and string value.
#[derive(Clone, Debug, PartialEq)]
pub struct LwwValue<T> {
    pub timestamp: CrdtId,
    pub value: T,
    pub extra_data: Vec<u8>,
    pub value_extra_data: Vec<u8>,
    pub value_is_ascii: bool,
}
impl<T: Default> Default for LwwValue<T> {
    fn default() -> Self {
        Self {
            timestamp: CrdtId::default(),
            value: T::default(),
            extra_data: Vec::new(),
            value_extra_data: Vec::new(),
            value_is_ascii: true,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Point {
    pub x: f32,
    pub y: f32,
    pub speed: u16,
    pub direction: u8,
    pub width: u16,
    pub pressure: u8,
}

/// Open numeric palette identifier: future identifiers survive a binary round trip.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct PenColor(pub i32);
impl PenColor {
    pub const BLACK: Self = Self(0);
    pub const GRAY: Self = Self(1);
    pub const WHITE: Self = Self(2);
    pub const YELLOW: Self = Self(3);
    pub const GREEN: Self = Self(4);
    pub const PINK: Self = Self(5);
    pub const BLUE: Self = Self(6);
    pub const RED: Self = Self(7);
    pub const GRAY_OVERLAP: Self = Self(8);
    pub const HIGHLIGHT: Self = Self(9);
    pub const GREEN_2: Self = Self(10);
    pub const CYAN: Self = Self(11);
    pub const MAGENTA: Self = Self(12);
    pub const YELLOW_2: Self = Self(13);

    pub const fn new(id: i32) -> Self {
        Self(id)
    }
    pub const fn id(self) -> i32 {
        self.0
    }
    pub fn rgb(self) -> Color {
        let (r, g, b) = match self.0 {
            1 => (144, 144, 144),
            2 => (255, 255, 255),
            3 | 9 => (251, 247, 25),
            4 => (0, 255, 0),
            5 => (255, 192, 203),
            6 => (78, 105, 201),
            7 => (179, 62, 57),
            8 => (125, 125, 125),
            10 => (161, 216, 125),
            11 => (139, 208, 229),
            12 => (242, 158, 255),
            13 => (247, 232, 81),
            _ => (0, 0, 0),
        };
        Color::new(r, g, b)
    }
}
impl fmt::Display for PenColor {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let name = match self.0 {
            0 => "Black",
            1 => "Gray",
            2 => "White",
            3 => "Yellow",
            4 => "Green",
            5 => "Pink",
            6 => "Blue",
            7 => "Red",
            8 => "GrayOverlap",
            9 => "Highlight",
            10 => "Green2",
            11 => "Cyan",
            12 => "Magenta",
            13 => "Yellow2",
            _ => return write!(f, "PenColor({})", self.0),
        };
        f.write_str(name)
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct PenTool(pub i32);
impl PenTool {
    pub const PAINTBRUSH_1: Self = Self(0);
    pub const PENCIL_1: Self = Self(1);
    pub const BALLPOINT_1: Self = Self(2);
    pub const MARKER_1: Self = Self(3);
    pub const FINELINER_1: Self = Self(4);
    pub const HIGHLIGHTER_1: Self = Self(5);
    pub const ERASER: Self = Self(6);
    pub const MECHANICAL_PENCIL_1: Self = Self(7);
    pub const ERASER_AREA: Self = Self(8);
    pub const PAINTBRUSH_2: Self = Self(12);
    pub const MECHANICAL_PENCIL_2: Self = Self(13);
    pub const PENCIL_2: Self = Self(14);
    pub const BALLPOINT_2: Self = Self(15);
    pub const MARKER_2: Self = Self(16);
    pub const FINELINER_2: Self = Self(17);
    pub const HIGHLIGHTER_2: Self = Self(18);
    pub const CALLIGRAPHY: Self = Self(21);
    pub const SHADER: Self = Self(23);

    /// Canonical v2 tool aliases emitted by modern reMarkable firmware.
    pub const PAINTBRUSH: Self = Self::PAINTBRUSH_2;
    pub const MECHANICAL_PENCIL: Self = Self::MECHANICAL_PENCIL_2;
    pub const PENCIL: Self = Self::PENCIL_2;
    pub const BALLPOINT: Self = Self::BALLPOINT_2;
    pub const MARKER: Self = Self::MARKER_2;
    pub const FINELINER: Self = Self::FINELINER_2;
    pub const HIGHLIGHTER: Self = Self::HIGHLIGHTER_2;

    pub const fn new(id: i32) -> Self {
        Self(id)
    }
    pub const fn id(self) -> i32 {
        self.0
    }
    pub fn is_highlighter(self) -> bool {
        matches!(self.0, 5 | 18 | 23)
    }
}
impl fmt::Display for PenTool {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self.0 {
            0 | 12 => "Paintbrush",
            1 | 14 => "Pencil",
            2 | 15 => "Ballpoint",
            3 | 16 => "Marker",
            4 | 17 => "Fineliner",
            5 | 18 => "Highlighter",
            6 => "Eraser",
            7 | 13 => "Mechanical Pencil",
            8 => "Eraser Area",
            21 => "Calligraphy",
            23 => "Shader",
            _ => return write!(f, "PenTool({})", self.0),
        })
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Color {
    pub r: u8,
    pub g: u8,
    pub b: u8,
    pub alpha: f64,
}
impl Color {
    pub const fn new(r: u8, g: u8, b: u8) -> Self {
        Self {
            r,
            g,
            b,
            alpha: 0.0,
        }
    }
    pub const fn rgba(r: u8, g: u8, b: u8, alpha: f64) -> Self {
        Self { r, g, b, alpha }
    }
    pub fn hex(self) -> String {
        format!("#{:02x}{:02x}{:02x}", self.r, self.g, self.b)
    }
}
impl fmt::Display for Color {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "rgb({},{},{})", self.r, self.g, self.b)
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Line {
    pub color: PenColor,
    pub tool: PenTool,
    pub points: Vec<Point>,
    pub thickness_scale: f64,
    pub starting_length: f32,
    pub timestamp: CrdtId,
    pub move_id: Option<CrdtId>,
}
impl Default for Line {
    fn default() -> Self {
        Self {
            color: PenColor(0),
            tool: PenTool(4),
            points: Vec::new(),
            thickness_scale: 1.0,
            starting_length: 0.0,
            timestamp: CrdtId { part1: 0, part2: 1 },
            move_id: None,
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Item<T> {
    pub item_id: CrdtId,
    pub left_id: CrdtId,
    pub right_id: CrdtId,
    pub deleted_length: u32,
    pub value: T,
}
#[derive(Clone, Debug, Default, PartialEq)]
pub struct LineItem {
    pub parent_id: CrdtId,
    pub item: Item<Option<Line>>,
    pub extra_value_data: Vec<u8>,
}
impl LineItem {
    /// Writes or updates the Paper Pro RGBA extension on `extra_value_data`.
    pub fn set_highlighter_rgba(&mut self, r: u8, g: u8, b: u8, a: u8) {
        crate::set_highlighter_rgba(&mut self.extra_value_data, r, g, b, a);
    }
    /// Writes or updates a [`Color`] as a Paper Pro RGBA extension on `extra_value_data`.
    pub fn set_highlighter_color(&mut self, color: Color) {
        crate::set_highlighter_color(&mut self.extra_value_data, color);
    }
    /// Extracts the Paper Pro highlighter color from `extra_value_data`, or `fallback`.
    pub fn highlighter_color(&self, fallback: Color) -> Color {
        crate::extract_highlighter_color(&self.extra_value_data, fallback)
    }
}
#[derive(Clone, Debug, Default, PartialEq)]
pub struct GroupItem {
    pub parent_id: CrdtId,
    pub item: Item<Option<CrdtId>>,
    pub extra_value_data: Vec<u8>,
}
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Group {
    pub node_id: CrdtId,
    pub label: LwwValue<String>,
    pub visible: LwwValue<bool>,
    pub anchor_id: Option<LwwValue<CrdtId>>,
    pub anchor_type: Option<LwwValue<u8>>,
    pub anchor_threshold: Option<LwwValue<f32>>,
    pub anchor_origin_x: Option<LwwValue<f32>>,
}
#[derive(Clone, Debug, Default, PartialEq)]
pub struct MigrationInfo {
    pub migration_id: CrdtId,
    pub is_device: bool,
    pub unknown: Option<bool>,
}
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SceneTree {
    pub tree_id: CrdtId,
    pub node_id: CrdtId,
    pub is_update: bool,
    pub parent_id: CrdtId,
    pub parent_extra_data: Vec<u8>,
}
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Author {
    pub id: u16,
    pub uuid: Vec<u8>,
    pub extra_data: Vec<u8>,
}
#[derive(Clone, Debug, Default, PartialEq)]
pub struct PageInfo {
    pub loads_count: u32,
    pub merges_count: u32,
    pub text_chars_count: u32,
    pub text_lines_count: u32,
    pub type_folio_use_count: Option<u32>,
}
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SceneInfo {
    pub current_layer: LwwValue<CrdtId>,
    pub background_visible: LwwValue<bool>,
    pub root_document_visible: LwwValue<bool>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum BlockData {
    Migration(MigrationInfo),
    Tree(SceneTree),
    Node(Box<Group>),
    Group(GroupItem),
    Line(LineItem),
    Authors(Vec<Author>),
    Page(PageInfo),
    SceneInfo(SceneInfo),
    Unknown { block_type: u8, bytes: Vec<u8> },
}
impl BlockData {
    pub fn block_type(&self) -> u8 {
        match self {
            Self::Migration(_) => 0,
            Self::Tree(_) => 1,
            Self::Node(_) => 2,
            Self::Group(_) => 4,
            Self::Line(_) => 5,
            Self::Authors(_) => 9,
            Self::Page(_) => 10,
            Self::SceneInfo(_) => 13,
            Self::Unknown { block_type, .. } => *block_type,
        }
    }
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BlockInfo {
    pub offset: usize,
    pub size: u32,
    pub unknown: u8,
    pub min_version: u8,
    pub current_version: u8,
}
impl Default for BlockInfo {
    fn default() -> Self {
        Self {
            offset: 0,
            size: 0,
            unknown: 0,
            min_version: 1,
            current_version: 2,
        }
    }
}
#[derive(Clone, Debug, PartialEq)]
pub struct Block {
    pub info: BlockInfo,
    pub data: BlockData,
    pub extra_data: Vec<u8>,
}
impl Block {
    pub fn new(data: BlockData) -> Self {
        Self {
            info: BlockInfo::default(),
            data,
            extra_data: Vec::new(),
        }
    }
}
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Scene {
    pub blocks: Vec<Block>,
}
impl Scene {
    pub fn line_items(&self) -> impl Iterator<Item = &LineItem> {
        self.blocks.iter().filter_map(|b| {
            if let BlockData::Line(item) = &b.data {
                Some(item)
            } else {
                None
            }
        })
    }
    pub fn lines(&self) -> impl Iterator<Item = &Line> {
        self.line_items()
            .filter_map(|i| i.item.value.as_ref())
            .filter(|l| !l.tool.is_highlighter())
    }
    pub fn highlighters(&self) -> impl Iterator<Item = &Line> {
        self.line_items()
            .filter_map(|i| i.item.value.as_ref())
            .filter(|l| l.tool.is_highlighter())
    }
    pub fn to_svg(&self, options: &crate::SvgOptions) -> String {
        crate::render_to_svg(self, options)
    }
    pub fn to_svg_filtered(
        &self,
        options: &crate::SvgOptions,
        filter: &crate::LayerFilter,
    ) -> String {
        crate::render_to_svg_filtered(self, options, filter)
    }
    pub fn layers(&self) -> Vec<crate::LayerInfo> {
        crate::list_layers(self)
    }
    pub fn layer_by_name(&self, name: &str) -> Option<crate::LayerInfo> {
        crate::find_layer_by_name(self, name)
    }
    pub fn layer_by_id(&self, node_id: CrdtId) -> Option<crate::LayerInfo> {
        crate::find_layer_by_id(self, node_id)
    }
    pub fn layer_line_items(&self, node_id: CrdtId) -> Vec<&LineItem> {
        crate::layer_line_items(self, node_id)
    }
    pub fn extract_layer_by_name(&self, name: &str) -> Option<Scene> {
        crate::extract_layer_by_name(self, name)
    }
    pub fn extract_layer_by_id(&self, node_id: CrdtId) -> Option<Scene> {
        crate::extract_layer_by_id(self, node_id)
    }
    pub fn remove_layer_by_name(&self, name: &str) -> Option<Scene> {
        crate::remove_layer_by_name(self, name)
    }
    pub fn remove_layer_by_id(&self, node_id: CrdtId) -> Option<Scene> {
        crate::remove_layer_by_id(self, node_id)
    }
    pub fn replace_layer_by_name(&self, target_name: &str, replacement: &Scene) -> Option<Scene> {
        crate::replace_layer_by_name(self, target_name, replacement)
    }
    pub fn replace_layer_by_id(
        &self,
        target_node_id: CrdtId,
        replacement: &Scene,
        source_node_id: Option<CrdtId>,
    ) -> Option<Scene> {
        crate::replace_layer_by_id(self, target_node_id, replacement, source_node_id)
    }
    pub fn merge_layer(&self, source: &Scene, layer_name: &str) -> Option<Scene> {
        crate::merge_layer(self, source, layer_name)
    }
    pub fn merge_scene(&self, overlay: &Scene) -> Scene {
        crate::merge_scene(self, overlay)
    }
    pub fn to_bytes(&self) -> crate::Result<Vec<u8>> {
        let mut writer = crate::DataWriter::new(Vec::new());
        writer.write_scene(self)?;
        Ok(writer.into_inner())
    }
}
