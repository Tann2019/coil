//! Random bytes from Linux: its `getrandom` in Rattle, and `/dev/urandom` under rustc, whose std can't make that call.

use std::io;

/// `count` bytes that are fit for keys and tokens. It gives an error, and never weaker bytes, if Linux gives none.
pub fn random_bytes(count: usize) -> io::Result<Vec<u8>> {
    let mut bytes = vec![0u8; count];
    fill(&mut bytes)?;
    Ok(bytes)
}

#[cfg(feature = "rattle")]
fn fill(bytes: &mut [u8]) -> io::Result<()> {
    const INTERRUPTED: isize = -4;

    let mut filled = 0usize;
    while filled < bytes.len() {
        let Some(rest) = bytes.get_mut(filled..) else {
            return Err(io::Error::from(io::ErrorKind::UnexpectedEof));
        };
        let room = rest.len();
        let answer = std::os::linux::getrandom(rest, 0);
        if answer == INTERRUPTED {
            continue;
        }
        if answer < 0 {
            return Err(io::Error::from_raw_os_error(answer.wrapping_neg() as i32));
        }
        let got = answer as usize;
        // Linux never answers so, but 0 would loop forever here, and too many would leave zeros in the result.
        if got == 0 || got > room {
            return Err(io::Error::from(io::ErrorKind::UnexpectedEof));
        }
        filled = filled.saturating_add(got);
    }
    Ok(())
}

#[cfg(not(feature = "rattle"))]
fn fill(bytes: &mut [u8]) -> io::Result<()> {
    use std::io::Read;

    if bytes.is_empty() {
        return Ok(());
    }
    // `read_exact` goes on after a short read or an interruption.
    std::fs::File::open("/dev/urandom")?.read_exact(bytes)
}
