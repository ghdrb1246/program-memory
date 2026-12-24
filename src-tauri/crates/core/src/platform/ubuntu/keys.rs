//! 저장소 서명 키. 포맷하면 키 파일도 지워지므로 프로필에 내용을 담는다.

use base64::{Engine, engine::general_purpose::STANDARD};

const BEGIN: &str = "-----BEGIN PGP PUBLIC KEY BLOCK-----";
const END: &str = "-----END PGP PUBLIC KEY BLOCK-----";

/// 키 파일(텍스트 또는 바이너리)을 바이너리로 읽는다. 공개 키가 아니면 `None`.
pub fn decode(file: &[u8]) -> Option<Vec<u8>> {
    let bytes = match std::str::from_utf8(file) {
        Ok(text) if text.contains("-----BEGIN") => dearmor(text)?,
        _ => file.to_vec(),
    };
    is_public_key(&bytes).then_some(bytes)
}

/// 바이너리 키를 apt의 `Signed-By`에 넣을 수 있는 텍스트로 바꾼다.
pub fn armor(key: &[u8]) -> String {
    let encoded = STANDARD.encode(key);
    let lines: Vec<_> =
        encoded.as_bytes().chunks(64).map(|c| std::str::from_utf8(c).unwrap_or_default()).collect();
    let checksum = STANDARD.encode(&crc24(key).to_be_bytes()[1..]);
    format!("{BEGIN}\n\n{}\n={checksum}\n{END}\n", lines.join("\n"))
}

fn dearmor(text: &str) -> Option<Vec<u8>> {
    let mut key = Vec::new();
    for block in text.split(BEGIN).skip(1) {
        let block = block.split(END).next()?;
        // 머리말("Version: …")은 빈 줄에서 끝난다. deb822 안에서는 빈 줄을 "."으로 적는다.
        let mut lines = block.lines().skip(1).map(str::trim);
        let first = lines.by_ref().find(|l| !l.contains(':'))?;
        let body: String = std::iter::once(first)
            .chain(lines)
            .filter(|l| *l != "." && !l.starts_with('='))
            .collect();
        key.extend(STANDARD.decode(body).ok()?);
    }
    Some(key)
}

/// 첫 묶음의 종류가 공개 키(6)인지 본다. 비밀 키 파일을 프로필에 담지 않기 위해서다.
fn is_public_key(bytes: &[u8]) -> bool {
    bytes.first().is_some_and(|b| {
        let tag = if b & 0x40 != 0 { b & 0x3f } else { (b >> 2) & 0x0f };
        b & 0x80 != 0 && tag == 6
    })
}

/// OpenPGP(RFC 4880 6.1)의 검사값
fn crc24(bytes: &[u8]) -> u32 {
    let mut crc: u32 = 0x00b7_04ce;
    for byte in bytes {
        crc ^= u32::from(*byte) << 16;
        for _ in 0..8 {
            crc <<= 1;
            if crc & 0x0100_0000 != 0 {
                crc ^= 0x0186_4cfb;
            }
        }
    }
    crc & 0x00ff_ffff
}

#[cfg(test)]
mod tests {
    use super::*;

    const KEY: &[u8] = &[0x99, 1, 2, 3, 4, 5];

    #[test]
    fn text_and_binary_keys_give_the_same_result() {
        let text = armor(KEY);
        assert_eq!(decode(text.as_bytes()).unwrap(), KEY);
        assert_eq!(decode(KEY).unwrap(), KEY);
    }

    #[test]
    fn reads_headers_and_deb822_blank_lines() {
        let text = armor(KEY).replacen("\n\n", "\nVersion: GnuPG v2\n.\n", 1).replace('\n', "\n ");
        assert_eq!(decode(text.as_bytes()).unwrap(), KEY);
    }

    #[test]
    fn never_takes_a_private_key() {
        assert!(decode(&[0x95, 1, 2]).is_none());
        assert!(decode(b"-----BEGIN PGP PRIVATE KEY BLOCK-----\n\nlQ==\n").is_none());
        assert!(decode(b"").is_none());
    }

    #[test]
    fn checksum_matches_the_standard() {
        assert_eq!(crc24(b"123456789"), 0x0021_cf02);
    }
}
