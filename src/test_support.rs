use crate::bytecode::{Chunk, Constant, DebugInfo, Function, LString, LocalVariable, Upvalue};

pub(crate) fn sample_chunk() -> Chunk {
    let child = Function {
        source: LString::from_bytes(b"@child.lua".to_vec()),
        line_defined: 2,
        last_line_defined: 3,
        num_parameters: 1,
        is_vararg: 0,
        stack_size: 3,
        instructions: vec![0x0000_0000, 0x1234_0052],
        constants: vec![],
        upvalues: vec![],
        protos: vec![],
        debug: DebugInfo {
            line_info: vec![1],
            absolute_line_info: vec![],
            local_variables: vec![],
            upvalue_names: vec![],
        },
    };

    let main = Function {
        source: LString::from_bytes(b"@test.lua".to_vec()),
        line_defined: 1,
        last_line_defined: 9,
        num_parameters: 0,
        is_vararg: 1,
        stack_size: 4,
        instructions: vec![0x0000_0000, 0x0000_0003, 0x1234_0052],
        constants: vec![
            Constant {
                type_byte: 4,
                number: [0; 8],
                text: LString::from_bytes(b"hello".to_vec()),
            },
            Constant {
                type_byte: 3,
                number: [1, 2, 3, 4, 5, 6, 7, 8],
                text: LString::nil(),
            },
        ],
        upvalues: vec![
            Upvalue {
                in_stack: 1,
                index: 0,
                kind: 0,
            },
            Upvalue {
                in_stack: 0,
                index: 1,
                kind: 1,
            },
        ],
        protos: vec![child],
        debug: DebugInfo {
            line_info: vec![0, 1, 2],
            absolute_line_info: vec![(1, 7)],
            local_variables: vec![LocalVariable {
                name: LString::from_bytes(b"value".to_vec()),
                start_pc: 0,
                end_pc: 2,
            }],
            upvalue_names: vec![LString::from_bytes(b"up".to_vec())],
        },
    };

    Chunk { closure: 1, main }
}
