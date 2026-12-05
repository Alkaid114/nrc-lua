//! 《洛克王国：世界》Lua 字节码编码库。
//!
//! 输入为标准 Lua 5.4 字节码，输出为游戏使用的字节码主体或 MLE 容器。

mod byte_buffer;
mod bytecode;
mod mle;
mod nrc;
mod standard;

use std::fmt;

pub use bytecode::{Chunk, Constant, DebugInfo, Function, LString, LocalVariable, Upvalue};
pub use mle::DEFAULT_BLOCK_SIZE;

/// 当前对应的游戏版本号。
pub const GAME_VERSION: &str = "";

/// MLE 容器密钥，取自游戏的脚本解密实现。
pub const MLE_KEY: [u8; 32] = [
    0x3B, 0x28, 0x4C, 0x60, 0xBA, 0x38, 0x91, 0x46, 0x34, 0x2C, 0x51, 0xAC, 0x6B, 0x8D, 0xC6, 0xB1,
    0xDE, 0x36, 0xEE, 0xAF, 0xA7, 0x53, 0xA9, 0xFB, 0xAD, 0x0D, 0x06, 0x53, 0x40, 0x8A, 0xC3, 0xB2,
];

/// 库错误。
#[derive(Debug)]
pub struct Error(String);

impl Error {
    pub fn new(message: impl Into<String>) -> Self {
        Self(message.into())
    }
}

impl fmt::Display for Error {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.0)
    }
}

impl std::error::Error for Error {}

pub type Result<T> = std::result::Result<T, Error>;

pub(crate) fn format_error(message: impl Into<String>) -> Error {
    Error::new(message)
}

/// MLE 封装参数。
#[derive(Clone, Copy, Debug)]
pub struct MleOptions {
    pub block_size: usize,
    pub seed: u64,
    pub version: u8,
}

/// 输出容器描述。
#[derive(Clone, Copy, Debug)]
pub enum ContainerInfo {
    Mle {
        version: u8,
        block_size: usize,
        block_count: usize,
        key_seed: u64,
    },
    NrcBody,
}

impl ContainerInfo {
    pub fn describe(&self) -> String {
        match self {
            Self::Mle {
                version,
                block_size,
                block_count,
                key_seed,
            } => format!(
                "MLE v{version}，块大小 {block_size}，块数量 {block_count}，种子 0x{key_seed:016X}"
            ),
            Self::NrcBody => "裸游戏字节码".to_owned(),
        }
    }
}

/// 将标准 Lua 5.4 字节码编码为 MLE 容器。
pub fn encode_mle(standard: &[u8], options: MleOptions) -> Result<(Vec<u8>, ContainerInfo)> {
    let (_, body) = parse_and_encode(standard)?;
    let wrapped = mle::wrap(
        &body,
        &MLE_KEY,
        options.block_size,
        options.seed,
        options.version,
    )?;

    let roundtrip = mle::unwrap(&wrapped, &MLE_KEY)?;
    if roundtrip != body {
        return Err(format_error("MLE 容器往返校验失败。"));
    }

    let block_count = body.len().div_ceil(options.block_size);
    Ok((
        wrapped,
        ContainerInfo::Mle {
            version: options.version,
            block_size: options.block_size,
            block_count,
            key_seed: options.seed,
        },
    ))
}

/// 将标准 Lua 5.4 字节码编码为裸游戏字节码主体。
pub fn encode_body(standard: &[u8]) -> Result<Vec<u8>> {
    Ok(parse_and_encode(standard)?.1)
}

fn parse_and_encode(standard: &[u8]) -> Result<(Chunk, Vec<u8>)> {
    let chunk = standard::parse(standard)?;
    let body = nrc::encode(&chunk);

    let roundtrip = nrc::decode(&body)?;
    if roundtrip != chunk {
        return Err(format_error("字节码往返校验失败。"));
    }

    Ok((chunk, body))
}

#[cfg(test)]
mod test_support;
