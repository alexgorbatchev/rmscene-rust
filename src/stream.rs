use crate::{CrdtId, Error, LwwValue, Result, TagType};

/// Bounded, allocation-free reader. Child streams cannot consume sibling fields.
#[derive(Clone, Debug)]
pub struct DataStream<'a> {
    bytes: &'a [u8],
    pos: usize,
    base: usize,
}
impl<'a> DataStream<'a> {
    pub fn new(bytes: &'a [u8]) -> Self {
        Self {
            bytes,
            pos: 0,
            base: 0,
        }
    }
    pub(crate) fn at(bytes: &'a [u8], base: usize) -> Self {
        Self {
            bytes,
            pos: 0,
            base,
        }
    }
    pub fn position(&self) -> usize {
        self.pos
    }
    pub fn absolute_position(&self) -> usize {
        self.base + self.pos
    }
    pub fn remaining(&self) -> usize {
        self.bytes.len() - self.pos
    }
    pub fn read_bytes(&mut self, n: usize) -> Result<&'a [u8]> {
        if n > self.remaining() {
            return Err(Error::UnexpectedEof {
                offset: self.absolute_position(),
                needed: n,
                remaining: self.remaining(),
            });
        }
        let bytes = &self.bytes[self.pos..self.pos + n];
        self.pos += n;
        Ok(bytes)
    }
    pub fn read_u8(&mut self) -> Result<u8> {
        Ok(self.read_bytes(1)?[0])
    }
    pub fn read_bool(&mut self) -> Result<bool> {
        Ok(self.read_u8()? != 0)
    }
    pub fn read_u16(&mut self) -> Result<u16> {
        Ok(u16::from_le_bytes(
            self.read_bytes(2)?.try_into().expect("bounded read"),
        ))
    }
    pub fn read_u32(&mut self) -> Result<u32> {
        Ok(u32::from_le_bytes(
            self.read_bytes(4)?.try_into().expect("bounded read"),
        ))
    }
    pub fn read_f32(&mut self) -> Result<f32> {
        Ok(f32::from_bits(self.read_u32()?))
    }
    pub fn read_f64(&mut self) -> Result<f64> {
        Ok(f64::from_le_bytes(
            self.read_bytes(8)?.try_into().expect("bounded read"),
        ))
    }
    pub fn read_varuint(&mut self) -> Result<u64> {
        let offset = self.absolute_position();
        let mut value = 0;
        for shift in (0..70).step_by(7) {
            let byte = self.read_u8()?;
            if shift == 63 && byte > 1 {
                return Err(Error::VaruintOverflow { offset });
            }
            value |= u64::from(byte & 0x7f) << shift;
            if byte & 0x80 == 0 {
                return Ok(value);
            }
        }
        Err(Error::VaruintOverflow { offset })
    }
    pub fn read_crdt_id(&mut self) -> Result<CrdtId> {
        Ok(CrdtId {
            part1: self.read_u8()?,
            part2: self.read_varuint()?,
        })
    }
    pub fn read_tag(&mut self, index: u64, kind: TagType) -> Result<()> {
        let pos = self.pos;
        let offset = self.absolute_position();
        let result = (|| {
            let actual = self.read_varuint()?;
            let expected = index.checked_mul(16).ok_or(Error::LengthOverflow)? | kind as u64;
            if actual != expected {
                Err(Error::InvalidTag {
                    offset,
                    expected,
                    actual,
                })
            } else {
                Ok(())
            }
        })();
        if result.is_err() {
            self.pos = pos;
        }
        result
    }
    pub fn check_tag(&mut self, index: u64, kind: TagType) -> bool {
        let pos = self.pos;
        let valid = self.read_tag(index, kind).is_ok();
        self.pos = pos;
        valid
    }
    pub fn read_id(&mut self, index: u64) -> Result<CrdtId> {
        self.read_tag(index, TagType::Id)?;
        self.read_crdt_id()
    }
    pub fn read_bool_tagged(&mut self, index: u64) -> Result<bool> {
        self.read_tag(index, TagType::Byte1)?;
        self.read_bool()
    }
    pub fn read_byte(&mut self, index: u64) -> Result<u8> {
        self.read_tag(index, TagType::Byte1)?;
        self.read_u8()
    }
    pub fn read_int(&mut self, index: u64) -> Result<u32> {
        self.read_tag(index, TagType::Byte4)?;
        self.read_u32()
    }
    pub fn read_float(&mut self, index: u64) -> Result<f32> {
        self.read_tag(index, TagType::Byte4)?;
        self.read_f32()
    }
    pub fn read_double(&mut self, index: u64) -> Result<f64> {
        self.read_tag(index, TagType::Byte8)?;
        self.read_f64()
    }
    pub fn read_subblock(&mut self, index: u64) -> Result<DataStream<'a>> {
        self.read_tag(index, TagType::Length4)?;
        let len = self.read_u32()? as usize;
        let base = self.absolute_position();
        Ok(DataStream::at(self.read_bytes(len)?, base))
    }
    pub fn take_remaining(&mut self) -> Vec<u8> {
        let data = self.bytes[self.pos..].to_vec();
        self.pos = self.bytes.len();
        data
    }
    pub fn read_string(&mut self, index: u64) -> Result<String> {
        Ok(self.read_string_extended(index)?.0)
    }
    pub(crate) fn read_string_extended(&mut self, index: u64) -> Result<(String, bool, Vec<u8>)> {
        let mut sub = self.read_subblock(index)?;
        let len = usize::try_from(sub.read_varuint()?).map_err(|_| Error::LengthOverflow)?;
        let is_ascii = sub.read_bool()?;
        let text = String::from_utf8(sub.read_bytes(len)?.to_vec())?;
        Ok((text, is_ascii, sub.take_remaining()))
    }
    fn read_lww<T>(
        &mut self,
        index: u64,
        read: impl FnOnce(&mut Self) -> Result<T>,
    ) -> Result<LwwValue<T>> {
        let mut sub = self.read_subblock(index)?;
        let timestamp = sub.read_id(1)?;
        let value = read(&mut sub)?;
        Ok(LwwValue {
            timestamp,
            value,
            extra_data: sub.take_remaining(),
            value_extra_data: Vec::new(),
            value_is_ascii: true,
        })
    }
    pub fn read_lww_id(&mut self, index: u64) -> Result<LwwValue<CrdtId>> {
        self.read_lww(index, |s| s.read_id(2))
    }
    pub fn read_lww_bool(&mut self, index: u64) -> Result<LwwValue<bool>> {
        self.read_lww(index, |s| s.read_bool_tagged(2))
    }
    pub fn read_lww_byte(&mut self, index: u64) -> Result<LwwValue<u8>> {
        self.read_lww(index, |s| s.read_byte(2))
    }
    pub fn read_lww_float(&mut self, index: u64) -> Result<LwwValue<f32>> {
        self.read_lww(index, |s| s.read_float(2))
    }
    pub fn read_lww_string(&mut self, index: u64) -> Result<LwwValue<String>> {
        let mut sub = self.read_subblock(index)?;
        let timestamp = sub.read_id(1)?;
        let (value, value_is_ascii, value_extra_data) = sub.read_string_extended(2)?;
        Ok(LwwValue {
            timestamp,
            value,
            value_extra_data,
            value_is_ascii,
            extra_data: sub.take_remaining(),
        })
    }
}
