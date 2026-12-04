//! CRC-32/BZIP2, the `crc32b` hash PHP's `hash('crc32b')` computes.
//!
//! Upstream Laravel Sanctum appends a crc32b checksum to every token
//! secret, so a truncated or mistyped token is recognisable at a
//! glance. The checksum is not a secret and is not verified on
//! lookup (the stored SHA-256 hash is the check) — it only helps a
//! human spot a bad token. No new dependency: the input is a short
//! string, so a bit-by-bit loop is fast enough.

/// The crc32b checksum of `data`, as 8 lowercase hex characters.
pub(crate) fn crc32b_hex(data: &str) -> String {
    let mut crc: u32 = 0xFFFF_FFFF;
    for byte in data.as_bytes() {
        crc ^= (*byte as u32) << 24;
        for _ in 0..8 {
            crc = if crc & 0x8000_0000 != 0 {
                (crc << 1) ^ 0x04C1_1DB7
            } else {
                crc << 1
            };
        }
    }
    format!("{:08x}", crc ^ 0xFFFF_FFFF)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn known_vectors() {
        // The standard crc32b check values.
        assert_eq!(crc32b_hex(""), "00000000");
        assert_eq!(crc32b_hex("123456789"), "fc891918");
        assert_eq!(crc32b_hex("hello"), "1931653d");
    }

    #[test]
    fn checksum_is_8_lowercase_hex() {
        let sum = crc32b_hex("some-token-secret");
        assert_eq!(sum.len(), 8);
        assert!(sum.chars().all(|c| c.is_ascii_hexdigit()));
        assert_eq!(sum, sum.to_lowercase());
    }
}
