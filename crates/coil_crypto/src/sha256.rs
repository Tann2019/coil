//! SHA-256 (FIPS 180-4), HMAC (RFC 2104) and PBKDF2 (RFC 8018). Words wrap, as the standard says.

/// The hash of everything before the current block.
type State = [u32; 8];
/// 64 bytes, as big-endian words.
type Block = [u32; 16];

const BLOCK_BYTES: usize = 64;

const START: State = [
    0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c, 0x1f83d9ab, 0x5be0cd19,
];

static ROUND_WORDS: [u32; 64] = [
    0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4, 0xab1c5ed5, //
    0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe, 0x9bdc06a7, 0xc19bf174, //
    0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f, 0x4a7484aa, 0x5cb0a9dc, 0x76f988da, //
    0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7, 0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967, //
    0x27b70a85, 0x2e1b2138, 0x4d2c6dfc, 0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85, //
    0xa2bfe8a1, 0xa81a664b, 0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070, //
    0x19a4c116, 0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3, //
    0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7, 0xc67178f2,
];

pub fn sha256(data: &[u8]) -> [u8; 32] {
    to_bytes(&finish(&START, 0, data))
}

pub fn hmac_sha256(key: &[u8], data: &[u8]) -> [u8; 32] {
    to_bytes(&Keyed::new(key).sign(data))
}

/// The first 32 bytes of PBKDF2-HMAC-SHA256. 0 rounds count as 1.
pub fn pbkdf2_sha256(password: &[u8], salt: &[u8], rounds: u32) -> [u8; 32] {
    let keyed = Keyed::new(password);
    let mut first = Vec::with_capacity(salt.len().saturating_add(4));
    first.extend_from_slice(salt);
    first.extend_from_slice(&[0, 0, 0, 1]);

    let mut last = keyed.sign(&first);
    let mut total = last;
    for _ in 1..rounds {
        last = keyed.sign_state(&last);
        for i in 0..8 {
            total[i] ^= last[i];
        }
    }
    to_bytes(&total)
}

/// An HMAC that has read its key, so each message skips two of its blocks.
struct Keyed {
    inner: State,
    outer: State,
}

impl Keyed {
    fn new(key: &[u8]) -> Keyed {
        let mut padded = [0u8; BLOCK_BYTES];
        if key.len() > BLOCK_BYTES {
            copy_to(&mut padded, &sha256(key));
        } else {
            copy_to(&mut padded, key);
        }
        Keyed { inner: after_key(&padded, 0x36), outer: after_key(&padded, 0x5c) }
    }

    fn sign(&self, data: &[u8]) -> State {
        self.close(&finish(&self.inner, BLOCK_BYTES as u64, data))
    }

    /// `sign` for a message that is itself a hash.
    fn sign_state(&self, data: &State) -> State {
        let mut inner = self.inner;
        compress(&mut inner, &last_block(data));
        self.close(&inner)
    }

    fn close(&self, inner: &State) -> State {
        let mut outer = self.outer;
        compress(&mut outer, &last_block(inner));
        outer
    }
}

fn after_key(key: &[u8; BLOCK_BYTES], pad: u8) -> State {
    let mut padded = [0u8; BLOCK_BYTES];
    for i in 0..BLOCK_BYTES {
        padded[i] = key[i] ^ pad;
    }
    let mut state = START;
    compress(&mut state, &to_words(&padded));
    state
}

/// The second and last block of a message of 64 bytes and a hash.
fn last_block(hash: &State) -> Block {
    let mut block = [0u32; 16];
    for i in 0..8 {
        block[i] = hash[i];
    }
    block[8] = 0x8000_0000;
    block[15] = (64 + 32) * 8;
    block
}

/// Hashes `data`, which comes after `before` bytes that `start` has read already.
fn finish(start: &State, before: u64, data: &[u8]) -> State {
    let mut state = *start;
    let (blocks, rest) = data.as_chunks::<BLOCK_BYTES>();
    for block in blocks {
        compress(&mut state, &to_words(block));
    }

    let mut last = [0u8; BLOCK_BYTES];
    copy_to(&mut last, rest);
    // `rest` is shorter than a block, so there is always room for this byte.
    if let Some(end) = last.get_mut(rest.len()) {
        *end = 0x80;
    }
    let mut words = to_words(&last);
    if rest.len() >= BLOCK_BYTES - 8 {
        compress(&mut state, &words);
        words = [0; 16];
    }
    let bits = before.wrapping_add(data.len() as u64).wrapping_mul(8);
    words[14] = (bits >> 32) as u32;
    words[15] = bits as u32;
    compress(&mut state, &words);
    state
}

fn compress(state: &mut State, block: &Block) {
    let mut words = [0u32; 64];
    for i in 0..16 {
        words[i] = block[i];
    }
    for i in 16..64 {
        let (x, y) = (words[i - 15], words[i - 2]);
        let small0 = x.rotate_right(7) ^ x.rotate_right(18) ^ (x >> 3);
        let small1 = y.rotate_right(17) ^ y.rotate_right(19) ^ (y >> 10);
        words[i] = words[i - 16].wrapping_add(small0).wrapping_add(words[i - 7]).wrapping_add(small1);
    }

    let [mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut h] = *state;
    for i in 0..64 {
        let big1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
        let choice = (e & f) ^ (!e & g);
        let one = h.wrapping_add(big1).wrapping_add(choice).wrapping_add(ROUND_WORDS[i]).wrapping_add(words[i]);
        let big0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
        let majority = (a & b) ^ (a & c) ^ (b & c);
        let two = big0.wrapping_add(majority);
        h = g;
        g = f;
        f = e;
        e = d.wrapping_add(one);
        d = c;
        c = b;
        b = a;
        a = one.wrapping_add(two);
    }

    let mixed = [a, b, c, d, e, f, g, h];
    for i in 0..8 {
        state[i] = state[i].wrapping_add(mixed[i]);
    }
}

fn to_words(bytes: &[u8; BLOCK_BYTES]) -> Block {
    let mut words = [0u32; 16];
    for i in 0..16 {
        words[i] = u32::from_be_bytes([bytes[4 * i], bytes[4 * i + 1], bytes[4 * i + 2], bytes[4 * i + 3]]);
    }
    words
}

fn to_bytes(state: &State) -> [u8; 32] {
    let mut bytes = [0u8; 32];
    for i in 0..8 {
        let word = state[i].to_be_bytes();
        for j in 0..4 {
            bytes[4 * i + j] = word[j];
        }
    }
    bytes
}

/// Copies as much as fits to the start of `block`.
fn copy_to(block: &mut [u8; BLOCK_BYTES], bytes: &[u8]) {
    for (to, from) in block.iter_mut().zip(bytes.iter()) {
        *to = *from;
    }
}
