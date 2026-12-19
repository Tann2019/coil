//! Random bytes from Linux: its `getrandom` in Rattle, and `/dev/urandom` under rustc, whose std can't make that call.

use std::io;

/// `count` bytes that are fit for keys and tokens. It gives an error, and never weaker bytes, if Linux gives none.
#[cfg(feature = "rattle")]
pub fn random_bytes(count: usize) -> io::Result<Vec<u8>> {
    const INTERRUPTED: isize = -4;

    let mut bytes = Vec::with_capacity(count);
    while bytes.len() < count {
        // `getrandom` requires a buffer that isn't empty, which is plain for one of a fixed size.
        let mut block = [0u8; 32];
        let answer = std::os::linux::getrandom(&mut block, 0);
        if answer == INTERRUPTED {
            continue;
        }
        if answer < 0 {
            return Err(io::Error::from_raw_os_error(answer.wrapping_neg() as i32));
        }
        // Linux may give fewer bytes than it was asked for, but never none or too many.
        match block.get(..answer as usize) {
            Some(part) if !part.is_empty() => {
                for byte in part {
                    if bytes.len() < count {
                        bytes.push(*byte);
                    }
                }
            }
            _ => return Err(io::Error::from(io::ErrorKind::UnexpectedEof)),
        }
    }
    Ok(bytes)
}

/// `count` bytes that are fit for keys and tokens. It gives an error, and never weaker bytes, if Linux gives none.
#[cfg(not(feature = "rattle"))]
pub fn random_bytes(count: usize) -> io::Result<Vec<u8>> {
    use std::io::Read;

    let mut bytes = vec![0u8; count];
    // `read_exact` goes on after a short read or an interruption.
    std::fs::File::open("/dev/urandom")?.read_exact(&mut bytes)?;
    Ok(bytes)
}
