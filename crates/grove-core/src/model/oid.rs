//! Compact Git object identifier supporting both SHA-1 (20 bytes) and SHA-256 (32 bytes).

use std::cmp::Ordering;
use std::fmt;
use std::hash::{Hash, Hasher};
use std::str::FromStr;

use serde::{Deserialize, Deserializer, Serialize, Serializer};

use crate::error::{Error, Result};

/// Fixed-capacity, stack-allocated Git object ID (20-byte SHA-1 or 32-byte SHA-256).
#[derive(Clone, Copy)]
pub struct CommitId {
    bytes: [u8; 32],
    len: u8,
}

impl CommitId {
    pub const SHA1_LEN: usize = 20;
    pub const SHA256_LEN: usize = 32;

    /// Construct a `CommitId` from raw OID bytes (must be 20 or 32 bytes).
    pub fn from_bytes(raw: &[u8]) -> Result<Self> {
        if raw.len() != Self::SHA1_LEN && raw.len() != Self::SHA256_LEN {
            return Err(Error::Storage {
                message: format!("invalid OID byte length {}; expected 20 or 32", raw.len()),
            });
        }
        let mut bytes = [0u8; 32];
        bytes[..raw.len()].copy_from_slice(raw);
        Ok(Self {
            bytes,
            len: raw.len() as u8,
        })
    }

    /// Parse a full 40-char (SHA-1) or 64-char (SHA-256) hexadecimal string.
    pub fn from_hex(hex: &str) -> Result<Self> {
        let trimmed = hex.trim();
        if trimmed.len() != Self::SHA1_LEN * 2 && trimmed.len() != Self::SHA256_LEN * 2 {
            return Err(Error::Config {
                message: format!("invalid hex OID length {}", trimmed.len()),
            });
        }
        let byte_len = trimmed.len() / 2;
        let mut bytes = [0u8; 32];
        for (i, slot) in bytes.iter_mut().take(byte_len).enumerate() {
            let hi = decode_nibble(trimmed.as_bytes()[i * 2]).ok_or_else(|| Error::Config {
                message: format!("invalid hex character in OID `{trimmed}`"),
            })?;
            let lo = decode_nibble(trimmed.as_bytes()[i * 2 + 1]).ok_or_else(|| Error::Config {
                message: format!("invalid hex character in OID `{trimmed}`"),
            })?;
            *slot = (hi << 4) | lo;
        }
        Ok(Self {
            bytes,
            len: byte_len as u8,
        })
    }

    #[inline]
    pub fn as_bytes(&self) -> &[u8] {
        &self.bytes[..self.len as usize]
    }

    #[inline]
    pub const fn byte_len(&self) -> usize {
        self.len as usize
    }

    /// Full lowercase hexadecimal representation.
    pub fn to_hex(&self) -> String {
        encode_hex(self.as_bytes())
    }

    /// Abbreviated 7-character lowercase hexadecimal representation.
    pub fn short_hex(&self) -> String {
        let mut out = String::with_capacity(8);
        for &b in self.as_bytes().iter().take(4) {
            out.push(HEX_CHARS[(b >> 4) as usize] as char);
            out.push(HEX_CHARS[(b & 0x0f) as usize] as char);
        }
        out.truncate(7);
        out
    }
}

const HEX_CHARS: &[u8; 16] = b"0123456789abcdef";

fn decode_nibble(b: u8) -> Option<u8> {
    match b {
        b'0'..=b'9' => Some(b - b'0'),
        b'a'..=b'f' => Some(b - b'a' + 10),
        b'A'..=b'F' => Some(b - b'A' + 10),
        _ => None,
    }
}

fn encode_hex(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len() * 2);
    for &b in bytes {
        out.push(HEX_CHARS[(b >> 4) as usize] as char);
        out.push(HEX_CHARS[(b & 0x0f) as usize] as char);
    }
    out
}

impl PartialEq for CommitId {
    fn eq(&self, other: &Self) -> bool {
        self.as_bytes() == other.as_bytes()
    }
}

impl Eq for CommitId {}

impl PartialOrd for CommitId {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for CommitId {
    fn cmp(&self, other: &Self) -> Ordering {
        self.as_bytes().cmp(other.as_bytes())
    }
}

impl Hash for CommitId {
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.as_bytes().hash(state);
    }
}

impl fmt::Display for CommitId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.to_hex())
    }
}

impl fmt::Debug for CommitId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "CommitId({})", self.short_hex())
    }
}

impl FromStr for CommitId {
    type Err = Error;

    fn from_str(s: &str) -> Result<Self> {
        Self::from_hex(s)
    }
}

impl Serialize for CommitId {
    fn serialize<S: Serializer>(&self, serializer: S) -> std::result::Result<S::Ok, S::Error> {
        serializer.serialize_str(&self.to_hex())
    }
}

impl<'de> Deserialize<'de> for CommitId {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> std::result::Result<Self, D::Error> {
        let s = String::deserialize(deserializer)?;
        Self::from_hex(&s).map_err(serde::de::Error::custom)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trips_sha1_and_sha256_hex() {
        let hex1 = "0123456789abcdef0123456789abcdef01234567";
        let id1 = CommitId::from_hex(hex1).unwrap();
        assert_eq!(id1.byte_len(), 20);
        assert_eq!(id1.to_hex(), hex1);
        assert_eq!(id1.short_hex(), "0123456");

        let hex2 = "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";
        let id2 = CommitId::from_hex(hex2).unwrap();
        assert_eq!(id2.byte_len(), 32);
        assert_eq!(id2.to_hex(), hex2);
    }
}
