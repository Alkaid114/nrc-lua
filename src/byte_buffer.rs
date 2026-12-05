use crate::bytecode::LString;
use crate::{Error, Result, format_error};

/// 顺序读取字节流。
///
/// 字符串可按游戏格式异或还原，长度字段可使用变长整数或旧式单字节编码。
pub(crate) struct Reader<'a> {
    data: &'a [u8],
    position: usize,
    xor_strings: bool,
    legacy_string_sizes: bool,
}

impl<'a> Reader<'a> {
    pub fn new(
        data: &'a [u8],
        offset: usize,
        xor_strings: bool,
        legacy_string_sizes: bool,
    ) -> Self {
        Self {
            data,
            position: offset,
            xor_strings,
            legacy_string_sizes,
        }
    }

    pub fn at_end(&self) -> bool {
        self.position == self.data.len()
    }

    pub fn remaining(&self) -> usize {
        self.data.len() - self.position
    }

    fn ensure(&self, count: usize) -> Result<()> {
        if count > self.remaining() {
            return Err(format_error(format!(
                "读取位置超出数据范围：偏移 {}，请求长度 {count}，剩余长度 {}。",
                self.position,
                self.remaining()
            )));
        }

        Ok(())
    }

    pub fn read_byte(&mut self) -> Result<u8> {
        self.ensure(1)?;
        let value = self.data[self.position];
        self.position += 1;
        Ok(value)
    }

    pub fn read_bytes(&mut self, count: usize) -> Result<Vec<u8>> {
        self.ensure(count)?;
        let value = self.data[self.position..self.position + count].to_vec();
        self.position += count;
        Ok(value)
    }

    pub fn read_u32(&mut self) -> Result<u32> {
        self.ensure(4)?;
        let bytes: [u8; 4] = self.data[self.position..self.position + 4]
            .try_into()
            .map_err(|_| Error::new("读取四字节整数失败。"))?;
        self.position += 4;
        Ok(u32::from_le_bytes(bytes))
    }

    /// 读取变长整数。每字节低七位有效，最高位为一的字节是最后一个。
    pub fn read_varint(&mut self) -> Result<u64> {
        let mut value = 0u64;
        let start = self.position;

        loop {
            if self.position >= self.data.len() {
                return Err(format_error("变长整数缺少结束字节。"));
            }

            let current = self.data[self.position];
            self.position += 1;
            value = (value << 7) | u64::from(current & 0x7F);

            if current & 0x80 != 0 {
                return Ok(value);
            }

            if self.position - start >= 10 {
                return Err(format_error("变长整数超过十个字节。"));
            }
        }
    }

    /// 读取以变长整数表示的数量，并校验其可由 `usize` 表示。
    ///
    /// `minimum_element_size` 为每项占用的最少字节数，用于拒绝超出剩余数据的数量。
    pub fn read_count(&mut self, field: &str, minimum_element_size: usize) -> Result<usize> {
        let count = self.read_varint()?;
        let count_usize = usize::try_from(count)
            .map_err(|_| format_error(format!("{field}数量超出支持范围：{count}。")))?;

        let minimum_bytes = count_usize
            .checked_mul(minimum_element_size)
            .ok_or_else(|| format_error(format!("{field}数量 {count} 超出支持范围。")))?;

        if minimum_bytes > self.remaining() {
            return Err(format_error(format!("{field}数量 {count} 超出剩余数据。")));
        }

        Ok(count_usize)
    }

    pub fn read_string(&mut self) -> Result<LString> {
        let size = if self.legacy_string_sizes {
            let first = u64::from(self.read_byte()?);
            if first == 0xFF {
                first + self.read_varint()?
            } else {
                first
            }
        } else {
            self.read_varint()?
        };

        if size <= 1 {
            return Ok(LString {
                size,
                bytes: Vec::new(),
            });
        }

        let length = usize::try_from(size - 1)
            .map_err(|_| format_error(format!("字符串长度超出支持范围：{}。", size - 1)))?;
        let mut bytes = self.read_bytes(length)?;

        if self.xor_strings {
            // 游戏的字符串密钥为“存储长度加二”，并按字节位置递增。
            for (index, byte) in bytes.iter_mut().enumerate() {
                *byte ^= size.wrapping_add(2).wrapping_add(index as u64) as u8;
            }
        }

        Ok(LString { size, bytes })
    }
}

/// 顺序写入字节流。
///
/// 字符串可按游戏格式进行异或处理，长度字段可使用变长整数或旧式单字节编码。
pub(crate) struct Writer {
    data: Vec<u8>,
    xor_strings: bool,
    legacy_string_sizes: bool,
}

impl Writer {
    pub fn new(xor_strings: bool, legacy_string_sizes: bool) -> Self {
        Self {
            data: Vec::new(),
            xor_strings,
            legacy_string_sizes,
        }
    }

    pub fn into_bytes(self) -> Vec<u8> {
        self.data
    }

    pub fn write_byte(&mut self, value: u8) {
        self.data.push(value);
    }

    pub fn write_bytes(&mut self, value: &[u8]) {
        self.data.extend_from_slice(value);
    }

    pub fn write_u32(&mut self, value: u32) {
        self.data.extend_from_slice(&value.to_le_bytes());
    }

    #[cfg(test)]
    pub fn write_double(&mut self, value: f64) {
        self.data.extend_from_slice(&value.to_le_bytes());
    }

    /// 写入变长整数。每字节低七位有效，最高位为一的字节是最后一个。
    pub fn write_varint(&mut self, mut value: u64) {
        if value == 0 {
            self.write_byte(0x80);
            return;
        }

        let mut buffer = [0u8; 10];
        let mut index = buffer.len();
        let mut is_last = true;

        while value > 0 {
            let mut current = (value & 0x7F) as u8;
            if is_last {
                current |= 0x80;
            }

            index -= 1;
            buffer[index] = current;
            value >>= 7;
            is_last = false;
        }

        self.write_bytes(&buffer[index..]);
    }

    pub fn write_string(&mut self, value: &LString) {
        if self.legacy_string_sizes {
            if value.size < 0xFF {
                self.write_byte(value.size as u8);
            } else {
                self.write_byte(0xFF);
                self.write_varint(value.size - 0xFF);
            }
        } else {
            self.write_varint(value.size);
        }

        if value.size <= 1 {
            return;
        }

        if self.xor_strings {
            let mut copy = value.bytes.clone();
            for (index, byte) in copy.iter_mut().enumerate() {
                *byte ^= value.size.wrapping_add(2).wrapping_add(index as u64) as u8;
            }

            self.write_bytes(&copy);
        } else {
            self.write_bytes(&value.bytes);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn varint_roundtrip() {
        let values = [
            0,
            1,
            0x7F,
            0x80,
            0x3FFF,
            0x4000,
            u64::from(u32::MAX),
            u64::MAX / 2,
            u64::MAX,
        ];

        let mut writer = Writer::new(false, false);
        for &value in &values {
            writer.write_varint(value);
        }

        let bytes = writer.into_bytes();
        let mut reader = Reader::new(&bytes, 0, false, false);
        for &value in &values {
            assert_eq!(reader.read_varint().unwrap(), value);
        }

        assert!(reader.at_end());
    }

    #[test]
    fn xor_string_roundtrip() {
        let values = [
            LString::nil(),
            LString::empty(),
            LString::from_bytes(b"hello".to_vec()),
            LString::from_bytes(vec![0x55; 300]),
        ];

        let mut writer = Writer::new(true, false);
        for value in &values {
            writer.write_string(value);
        }

        let bytes = writer.into_bytes();
        let mut reader = Reader::new(&bytes, 0, true, false);
        for value in &values {
            assert_eq!(reader.read_string().unwrap(), *value);
        }

        assert!(reader.at_end());
    }

    #[test]
    fn legacy_string_roundtrip() {
        let values = [
            LString::nil(),
            LString::empty(),
            LString::from_bytes(b"short".to_vec()),
            LString::from_bytes(vec![0x22; 400]),
        ];

        let mut writer = Writer::new(false, true);
        for value in &values {
            writer.write_string(value);
        }

        let bytes = writer.into_bytes();
        let mut reader = Reader::new(&bytes, 0, false, true);
        for value in &values {
            assert_eq!(reader.read_string().unwrap(), *value);
        }

        assert!(reader.at_end());
    }
}
