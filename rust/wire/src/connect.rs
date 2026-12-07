//! The connect string: one line that adds a device on B (connect-string spec §5). A's 「复制连接串」 and
//! `rapp connect` write it; B's `add_connect` reads it.
//!
//! `rapp-connect:` then lowercase base32 of: version (1 byte) | length of what follows the salt (2, big
//! endian) | salt (16) | AES-256-GCM ciphertext and tag. The key comes from the salt, which is in the
//! string: this keeps the password from being read at a glance and tells a cut or altered string. It does
//! NOT protect it from whoever holds the whole string, who can log in as if told the password.

use std::fmt;
use std::net::SocketAddr;

use ring::aead::{Aad, LessSafeKey, Nonce, UnboundKey, AES_256_GCM, NONCE_LEN};
use ring::hkdf::{Salt, HKDF_SHA256};
use ring::rand::{SecureRandom, SystemRandom};
use serde::{Deserialize, Serialize};

pub const PREFIX: &str = "rapp-connect:";
/// How many addresses a string carries; the rest are left out.
pub const MAX_ADDRS: usize = 8;

const VERSION: u8 = 1;
const HEAD: usize = 3;
const SALT: usize = 16;

/// What a connect string says. No `Debug` on purpose: it holds the password.
pub struct Connect {
    pub name: String,
    pub id: String,
    pub addrs: Vec<SocketAddr>,
    pub password: String,
}

/// Why a text is no connect string. The words are what B's app matches on; they never quote the text.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ConnectError {
    Missing,
    Incomplete,
    TooNew,
}

impl fmt::Display for ConnectError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            ConnectError::Missing => "no connect string",
            ConnectError::Incomplete => "connect string incomplete",
            ConnectError::TooNew => "connect string too new",
        })
    }
}

impl std::error::Error for ConnectError {}

#[derive(Serialize, Deserialize)]
struct Body {
    n: String,
    i: String,
    a: Vec<SocketAddr>,
    p: String,
}

fn sealing_key(salt: &[u8]) -> LessSafeKey {
    let prk = Salt::new(HKDF_SHA256, salt).extract(b"");
    let okm = prk.expand(&[b"rapp connect/1"], &AES_256_GCM).expect("AES-256 key length");
    LessSafeKey::new(UnboundKey::from(okm))
}

/// Each salt, so each key, seals one string only: the nonce need not vary.
fn nonce() -> Nonce {
    Nonce::assume_unique_for_key([0; NONCE_LEN])
}

fn aad(head: &[u8]) -> Aad<Vec<u8>> {
    Aad::from([PREFIX.as_bytes(), head].concat())
}

/// Blanks and the invisible characters chat apps put into long words.
fn is_filler(c: char) -> bool {
    c.is_whitespace() || matches!(c, '\u{200b}'..='\u{200d}' | '\u{2060}' | '\u{feff}' | '\u{ad}')
}

/// Base32 characters that hold `bytes` bytes.
fn chars_for(bytes: usize) -> usize {
    (bytes * 8).div_ceil(5)
}

impl Connect {
    pub fn encode(&self) -> String {
        let mut salt = [0u8; SALT];
        SystemRandom::new().fill(&mut salt).expect("system RNG");
        self.encode_with(salt)
    }

    fn encode_with(&self, salt: [u8; SALT]) -> String {
        let body = Body {
            n: self.name.clone(),
            i: self.id.clone(),
            a: self.addrs.iter().take(MAX_ADDRS).copied().collect(),
            p: self.password.clone(),
        };
        let mut sealed = serde_json::to_vec(&body).expect("plain strings");
        let len = u16::try_from(sealed.len() + AES_256_GCM.tag_len()).expect("a name and a password fit 64 KiB");
        let [hi, lo] = len.to_be_bytes();
        let head = [VERSION, hi, lo];
        sealing_key(&salt).seal_in_place_append_tag(nonce(), aad(&head), &mut sealed).expect("seal");
        let bytes = [&head[..], &salt, &sealed].concat();
        format!("{PREFIX}{}", data_encoding::BASE32_NOPAD.encode(&bytes).to_ascii_lowercase())
    }

    /// Finds the string in `text`, whatever stands around it and however it was wrapped.
    pub fn decode(text: &str) -> Result<Connect, ConnectError> {
        use ConnectError::*;
        let flat: String = text.chars().filter(|&c| !is_filler(c)).map(|c| c.to_ascii_uppercase()).collect();
        let at = flat.find(&PREFIX.to_ascii_uppercase()).ok_or(Missing)? + PREFIX.len();
        let code: &str = &flat[at..];
        let code = &code[..code.find(|c| !matches!(c, 'A'..='Z' | '2'..='7')).unwrap_or(code.len())];
        // The length in the head says where the code ends: a word right behind it is not part of it.
        let head = code.get(..8).and_then(|c| data_encoding::BASE32_NOPAD.decode(c.as_bytes()).ok()).ok_or(Incomplete)?;
        match head[0] {
            VERSION => {}
            0 => return Err(Incomplete),
            _ => return Err(TooNew),
        }
        let len = usize::from(u16::from_be_bytes([head[1], head[2]]));
        let code = code.get(..chars_for(HEAD + SALT + len)).ok_or(Incomplete)?;
        let mut bytes = data_encoding::BASE32_NOPAD.decode(code.as_bytes()).map_err(|_| Incomplete)?;
        let (head, rest) = bytes.split_at_mut(HEAD);
        let (salt, sealed) = rest.split_at_mut(SALT);
        let plain = sealing_key(salt).open_in_place(nonce(), aad(head), sealed).map_err(|_| Incomplete)?;
        let b: Body = serde_json::from_slice(plain).map_err(|_| Incomplete)?;
        if !rapp_net::crypto::is_valid_id(&b.i) || b.p.is_empty() {
            return Err(Incomplete);
        }
        let addrs = b.a.into_iter().filter(|a| a.port() != 0).take(MAX_ADDRS).collect();
        Ok(Connect { name: rapp_net::log::clean_name(&b.n), id: b.i, addrs, password: b.p })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> Connect {
        Connect {
            name: "书房-rapptest".into(),
            id: "123456789".into(),
            addrs: vec!["192.168.1.5:22030".parse().unwrap(), "10.0.0.2:22030".parse().unwrap()],
            password: "ab12cd34".into(),
        }
    }

    fn same(a: &Connect, b: &Connect) -> bool {
        (&a.name, &a.id, &a.addrs, &a.password) == (&b.name, &b.id, &b.addrs, &b.password)
    }

    fn why(text: &str) -> Option<ConnectError> {
        Connect::decode(text).err()
    }

    #[test]
    fn round_trip_hides_what_it_says_and_never_repeats() {
        let (a, b) = (sample().encode(), sample().encode());
        assert!(same(&Connect::decode(&a).ok().unwrap(), &sample()));
        assert_ne!(a, b);
        assert!(!a.contains("ab12cd34") && !a.contains("123456789"));
        assert!(a.strip_prefix(PREFIX).unwrap().chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit()));
    }

    /// Strings already handed out must keep working: the bytes are pinned.
    #[test]
    fn the_format_is_pinned() {
        let text = concat!(
            "rapp-connect:aeahcbyha4dqobyha4dqobyha4dqob4h4egycln3yuqoe7bb7p2pvzzfsnjandi4ioti2wtyl5bwesxcqhz4kwy",
            "so6tetgcfp4tq2twkc4iyzs2tpgfk2cft5ggidgqfrds7bohxj5gxko7ynjweigvcuzo5rbawmhj4ybbsodqinnfttqzlenv6hpo",
            "uv4olr5vplmt4orihrn5de65a",
        );
        assert_eq!(sample().encode_with([7; SALT]), text);
        assert!(same(&Connect::decode(text).ok().unwrap(), &sample()));
    }

    #[test]
    fn found_however_a_chat_app_hands_it_over() {
        let s = sample().encode();
        let (a, b) = s.split_at(40);
        for text in [
            format!("  {s}\n"),
            s.to_uppercase(),
            format!("{a}\r\n{b}"),
            format!("{a}\u{200b}{b}"),
            format!("连接串：{s}，粘贴就行"),
            format!("here: {s} thanks"),
            format!("{s}\n{}", sample().encode()),
        ] {
            assert!(Connect::decode(&text).is_ok_and(|c| same(&c, &sample())), "{text}");
        }
    }

    #[test]
    fn cut_or_altered_is_incomplete() {
        let s = sample().encode();
        for n in PREFIX.len()..s.len() {
            assert_eq!(why(&s[..n]), Some(ConnectError::Incomplete), "cut at {n}");
        }
        for i in PREFIX.len()..s.len() {
            let mut b = s.clone().into_bytes();
            b[i] = if b[i] == b'a' { b'b' } else { b'a' };
            assert!(why(std::str::from_utf8(&b).unwrap()).is_some(), "altered at {i}");
        }
    }

    #[test]
    fn other_texts() {
        assert_eq!(why(""), Some(ConnectError::Missing));
        assert_eq!(why("123456789@192.168.1.5"), Some(ConnectError::Missing));
        let newer = data_encoding::BASE32_NOPAD.encode(&[2, 0, 40, 1, 2, 3, 4, 5, 6, 7]).to_lowercase();
        assert_eq!(why(&format!("{PREFIX}{newer}")), Some(ConnectError::TooNew));
        assert_eq!(why(&Connect { id: "12".into(), ..sample() }.encode()), Some(ConnectError::Incomplete));
        assert_eq!(why(&Connect { password: String::new(), ..sample() }.encode()), Some(ConnectError::Incomplete));
    }

    #[test]
    fn at_most_eight_addresses() {
        let addrs: Vec<SocketAddr> = (1..=9).map(|i| SocketAddr::from(([10, 0, 0, i], 22028))).collect();
        let c = Connect::decode(&Connect { addrs: addrs.clone(), ..sample() }.encode()).ok().unwrap();
        assert_eq!(c.addrs, addrs[..8]);
    }
}
