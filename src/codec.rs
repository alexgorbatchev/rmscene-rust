use crate::*;
use std::io::Read;

pub const HEADER_V6: &[u8; 43] = b"reMarkable .lines file, version=6          ";

pub fn parse(bytes: &[u8]) -> Result<Scene> {
    if !bytes.starts_with(HEADER_V6) {
        return Err(Error::InvalidHeader);
    }
    let mut stream = DataStream::at(&bytes[HEADER_V6.len()..], HEADER_V6.len());
    let mut blocks = Vec::new();
    while stream.remaining() > 0 {
        blocks.push(stream.read_block()?);
    }
    Ok(Scene { blocks })
}

/// Read a scene to completion, propagating I/O failures even after a valid prefix.
pub fn parse_reader(mut reader: impl Read) -> Result<Scene> {
    let mut bytes = Vec::new();
    reader.read_to_end(&mut bytes)?;
    parse(&bytes)
}

impl DataStream<'_> {
    pub fn read_point(&mut self, version: u8) -> Result<Point> {
        let x = self.read_f32()?;
        let y = self.read_f32()?;
        if version == 1 {
            let speed = self.read_f32()?;
            let direction = self.read_f32()?;
            let width = self.read_f32()?;
            let pressure = self.read_f32()?;
            Ok(Point {
                x,
                y,
                speed: (speed * 4.0).round() as u16,
                direction: (255.0 * direction / std::f32::consts::TAU).round() as u8,
                width: (width * 4.0).round() as u16,
                pressure: (pressure * 255.0).round() as u8,
            })
        } else {
            Ok(Point {
                x,
                y,
                speed: self.read_u16()?,
                width: self.read_u16()?,
                direction: self.read_u8()?,
                pressure: self.read_u8()?,
            })
        }
    }
    pub fn read_line(&mut self, version: u8) -> Result<Line> {
        let tool = PenTool(self.read_int(1)? as i32);
        let color = PenColor(self.read_int(2)? as i32);
        let thickness_scale = self.read_double(3)?;
        let starting_length = self.read_float(4)?;
        let mut points_stream = self.read_subblock(5)?;
        let point_size = if version == 1 { 24 } else { 14 };
        if !points_stream.remaining().is_multiple_of(point_size) {
            return Err(Error::InvalidPointData {
                length: points_stream.remaining(),
                point_size,
            });
        }
        let mut points = Vec::with_capacity(points_stream.remaining() / point_size);
        while points_stream.remaining() > 0 {
            points.push(points_stream.read_point(version)?);
        }
        let timestamp = self.read_id(6)?;
        let move_id = if self.check_tag(7, TagType::Id) {
            Some(self.read_id(7)?)
        } else {
            None
        };
        Ok(Line {
            tool,
            color,
            thickness_scale,
            starting_length,
            points,
            timestamp,
            move_id,
        })
    }
    /// The declared payload is consumed before decoding, allowing recovery at its end.
    pub fn read_block(&mut self) -> Result<Block> {
        let size = self.read_u32()?;
        let unknown = self.read_u8()?;
        let min_version = self.read_u8()?;
        let current_version = self.read_u8()?;
        let block_type = self.read_u8()?;
        let offset = self.absolute_position();
        let mut sub = DataStream::at(self.read_bytes(size as usize)?, offset);
        let data = sub.read_payload(block_type, current_version)?;
        Ok(Block {
            info: BlockInfo {
                offset,
                size,
                unknown,
                min_version,
                current_version,
            },
            data,
            extra_data: sub.take_remaining(),
        })
    }
    fn read_item_base<T: Default>(&mut self) -> Result<(CrdtId, Item<T>)> {
        Ok((
            self.read_id(1)?,
            Item {
                item_id: self.read_id(2)?,
                left_id: self.read_id(3)?,
                right_id: self.read_id(4)?,
                deleted_length: self.read_int(5)?,
                value: T::default(),
            },
        ))
    }
    fn read_payload(&mut self, kind: u8, version: u8) -> Result<BlockData> {
        let mut original = self.clone();
        Ok(match kind {
            0 => BlockData::Migration(MigrationInfo {
                migration_id: self.read_id(1)?,
                is_device: self.read_bool_tagged(2)?,
                unknown: if self.check_tag(3, TagType::Byte1) {
                    Some(self.read_bool_tagged(3)?)
                } else {
                    None
                },
            }),
            1 => {
                let tree_id = self.read_id(1)?;
                let node_id = self.read_id(2)?;
                let is_update = self.read_bool_tagged(3)?;
                let mut parent = self.read_subblock(4)?;
                let parent_id = parent.read_id(1)?;
                BlockData::Tree(SceneTree {
                    tree_id,
                    node_id,
                    is_update,
                    parent_id,
                    parent_extra_data: parent.take_remaining(),
                })
            }
            2 => {
                let node_id = self.read_id(1)?;
                let label = self.read_lww_string(2)?;
                let visible = self.read_lww_bool(3)?;
                let anchor_id = if self.check_tag(7, TagType::Length4) {
                    Some(self.read_lww_id(7)?)
                } else {
                    None
                };
                let anchor_type = if self.check_tag(8, TagType::Length4) {
                    Some(self.read_lww_byte(8)?)
                } else {
                    None
                };
                let anchor_threshold = if self.check_tag(9, TagType::Length4) {
                    Some(self.read_lww_float(9)?)
                } else {
                    None
                };
                let anchor_origin_x = if self.check_tag(10, TagType::Length4) {
                    Some(self.read_lww_float(10)?)
                } else {
                    None
                };
                BlockData::Node(Box::new(Group {
                    node_id,
                    label,
                    visible,
                    anchor_id,
                    anchor_type,
                    anchor_threshold,
                    anchor_origin_x,
                }))
            }
            4 => {
                let (parent_id, mut item) = self.read_item_base()?;
                let mut extra_value_data = Vec::new();
                if self.check_tag(6, TagType::Length4) {
                    let mut sub = self.read_subblock(6)?;
                    if sub.read_u8()? != 2 {
                        self.take_remaining();
                        return Ok(BlockData::Unknown {
                            block_type: kind,
                            bytes: original.take_remaining(),
                        });
                    }
                    item.value = Some(sub.read_id(2)?);
                    extra_value_data = sub.take_remaining();
                }
                BlockData::Group(GroupItem {
                    parent_id,
                    item,
                    extra_value_data,
                })
            }
            5 => {
                let (parent_id, mut item) = self.read_item_base()?;
                let mut extra_value_data = Vec::new();
                if self.check_tag(6, TagType::Length4) {
                    let mut sub = self.read_subblock(6)?;
                    if sub.read_u8()? != 3 {
                        self.take_remaining();
                        return Ok(BlockData::Unknown {
                            block_type: kind,
                            bytes: original.take_remaining(),
                        });
                    }
                    item.value = Some(sub.read_line(version)?);
                    extra_value_data = sub.take_remaining();
                }
                BlockData::Line(LineItem {
                    parent_id,
                    item,
                    extra_value_data,
                })
            }
            9 => {
                let count = self.read_varuint()?;
                let mut authors = Vec::new();
                // Each author needs at least a tag and length. Bound the count before looping.
                if count > self.remaining() as u64 / 5 {
                    return Err(Error::UnexpectedEof {
                        offset: self.absolute_position(),
                        needed: usize::try_from(count)
                            .unwrap_or(usize::MAX)
                            .saturating_mul(5),
                        remaining: self.remaining(),
                    });
                }
                for _ in 0..count {
                    let mut sub = self.read_subblock(0)?;
                    let len =
                        usize::try_from(sub.read_varuint()?).map_err(|_| Error::LengthOverflow)?;
                    let uuid = sub.read_bytes(len)?.to_vec();
                    let id = sub.read_u16()?;
                    authors.push(Author {
                        id,
                        uuid,
                        extra_data: sub.take_remaining(),
                    });
                }
                BlockData::Authors(authors)
            }
            10 => BlockData::Page(PageInfo {
                loads_count: self.read_int(1)?,
                merges_count: self.read_int(2)?,
                text_chars_count: self.read_int(3)?,
                text_lines_count: self.read_int(4)?,
                type_folio_use_count: if self.check_tag(5, TagType::Byte4) {
                    Some(self.read_int(5)?)
                } else {
                    None
                },
            }),
            13 => BlockData::SceneInfo(SceneInfo {
                current_layer: self.read_lww_id(1)?,
                background_visible: self.read_lww_bool(2)?,
                root_document_visible: self.read_lww_bool(3)?,
            }),
            block_type => BlockData::Unknown {
                block_type,
                bytes: self.take_remaining(),
            },
        })
    }
}
