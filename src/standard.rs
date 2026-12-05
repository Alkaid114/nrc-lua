use crate::byte_buffer::Reader;
use crate::bytecode::{Chunk, Constant, DebugInfo, Function, LocalVariable, Upvalue};
use crate::{Error, Result, format_error};

/// 标准 Lua 5.4 头部长度。
pub(crate) const HEADER_SIZE: usize = 31;

/// 解析标准 Lua 5.4 字节码。
///
/// 写出时统一采用 Lua 5.4.7 及以上的变长字符串长度格式；读取时同时兼容
/// 旧式的单字节长度格式：单字节为 `0xFF` 时，后续跟随变长整数。
pub(crate) fn parse(data: &[u8]) -> Result<Chunk> {
    let first_error = match parse_with(data, false) {
        Ok(chunk) => return Ok(chunk),
        Err(error) => error,
    };

    match parse_with(data, true) {
        Ok(chunk) => Ok(chunk),
        Err(_) => Err(first_error),
    }
}

fn parse_with(data: &[u8], legacy_string_sizes: bool) -> Result<Chunk> {
    validate_header(data)?;

    let mut reader = Reader::new(data, HEADER_SIZE, false, legacy_string_sizes);
    let closure = reader.read_byte()?;
    let main = read_function(&mut reader)?;

    if !reader.at_end() {
        return Err(format_error(format!(
            "解析结束后仍有 {} 字节未读取。",
            reader.remaining()
        )));
    }

    Ok(Chunk { closure, main })
}

fn validate_header(data: &[u8]) -> Result<()> {
    if data.len() < HEADER_SIZE + 1 {
        return Err(format_error(format!(
            "标准 Lua 字节码长度不足：{} 字节。",
            data.len()
        )));
    }

    if &data[0..4] != b"\x1bLua" {
        return Err(format_error("缺少标准 Lua 字节码签名 \\x1BLua。"));
    }

    if data[4] != 0x54 {
        return Err(format_error(format!(
            "Lua 版本不是 5.4：0x{:02X}。",
            data[4]
        )));
    }

    if data[5] != 0x00 {
        return Err(format_error(format!(
            "Lua 字节码格式不是官方格式：0x{:02X}。",
            data[5]
        )));
    }

    if data[12] != 4 || data[13] != 8 || data[14] != 8 {
        return Err(format_error(format!(
            "标准 Lua 字节码的尺寸字段不是 4/8/8：{}/{}/{}。",
            data[12], data[13], data[14]
        )));
    }

    Ok(())
}

fn read_function(reader: &mut Reader<'_>) -> Result<Function> {
    let source = reader.read_string()?;
    let line_defined = reader.read_varint()?;
    let last_line_defined = reader.read_varint()?;
    let num_parameters = reader.read_byte()?;
    let is_vararg = reader.read_byte()?;
    let stack_size = reader.read_byte()?;

    let instruction_count = reader.read_count("指令", 4)?;
    let mut instructions = Vec::with_capacity(instruction_count);
    for _ in 0..instruction_count {
        instructions.push(reader.read_u32()?);
    }

    let constants = read_constants(reader)?;

    let upvalue_count = reader.read_count("上值", 3)?;
    let mut upvalues = Vec::with_capacity(upvalue_count);
    for _ in 0..upvalue_count {
        upvalues.push(Upvalue {
            in_stack: reader.read_byte()?,
            index: reader.read_byte()?,
            kind: reader.read_byte()?,
        });
    }

    let proto_count = reader.read_count("原型", 1)?;
    let mut protos = Vec::with_capacity(proto_count);
    for _ in 0..proto_count {
        protos.push(read_function(reader)?);
    }

    let debug = read_debug(reader)?;

    Ok(Function {
        source,
        line_defined,
        last_line_defined,
        num_parameters,
        is_vararg,
        stack_size,
        instructions,
        constants,
        upvalues,
        protos,
        debug,
    })
}

fn read_constants(reader: &mut Reader<'_>) -> Result<Vec<Constant>> {
    let count = reader.read_count("常量", 1)?;
    let mut constants = Vec::with_capacity(count);

    for _ in 0..count {
        let type_byte = reader.read_byte()?;
        let mut constant = Constant {
            type_byte,
            ..Constant::default()
        };

        if constant.is_number() {
            constant.number = reader
                .read_bytes(8)?
                .try_into()
                .map_err(|_| Error::new("读取数字常量失败。"))?;
        } else if constant.is_string() {
            constant.text = reader.read_string()?;
        }

        constants.push(constant);
    }

    Ok(constants)
}

fn read_debug(reader: &mut Reader<'_>) -> Result<DebugInfo> {
    let line_info_size = reader.read_count("行信息", 1)?;
    let line_info = reader.read_bytes(line_info_size)?;

    let absolute_count = reader.read_count("绝对行号信息", 2)?;
    let mut absolute_line_info = Vec::with_capacity(absolute_count);
    for _ in 0..absolute_count {
        absolute_line_info.push((reader.read_varint()?, reader.read_varint()?));
    }

    let local_count = reader.read_count("局部变量", 3)?;
    let mut local_variables = Vec::with_capacity(local_count);
    for _ in 0..local_count {
        local_variables.push(LocalVariable {
            name: reader.read_string()?,
            start_pc: reader.read_varint()?,
            end_pc: reader.read_varint()?,
        });
    }

    let upvalue_name_count = reader.read_count("上值名称", 1)?;
    let mut upvalue_names = Vec::with_capacity(upvalue_name_count);
    for _ in 0..upvalue_name_count {
        upvalue_names.push(reader.read_string()?);
    }

    Ok(DebugInfo {
        line_info,
        absolute_line_info,
        local_variables,
        upvalue_names,
    })
}

#[cfg(test)]
pub(crate) fn write(chunk: &Chunk) -> Vec<u8> {
    use crate::byte_buffer::Writer;

    let mut writer = Writer::new(false, false);
    write_header(&mut writer);
    writer.write_byte(chunk.closure);
    write_function(&mut writer, &chunk.main);
    writer.into_bytes()
}

#[cfg(test)]
fn write_header(writer: &mut crate::byte_buffer::Writer) {
    writer.write_bytes(b"\x1bLua");
    writer.write_byte(0x54);
    writer.write_byte(0x00);
    writer.write_bytes(&[0x19, 0x93, 0x0D, 0x0A, 0x1A, 0x0A]);
    writer.write_byte(4);
    writer.write_byte(8);
    writer.write_byte(8);
    writer.write_bytes(&[0x78, 0x56, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00]);
    writer.write_double(370.5);
}

#[cfg(test)]
fn write_function(writer: &mut crate::byte_buffer::Writer, function: &Function) {
    writer.write_string(&function.source);
    writer.write_varint(function.line_defined);
    writer.write_varint(function.last_line_defined);
    writer.write_byte(function.num_parameters);
    writer.write_byte(function.is_vararg);
    writer.write_byte(function.stack_size);

    writer.write_varint(function.instructions.len() as u64);
    for &instruction in &function.instructions {
        writer.write_u32(instruction);
    }

    write_constants(writer, &function.constants);

    writer.write_varint(function.upvalues.len() as u64);
    for upvalue in &function.upvalues {
        writer.write_byte(upvalue.in_stack);
        writer.write_byte(upvalue.index);
        writer.write_byte(upvalue.kind);
    }

    writer.write_varint(function.protos.len() as u64);
    for proto in &function.protos {
        write_function(writer, proto);
    }

    write_debug(writer, &function.debug);
}

#[cfg(test)]
fn write_constants(writer: &mut crate::byte_buffer::Writer, constants: &[Constant]) {
    writer.write_varint(constants.len() as u64);
    for constant in constants {
        writer.write_byte(constant.type_byte);
        if constant.is_number() {
            writer.write_bytes(&constant.number);
        } else if constant.is_string() {
            writer.write_string(&constant.text);
        }
    }
}

#[cfg(test)]
fn write_debug(writer: &mut crate::byte_buffer::Writer, debug: &DebugInfo) {
    writer.write_varint(debug.line_info.len() as u64);
    writer.write_bytes(&debug.line_info);

    writer.write_varint(debug.absolute_line_info.len() as u64);
    for &(pc, line) in &debug.absolute_line_info {
        writer.write_varint(pc);
        writer.write_varint(line);
    }

    writer.write_varint(debug.local_variables.len() as u64);
    for local in &debug.local_variables {
        writer.write_string(&local.name);
        writer.write_varint(local.start_pc);
        writer.write_varint(local.end_pc);
    }

    writer.write_varint(debug.upvalue_names.len() as u64);
    for name in &debug.upvalue_names {
        writer.write_string(name);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::sample_chunk;

    #[test]
    fn standard_roundtrip() {
        let chunk = sample_chunk();
        let standard = write(&chunk);
        assert_eq!(parse(&standard).unwrap(), chunk);
    }

    #[test]
    fn rejects_non_lua_data() {
        assert!(parse(b"not a lua chunk").is_err());
    }
}
