/// 游戏字节码在去除外层容器后的内存表示。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Chunk {
    /// 闭包类型字节。位于游戏字节码主体首位，编解码时原样保留。
    pub closure: u8,
    pub main: Function,
}

/// 游戏字节码中的函数。
///
/// 指令使用标准 Lua 5.4 编号；读写时在标准编号与游戏存储编号之间转换。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Function {
    pub source: LString,
    pub line_defined: u64,
    pub last_line_defined: u64,
    pub num_parameters: u8,
    /// 是否接受可变参数。非零表示接受。
    pub is_vararg: u8,
    /// 最大栈大小。在游戏格式中位于上值列表之后。
    pub stack_size: u8,
    pub instructions: Vec<u32>,
    pub constants: Vec<Constant>,
    pub upvalues: Vec<Upvalue>,
    pub protos: Vec<Function>,
    pub debug: DebugInfo,
}

/// 常量表中的一项。
///
/// 类型字节的低六位为 3 或 19 时是数字，为 4 或 20 时是字符串。
/// 数字常量保留八字节原始表示，避免浮点数重新格式化造成差异。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Constant {
    pub type_byte: u8,
    pub number: [u8; 8],
    pub text: LString,
}

impl Constant {
    pub fn is_string(&self) -> bool {
        matches!(self.type_byte & 0x3F, 4 | 20)
    }

    pub fn is_number(&self) -> bool {
        matches!(self.type_byte & 0x3F, 3 | 19)
    }
}

/// 上值描述。三个字节依次表示是否位于栈中、索引和种类。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Upvalue {
    pub in_stack: u8,
    pub index: u8,
    pub kind: u8,
}

/// 函数调试信息。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct DebugInfo {
    /// 每条指令对应一个字节的行号增量。不含行信息时为空。
    pub line_info: Vec<u8>,
    /// 绝对行号信息，用于修正行号增量无法表示的位置。
    pub absolute_line_info: Vec<(u64, u64)>,
    pub local_variables: Vec<LocalVariable>,
    pub upvalue_names: Vec<LString>,
}

/// 局部变量。作用域以指令下标表示，区间为左闭右开。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct LocalVariable {
    pub name: LString,
    pub start_pc: u64,
    pub end_pc: u64,
}

/// 游戏字节码中的字符串。
///
/// 存储长度包含末尾终止字节：0 表示不存在，1 表示空字符串，
/// 其余为内容长度加一。保留原始长度可以区分不存在的字符串与空字符串。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct LString {
    pub size: u64,
    pub bytes: Vec<u8>,
}

impl LString {
    pub fn nil() -> Self {
        Self::default()
    }

    pub fn empty() -> Self {
        Self {
            size: 1,
            bytes: Vec::new(),
        }
    }

    pub fn from_bytes(bytes: Vec<u8>) -> Self {
        let size = if bytes.is_empty() {
            1
        } else {
            bytes.len() as u64 + 1
        };

        Self { size, bytes }
    }

    pub fn is_nil(&self) -> bool {
        self.size == 0
    }
}

const OPCODE_COUNT: usize = 83;

/// 游戏存储编号到标准 Lua 5.4 编号的映射。
pub(crate) const STORED_TO_STANDARD: [u8; OPCODE_COUNT] = [
    0, 66, 70, 55, 20, 17, 73, 28, 46, 68, 52, 42, 43, 19, 77, 21, 35, 81, 8, 13, 7, 18, 79, 6, 59,
    60, 67, 64, 10, 24, 39, 34, 31, 53, 75, 58, 37, 3, 26, 72, 5, 51, 23, 9, 74, 76, 36, 71, 63,
    56, 65, 25, 57, 62, 22, 32, 12, 40, 33, 38, 2, 47, 44, 69, 1, 49, 48, 50, 30, 45, 27, 78, 16,
    80, 11, 54, 4, 41, 15, 14, 61, 29, 82,
];

/// 标准编号到游戏存储编号的映射。
pub(crate) const STANDARD_TO_STORED: [u8; OPCODE_COUNT] = invert(STORED_TO_STANDARD);

const fn invert(map: [u8; OPCODE_COUNT]) -> [u8; OPCODE_COUNT] {
    let mut result = [0u8; OPCODE_COUNT];
    let mut stored = 0;

    while stored < OPCODE_COUNT {
        result[map[stored] as usize] = stored as u8;
        stored += 1;
    }

    result
}

pub(crate) fn to_standard(word: u32) -> u32 {
    (word & !0x7F) | u32::from(STORED_TO_STANDARD[(word & 0x7F) as usize])
}

pub(crate) fn to_stored(word: u32) -> u32 {
    (word & !0x7F) | u32::from(STANDARD_TO_STORED[(word & 0x7F) as usize])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn opcode_map_is_a_permutation() {
        let mut seen = [false; OPCODE_COUNT];

        for &standard in &STORED_TO_STANDARD {
            let index = usize::from(standard);
            assert!(index < OPCODE_COUNT);
            assert!(!seen[index]);
            seen[index] = true;
        }

        assert!(seen.iter().all(|&value| value));

        for stored in 0..OPCODE_COUNT {
            assert_eq!(
                usize::from(STANDARD_TO_STORED[usize::from(STORED_TO_STANDARD[stored])]),
                stored
            );
        }
    }
}
