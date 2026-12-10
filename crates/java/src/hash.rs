const DEFAULT_CAPACITY: usize = 16;

pub fn string_hash(text: &str) -> i32 {
    let mut chunks = text.as_bytes().chunks_exact(4);
    let mut hash = 0i32;
    for chunk in &mut chunks {
        let [a, b, c, d] = [chunk[0], chunk[1], chunk[2], chunk[3]].map(i32::from);
        if (a | b | c | d) >= 0x80 {
            return utf16_hash(text);
        }
        let packed = a.wrapping_mul(29_791).wrapping_add(b.wrapping_mul(961)).wrapping_add(c.wrapping_mul(31)).wrapping_add(d);
        hash = hash.wrapping_mul(923_521).wrapping_add(packed);
    }
    for &byte in chunks.remainder() {
        if byte >= 0x80 {
            return utf16_hash(text);
        }
        hash = hash.wrapping_mul(31).wrapping_add(i32::from(byte));
    }
    hash
}

fn utf16_hash(text: &str) -> i32 {
    text.encode_utf16().fold(0i32, |hash, unit| hash.wrapping_mul(31).wrapping_add(i32::from(unit)))
}

pub fn identifier_hash(id: &str) -> i32 {
    let (namespace, path) = id.split_once(':').unwrap_or(("minecraft", id));
    string_hash(namespace).wrapping_mul(31).wrapping_add(string_hash(path))
}

pub fn block_pos_hash([x, y, z]: [i32; 3]) -> i32 {
    y.wrapping_add(z.wrapping_mul(31)).wrapping_mul(31).wrapping_add(x)
}

pub fn uuid_hash(uuid: u128) -> i32 {
    let mixed = (uuid >> 64) as u64 ^ uuid as u64;
    ((mixed >> 32) as i32) ^ (mixed as i32)
}

pub fn hash_map_order(hashes: &[i32]) -> Vec<usize> {
    hash_map_order_in(hashes, grown_capacity(DEFAULT_CAPACITY, hashes.len()))
}

pub fn hash_map_order_of<const N: usize>(hashes: [i32; N]) -> [usize; N] {
    let capacity = grown_capacity(DEFAULT_CAPACITY, N);
    let mut order: [usize; N] = std::array::from_fn(|index| index);
    order.sort_by_key(|&index| hash_bucket(hashes[index], capacity));
    order
}

pub fn hash_map_order_in(hashes: &[i32], capacity: usize) -> Vec<usize> {
    let mut order: Vec<usize> = (0..hashes.len()).collect();
    order.sort_by_key(|&index| hash_bucket(hashes[index], capacity));
    order
}

pub fn hash_bucket(hash: i32, capacity: usize) -> usize {
    let hash = hash as u32;
    (hash ^ (hash >> 16)) as usize & (capacity - 1)
}

pub fn grown_capacity(capacity: usize, size: usize) -> usize {
    let mut capacity = capacity;
    while size > capacity * 3 / 4 {
        capacity *= 2;
    }
    capacity
}

pub fn copied_capacity(size: usize) -> usize {
    if size == 0 {
        return DEFAULT_CAPACITY;
    }
    (size * 4).div_ceil(3).next_power_of_two()
}

pub fn sized_capacity(initial: usize) -> usize {
    initial.next_power_of_two()
}

pub fn new_set_capacity() -> usize {
    DEFAULT_CAPACITY
}

pub fn collection_set_capacity(size: usize) -> usize {
    copied_capacity(size.max(DEFAULT_CAPACITY * 3 / 4))
}
