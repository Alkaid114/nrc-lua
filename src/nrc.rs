use crate::Result;
use crate::byte_buffer::{Reader, Writer};
use crate::bytecode::{
    Chunk, Constant, DebugInfo, Function, LocalVariable, Upvalue, to_standard, to_stored,
};
use crate::format_error;

/// 解码游戏字节码主体。
pub(crate) fn decode(body: &[u8]) -> Result<Chunk> {
    let mut reader = Reader::new(body, 0, true, false);
    let closure = reader.read_byte()?;
    let main = read_function(&mut reader)?;

    if !reader.at_end() {
        return Err(format_error(format!(
            "解码结束后仍有 {} 字节未读取。",
            reader.remaining()
        )));
    }

    Ok(Chunk { closure, main })
}

/// 编码游戏字节码主体。
pub(crate) fn encode(chunk: &Chunk) -> Vec<u8> {
    let mut writer = Writer::new(true, false);
    writer.write_byte(chunk.closure);
    write_function(&mut writer, &chunk.main);
    writer.into_bytes()
}

fn read_function(reader: &mut Reader<'_>) -> Result<Function> {
    let source = reader.read_string()?;
    let line_defined = reader.read_varint()?;

    let instruction_count = reader.read_count("指令", 4)?;
    let mut instructions = Vec::with_capacity(instruction_count);
    for _ in 0..instruction_count {
        instructions.push(to_standard(reader.read_u32()?));
    }

    let last_line_defined = reader.read_varint()?;
    let num_parameters = reader.read_byte()?;
    let constants = read_constants(reader)?;
    let is_vararg = reader.read_byte()?;

    let upvalue_count = reader.read_count("上值", 3)?;
    let mut upvalues = Vec::with_capacity(upvalue_count);
    for _ in 0..upvalue_count {
        upvalues.push(Upvalue {
            in_stack: reader.read_byte()?,
            index: reader.read_byte()?,
            kind: reader.read_byte()?,
        });
    }

    let stack_size = reader.read_byte()?;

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

fn write_function(writer: &mut Writer, function: &Function) {
    writer.write_string(&function.source);
    writer.write_varint(function.line_defined);

    writer.write_varint(function.instructions.len() as u64);
    for &instruction in &function.instructions {
        writer.write_u32(to_stored(instruction));
    }

    writer.write_varint(function.last_line_defined);
    writer.write_byte(function.num_parameters);
    write_constants(writer, &function.constants);
    writer.write_byte(function.is_vararg);

    writer.write_varint(function.upvalues.len() as u64);
    for upvalue in &function.upvalues {
        writer.write_byte(upvalue.in_stack);
        writer.write_byte(upvalue.index);
        writer.write_byte(upvalue.kind);
    }

    writer.write_byte(function.stack_size);

    writer.write_varint(function.protos.len() as u64);
    for proto in &function.protos {
        write_function(writer, proto);
    }

    write_debug(writer, &function.debug);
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
                .map_err(|_| format_error("读取数字常量失败。"))?;
        } else if constant.is_string() {
            constant.text = reader.read_string()?;
        }

        constants.push(constant);
    }

    Ok(constants)
}

fn write_constants(writer: &mut Writer, constants: &[Constant]) {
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

fn write_debug(writer: &mut Writer, debug: &DebugInfo) {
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
    use crate::{ContainerInfo, MleOptions, encode_body, encode_mle, mle, standard};

    #[test]
    fn body_roundtrip() {
        let chunk = sample_chunk();
        let body = encode(&chunk);
        assert_eq!(decode(&body).unwrap(), chunk);
    }

    #[test]
    fn full_encode_roundtrip() {
        let chunk = sample_chunk();
        let standard = standard::write(&chunk);

        let body = encode_body(&standard).unwrap();
        assert_eq!(decode(&body).unwrap(), chunk);

        let options = MleOptions {
            block_size: 64,
            seed: 0x0123_4567_89AB_CDEF,
            version: 1,
        };
        let (wrapped, info) = encode_mle(&standard, options).unwrap();
        assert_eq!(mle::unwrap(&wrapped, &crate::MLE_KEY).unwrap(), body);

        match info {
            ContainerInfo::Mle {
                version,
                block_size,
                block_count,
                key_seed,
            } => {
                assert_eq!(version, 1);
                assert_eq!(block_size, 64);
                assert_eq!(block_count, body.len().div_ceil(64));
                assert_eq!(key_seed, options.seed);
            }
            ContainerInfo::NrcBody => panic!("应输出 MLE 容器"),
        }
    }
}
