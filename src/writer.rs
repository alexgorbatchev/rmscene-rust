use crate::*;
use std::io::Write;

/// Binary encoder using `write_all`, including for sinks that accept partial writes.
pub struct DataWriter<W: Write> {
    inner: W,
}
impl<W: Write> DataWriter<W> {
    pub fn new(inner: W) -> Self {
        Self { inner }
    }
    pub fn into_inner(self) -> W {
        self.inner
    }
    pub fn write_bytes(&mut self, bytes: &[u8]) -> Result<()> {
        Ok(self.inner.write_all(bytes)?)
    }
    pub fn write_u8(&mut self, n: u8) -> Result<()> {
        self.write_bytes(&[n])
    }
    pub fn write_bool(&mut self, b: bool) -> Result<()> {
        self.write_u8(u8::from(b))
    }
    pub fn write_u16(&mut self, n: u16) -> Result<()> {
        self.write_bytes(&n.to_le_bytes())
    }
    pub fn write_u32(&mut self, n: u32) -> Result<()> {
        self.write_bytes(&n.to_le_bytes())
    }
    pub fn write_f32(&mut self, n: f32) -> Result<()> {
        self.write_bytes(&n.to_le_bytes())
    }
    pub fn write_f64(&mut self, n: f64) -> Result<()> {
        self.write_bytes(&n.to_le_bytes())
    }
    pub fn write_varuint(&mut self, mut n: u64) -> Result<()> {
        loop {
            let byte = (n & 127) as u8;
            n >>= 7;
            self.write_u8(byte | if n > 0 { 128 } else { 0 })?;
            if n == 0 {
                return Ok(());
            }
        }
    }
    pub fn write_crdt_id(&mut self, id: CrdtId) -> Result<()> {
        self.write_u8(id.part1)?;
        self.write_varuint(id.part2)
    }
    pub fn write_tag(&mut self, index: u64, kind: TagType) -> Result<()> {
        self.write_varuint(index.checked_mul(16).ok_or(Error::LengthOverflow)? | kind as u64)
    }
    pub fn write_id(&mut self, index: u64, id: CrdtId) -> Result<()> {
        self.write_tag(index, TagType::Id)?;
        self.write_crdt_id(id)
    }
    pub fn write_bool_tagged(&mut self, index: u64, b: bool) -> Result<()> {
        self.write_tag(index, TagType::Byte1)?;
        self.write_bool(b)
    }
    pub fn write_byte(&mut self, index: u64, n: u8) -> Result<()> {
        self.write_tag(index, TagType::Byte1)?;
        self.write_u8(n)
    }
    pub fn write_int(&mut self, index: u64, n: u32) -> Result<()> {
        self.write_tag(index, TagType::Byte4)?;
        self.write_u32(n)
    }
    pub fn write_float(&mut self, index: u64, n: f32) -> Result<()> {
        self.write_tag(index, TagType::Byte4)?;
        self.write_f32(n)
    }
    pub fn write_double(&mut self, index: u64, n: f64) -> Result<()> {
        self.write_tag(index, TagType::Byte8)?;
        self.write_f64(n)
    }
    pub fn write_subblock(
        &mut self,
        index: u64,
        write: impl FnOnce(&mut DataWriter<Vec<u8>>) -> Result<()>,
    ) -> Result<()> {
        let mut sub = DataWriter::new(Vec::new());
        write(&mut sub)?;
        let bytes = sub.into_inner();
        let len = u32::try_from(bytes.len()).map_err(|_| Error::LengthOverflow)?;
        self.write_tag(index, TagType::Length4)?;
        self.write_u32(len)?;
        self.write_bytes(&bytes)
    }
    pub fn write_string(&mut self, index: u64, text: &str) -> Result<()> {
        self.write_string_extended(index, text, true, &[])
    }
    fn write_string_extended(
        &mut self,
        index: u64,
        text: &str,
        is_ascii: bool,
        extra: &[u8],
    ) -> Result<()> {
        self.write_subblock(index, |s| {
            s.write_varuint(text.len() as u64)?;
            s.write_bool(is_ascii)?;
            s.write_bytes(text.as_bytes())?;
            s.write_bytes(extra)
        })
    }
    fn write_lww<T>(
        &mut self,
        index: u64,
        value: &LwwValue<T>,
        write: impl FnOnce(&mut DataWriter<Vec<u8>>, &T) -> Result<()>,
    ) -> Result<()> {
        self.write_subblock(index, |s| {
            s.write_id(1, value.timestamp)?;
            write(s, &value.value)?;
            s.write_bytes(&value.extra_data)
        })
    }
    pub fn write_lww_id(&mut self, index: u64, v: &LwwValue<CrdtId>) -> Result<()> {
        self.write_lww(index, v, |s, v| s.write_id(2, *v))
    }
    pub fn write_lww_bool(&mut self, index: u64, v: &LwwValue<bool>) -> Result<()> {
        self.write_lww(index, v, |s, v| s.write_bool_tagged(2, *v))
    }
    pub fn write_lww_byte(&mut self, index: u64, v: &LwwValue<u8>) -> Result<()> {
        self.write_lww(index, v, |s, v| s.write_byte(2, *v))
    }
    pub fn write_lww_float(&mut self, index: u64, v: &LwwValue<f32>) -> Result<()> {
        self.write_lww(index, v, |s, v| s.write_float(2, *v))
    }
    pub fn write_lww_string(&mut self, index: u64, v: &LwwValue<String>) -> Result<()> {
        self.write_lww(index, v, |s, text| {
            s.write_string_extended(2, text, v.value_is_ascii, &v.value_extra_data)
        })
    }
    pub fn write_point(&mut self, p: &Point, version: u8) -> Result<()> {
        self.write_f32(p.x)?;
        self.write_f32(p.y)?;
        if version == 1 {
            self.write_f32(f32::from(p.speed) / 4.0)?;
            self.write_f32(f32::from(p.direction) * std::f32::consts::TAU / 255.0)?;
            self.write_f32(f32::from(p.width) / 4.0)?;
            self.write_f32(f32::from(p.pressure) / 255.0)
        } else {
            self.write_u16(p.speed)?;
            self.write_u16(p.width)?;
            self.write_u8(p.direction)?;
            self.write_u8(p.pressure)
        }
    }
    pub fn write_line(&mut self, line: &Line, version: u8) -> Result<()> {
        self.write_int(1, line.tool.0 as u32)?;
        self.write_int(2, line.color.0 as u32)?;
        self.write_double(3, line.thickness_scale)?;
        self.write_float(4, line.starting_length)?;
        self.write_subblock(5, |s| {
            for p in &line.points {
                s.write_point(p, version)?;
            }
            Ok(())
        })?;
        self.write_id(6, line.timestamp)?;
        if let Some(move_id) = line.move_id {
            self.write_id(7, move_id)?;
        }
        Ok(())
    }
    pub fn write_raw_block(
        &mut self,
        unknown: u8,
        min_version: u8,
        current_version: u8,
        block_type: u8,
        write: impl FnOnce(&mut DataWriter<Vec<u8>>) -> Result<()>,
    ) -> Result<()> {
        let mut sub = DataWriter::new(Vec::new());
        write(&mut sub)?;
        let bytes = sub.into_inner();
        self.write_u32(u32::try_from(bytes.len()).map_err(|_| Error::LengthOverflow)?)?;
        self.write_bytes(&[unknown, min_version, current_version, block_type])?;
        self.write_bytes(&bytes)
    }
    pub fn write_block(&mut self, block: &Block) -> Result<()> {
        self.write_raw_block(
            block.info.unknown,
            block.info.min_version,
            block.info.current_version,
            block.data.block_type(),
            |s| {
                s.write_payload(&block.data, block.info.current_version)?;
                s.write_bytes(&block.extra_data)
            },
        )
    }
    pub fn write_scene(&mut self, scene: &Scene) -> Result<()> {
        self.write_bytes(HEADER_V6)?;
        for block in &scene.blocks {
            self.write_block(block)?;
        }
        Ok(())
    }
    fn write_item_base<T>(&mut self, parent: CrdtId, item: &Item<T>) -> Result<()> {
        self.write_id(1, parent)?;
        self.write_id(2, item.item_id)?;
        self.write_id(3, item.left_id)?;
        self.write_id(4, item.right_id)?;
        self.write_int(5, item.deleted_length)
    }
    fn write_payload(&mut self, data: &BlockData, version: u8) -> Result<()> {
        match data {
            BlockData::Migration(v) => {
                self.write_id(1, v.migration_id)?;
                self.write_bool_tagged(2, v.is_device)?;
                if let Some(b) = v.unknown {
                    self.write_bool_tagged(3, b)?;
                }
            }
            BlockData::Tree(v) => {
                self.write_id(1, v.tree_id)?;
                self.write_id(2, v.node_id)?;
                self.write_bool_tagged(3, v.is_update)?;
                self.write_subblock(4, |s| {
                    s.write_id(1, v.parent_id)?;
                    s.write_bytes(&v.parent_extra_data)
                })?;
            }
            BlockData::Node(v) => {
                self.write_id(1, v.node_id)?;
                self.write_lww_string(2, &v.label)?;
                self.write_lww_bool(3, &v.visible)?;
                if let Some(a) = &v.anchor_id {
                    self.write_lww_id(7, a)?;
                }
                if let Some(a) = &v.anchor_type {
                    self.write_lww_byte(8, a)?;
                }
                if let Some(a) = &v.anchor_threshold {
                    self.write_lww_float(9, a)?;
                }
                if let Some(a) = &v.anchor_origin_x {
                    self.write_lww_float(10, a)?;
                }
            }
            BlockData::Group(v) => {
                self.write_item_base(v.parent_id, &v.item)?;
                if let Some(id) = v.item.value {
                    self.write_subblock(6, |s| {
                        s.write_u8(2)?;
                        s.write_id(2, id)?;
                        s.write_bytes(&v.extra_value_data)
                    })?;
                }
            }
            BlockData::Line(v) => {
                self.write_item_base(v.parent_id, &v.item)?;
                if let Some(line) = &v.item.value {
                    self.write_subblock(6, |s| {
                        s.write_u8(3)?;
                        s.write_line(line, version)?;
                        s.write_bytes(&v.extra_value_data)
                    })?;
                }
            }
            BlockData::Authors(authors) => {
                self.write_varuint(authors.len() as u64)?;
                for author in authors {
                    self.write_subblock(0, |s| {
                        s.write_varuint(author.uuid.len() as u64)?;
                        s.write_bytes(&author.uuid)?;
                        s.write_u16(author.id)?;
                        s.write_bytes(&author.extra_data)
                    })?;
                }
            }
            BlockData::Page(v) => {
                self.write_int(1, v.loads_count)?;
                self.write_int(2, v.merges_count)?;
                self.write_int(3, v.text_chars_count)?;
                self.write_int(4, v.text_lines_count)?;
                if let Some(n) = v.type_folio_use_count {
                    self.write_int(5, n)?;
                }
            }
            BlockData::SceneInfo(v) => {
                self.write_lww_id(1, &v.current_layer)?;
                self.write_lww_bool(2, &v.background_visible)?;
                self.write_lww_bool(3, &v.root_document_visible)?;
            }
            BlockData::Unknown { bytes, .. } => self.write_bytes(bytes)?,
        }
        Ok(())
    }
}
