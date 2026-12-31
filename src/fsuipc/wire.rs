//! The requests FSUIPC reads in shared memory, and the answers it writes in their place.
//!
//! A read request is four little-endian 32-bit words (kind, offset, length, a tag FSUIPC
//! leaves alone) followed by room for the value. A zero word ends the list.

use super::Error;

/// Size of the shared memory, set by FSUIPC.
pub const BUFFER_LEN: usize = 64 * 1024;

const READ: u32 = 1;
const END: u32 = 0;
const HEADER_LEN: usize = 16;

/// A range of FSUIPC's memory to read.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Range {
    pub offset: u16,
    pub len: usize,
}

/// Writes the requests for `ranges` at the start of `buffer`.
///
/// # Panics
/// When the requests do not fit in `buffer`.
pub fn encode(ranges: &[Range], buffer: &mut [u8]) {
    let mut at = 0;
    for (tag, range) in ranges.iter().enumerate() {
        for word in [READ, u32::from(range.offset), range.len as u32, tag as u32] {
            put(buffer, &mut at, word);
        }
        // Cleared, so that an offset FSUIPC does not fill reads as zero.
        buffer[at..at + range.len].fill(0);
        at += range.len;
    }
    put(buffer, &mut at, END);
}

/// Reads back the values of `ranges` once FSUIPC has answered in `buffer`.
///
/// # Errors
/// [`Error::BadAnswer`] when `buffer` no longer holds these requests.
pub fn decode(ranges: &[Range], buffer: &[u8]) -> Result<Vec<Vec<u8>>, Error> {
    let mut at = 0;
    let mut values = Vec::with_capacity(ranges.len());
    for range in ranges {
        let end = at + HEADER_LEN + range.len;
        let request = buffer.get(at..end).ok_or(Error::BadAnswer)?;
        if word(request, 0) != READ || word(request, 1) != u32::from(range.offset) || word(request, 2) != range.len as u32 {
            return Err(Error::BadAnswer);
        }
        values.push(request[HEADER_LEN..].to_vec());
        at = end;
    }
    Ok(values)
}

fn put(buffer: &mut [u8], at: &mut usize, word: u32) {
    buffer[*at..*at + 4].copy_from_slice(&word.to_le_bytes());
    *at += 4;
}

fn word(bytes: &[u8], index: usize) -> u32 {
    let at = index * 4;
    u32::from_le_bytes([bytes[at], bytes[at + 1], bytes[at + 2], bytes[at + 3]])
}

#[cfg(test)]
mod tests {
    use super::*;

    const RANGES: [Range; 2] = [Range { offset: 0x0366, len: 2 }, Range { offset: 0x6137, len: 5 }];

    #[test]
    fn writes_requests_as_fsuipc_expects_them() {
        let mut buffer = [0xAA; 64];
        encode(&RANGES, &mut buffer);
        #[rustfmt::skip]
        let expected = [
            1, 0, 0, 0,  0x66, 0x03, 0, 0,  2, 0, 0, 0,  0, 0, 0, 0,  0, 0,
            1, 0, 0, 0,  0x37, 0x61, 0, 0,  5, 0, 0, 0,  1, 0, 0, 0,  0, 0, 0, 0, 0,
            0, 0, 0, 0,
        ];
        assert_eq!(buffer[..expected.len()], expected);
    }

    #[test]
    fn reads_the_values_written_in_place() {
        let mut buffer = [0; 64];
        encode(&RANGES, &mut buffer);
        buffer[16] = 1;
        buffer[34..38].copy_from_slice(b"LFPG");
        assert_eq!(decode(&RANGES, &buffer), Ok(vec![vec![1, 0], b"LFPG\0".to_vec()]));
    }

    #[test]
    fn refuses_an_answer_to_something_else() {
        let mut buffer = [0; 64];
        encode(&RANGES, &mut buffer);
        buffer[4] = 0x70;
        assert_eq!(decode(&RANGES, &buffer), Err(Error::BadAnswer));
        assert_eq!(decode(&RANGES, &[0; 8]), Err(Error::BadAnswer));
    }
}
