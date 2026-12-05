use xxhash_rust::xxh3::{Xxh3, xxh3_64, xxh3_64_with_seed};

use crate::{Error, Result, format_error};

pub const DEFAULT_BLOCK_SIZE: usize = 256;

pub(crate) const HEADER_SIZE: usize = 21;

const MAGIC: [u8; 4] = [0x1B, 0x4D, 0x4C, 0x45];

const FALLBACK_KEY: u64 = 0x9E37_79B9_7F4A_7C15;

/// MLE 容器头部。
#[derive(Clone, Copy, Debug)]
struct Header {
    block_size: usize,
    block_count: usize,
    last_block_size: usize,
    key_seed: u64,
}

fn read_header(data: &[u8]) -> Result<Header> {
    if data.len() < HEADER_SIZE {
        return Err(format_error(format!(
            "MLE 容器长度不足 {HEADER_SIZE} 字节。"
        )));
    }

    if data[0..4] != MAGIC {
        return Err(format_error("MLE 容器签名不正确。"));
    }

    let block_size = usize::from(u16::from_le_bytes([data[5], data[6]]));
    let block_count_raw = i32::from_le_bytes([data[7], data[8], data[9], data[10]]);
    let last_block_size = usize::from(u16::from_le_bytes([data[11], data[12]]));
    let key_seed = u64::from_le_bytes([
        data[13], data[14], data[15], data[16], data[17], data[18], data[19], data[20],
    ]);

    if block_count_raw <= 0 {
        return Err(format_error(format!(
            "MLE 容器的块数量无效：{block_count_raw}。"
        )));
    }

    Ok(Header {
        block_size,
        block_count: block_count_raw as usize,
        last_block_size,
        key_seed,
    })
}

/// 解封 MLE 容器。
pub(crate) fn unwrap(data: &[u8], key: &[u8]) -> Result<Vec<u8>> {
    let header = read_header(data)?;

    if header.block_size == 0 || header.block_size > usize::from(u16::MAX) {
        return Err(format_error(format!(
            "MLE 容器的块大小无效：{}。",
            header.block_size
        )));
    }

    if header.last_block_size == 0 || header.last_block_size > header.block_size {
        return Err(format_error(format!(
            "MLE 容器的最后一块大小无效：{}。",
            header.last_block_size
        )));
    }

    let plain_length =
        (header.block_count - 1) as u64 * header.block_size as u64 + header.last_block_size as u64;
    let plain_length = usize::try_from(plain_length).map_err(|_| {
        format_error(format!(
            "MLE 容器声明的内容长度超出支持范围：{plain_length}。"
        ))
    })?;

    let cipher = &data[HEADER_SIZE..];
    if cipher.len() != plain_length {
        return Err(format_error(format!(
            "MLE 容器长度与头部声明不一致：实际 {} 字节，声明 {plain_length} 字节。",
            cipher.len()
        )));
    }

    let mut plain = vec![0u8; plain_length];
    decrypt(cipher, key, &mut plain, header.block_size, header.key_seed);
    Ok(plain)
}

/// 封装 MLE 容器。
pub(crate) fn wrap(
    plain: &[u8],
    key: &[u8],
    block_size: usize,
    key_seed: u64,
    version: u8,
) -> Result<Vec<u8>> {
    if plain.is_empty() {
        return Err(format_error("不能封装空数据。"));
    }

    if block_size == 0 || block_size > usize::from(u16::MAX) {
        return Err(Error::new(format!("块大小超出范围：{block_size}。")));
    }

    let block_count = plain.len().div_ceil(block_size);
    let block_count_i32 = i32::try_from(block_count)
        .map_err(|_| format_error(format!("块数量超出支持范围：{block_count}。")))?;
    let last_block_size = plain.len() - (block_count - 1) * block_size;

    let cipher = encrypt(plain, key, block_size, key_seed);
    let mut result = Vec::with_capacity(HEADER_SIZE + cipher.len());
    result.extend_from_slice(&MAGIC);
    result.push(version);
    result.extend_from_slice(&(block_size as u16).to_le_bytes());
    result.extend_from_slice(&block_count_i32.to_le_bytes());
    result.extend_from_slice(&(last_block_size as u16).to_le_bytes());
    result.extend_from_slice(&key_seed.to_le_bytes());
    result.extend_from_slice(&cipher);
    Ok(result)
}

fn decrypt(cipher: &[u8], key: &[u8], plain: &mut [u8], block_size: usize, key_seed: u64) {
    let block_hash_part_size = block_size.min(0x40);
    let total_block_count = cipher.len().div_ceil(block_size);
    let full_block_count = total_block_count - 1;

    let block_indices = compute_block_indices(full_block_count, key_seed, key);
    let mut block_keys = vec![0u64; total_block_count];
    block_keys[0] = derive_initial_key(key, key_seed);

    for index in 0..full_block_count {
        let offset = block_size * block_indices[index];
        block_keys[index + 1] = xxh3_64(&cipher[offset..offset + block_hash_part_size]);
    }

    for index in 0..total_block_count {
        let block_index = if index == full_block_count {
            full_block_count
        } else {
            block_indices[index]
        };
        let current_size = if index == full_block_count {
            cipher.len() - full_block_count * block_size
        } else {
            block_size
        };

        let mut block_key = block_keys[index];
        if block_key == 0 {
            block_key = FALLBACK_KEY;
        }

        xor_forward(
            &cipher[block_index * block_size..block_index * block_size + current_size],
            &mut plain[index * block_size..index * block_size + current_size],
            &mut block_key,
        );
    }
}

fn encrypt(plain: &[u8], key: &[u8], block_size: usize, key_seed: u64) -> Vec<u8> {
    let block_hash_part_size = block_size.min(0x40);
    let total_block_count = plain.len().div_ceil(block_size);
    let full_block_count = total_block_count - 1;

    let block_indices = compute_block_indices(full_block_count, key_seed, key);
    let mut block_key = derive_initial_key(key, key_seed);
    let mut cipher = vec![0u8; plain.len()];

    for index in 0..full_block_count {
        let destination = block_indices[index];
        xor_forward(
            &plain[index * block_size..(index + 1) * block_size],
            &mut cipher[destination * block_size..(destination + 1) * block_size],
            &mut block_key,
        );
        block_key = xxh3_64(
            &cipher[destination * block_size..destination * block_size + block_hash_part_size],
        );
    }

    let last_size = plain.len() - full_block_count * block_size;
    if last_size > 0 {
        xor_forward(
            &plain[full_block_count * block_size..],
            &mut cipher[full_block_count * block_size..],
            &mut block_key,
        );
    }

    cipher
}

fn derive_initial_key(key: &[u8], key_seed: u64) -> u64 {
    let mut hasher = Xxh3::new();
    hasher.update(key);
    hasher.update(&key_seed.to_le_bytes());
    hasher.digest()
}

fn compute_block_indices(size: usize, key_seed: u64, key: &[u8]) -> Vec<usize> {
    let mut indices: Vec<usize> = (0..size).collect();
    let mut state = xxh3_64_with_seed(key, key_seed);
    if state == 0 {
        state = FALLBACK_KEY;
    }

    for index in (1..size).rev() {
        let temporary = state ^ (state << 13) ^ ((state ^ (state << 13)) >> 7);
        state = temporary ^ (temporary << 17);

        let swap_index = (state % (index as u64 + 1)) as usize;
        indices.swap(swap_index, index);
    }

    indices
}

fn xor_forward(source: &[u8], destination: &mut [u8], block_key: &mut u64) {
    if *block_key == 0 {
        *block_key = FALLBACK_KEY;
    }

    let mut offset = 0;
    while offset < source.len() {
        let temporary = *block_key ^ (*block_key << 13) ^ ((*block_key ^ (*block_key << 13)) >> 7);
        *block_key = temporary ^ (temporary << 17);

        let chunk_size = (source.len() - offset).min(8);
        for chunk_offset in 0..chunk_size {
            destination[offset + chunk_offset] =
                source[offset + chunk_offset] ^ (*block_key >> (8 * chunk_offset)) as u8;
        }

        offset += 8;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::MLE_KEY;

    #[test]
    fn wrap_unwrap_roundtrip() {
        let lengths = [1, 2, 7, 63, 64, 65, 255, 256, 257, 511, 512, 513, 4096];
        let block_sizes = [1, 2, 7, 64, 256, 1000];
        let seeds = [0, 1, 0x0123_4567_89AB_CDEF, u64::MAX];

        for &length in &lengths {
            let plain: Vec<u8> = (0..length).map(|index| (index * 31) as u8).collect();
            for &block_size in &block_sizes {
                for &seed in &seeds {
                    let wrapped = wrap(&plain, &MLE_KEY, block_size, seed, 1).unwrap();
                    let unwrapped = unwrap(&wrapped, &MLE_KEY).unwrap();
                    assert_eq!(unwrapped, plain, "长度 {length}，块大小 {block_size}");
                }
            }
        }
    }

    #[test]
    fn rejects_empty_input() {
        assert!(wrap(&[], &MLE_KEY, 256, 0, 1).is_err());
    }

    #[test]
    fn rejects_bad_magic() {
        assert!(unwrap(b"not-mle-data-that-is-long-enough", &MLE_KEY).is_err());
    }
}
