use axum::{
    extract::{FromRef, FromRequestParts},
    http::{header, request::Parts, StatusCode},
};
use axum_extra::extract::cookie::CookieJar;
use subtle::ConstantTimeEq;

const COOKIE: &str = "gist_token";

#[derive(Clone)]
pub struct Token(pub String);

impl Token {
    pub fn matches(&self, presented: &str) -> bool {
        ct_eq_str(&self.0, presented)
    }

    /// Derived opaque value stored in the browser cookie so the raw API token
    /// is not persisted in browser cookie jars.
    pub fn cookie_value(&self) -> String {
        let mut input = Vec::with_capacity(16 + self.0.len());
        input.extend_from_slice(b"gist-cookie-v1:");
        input.extend_from_slice(self.0.as_bytes());
        sha256_hex(&input)
    }

    pub fn matches_cookie(&self, presented: &str) -> bool {
        ct_eq_str(&self.cookie_value(), presented)
    }

    pub fn cookie_name() -> &'static str {
        COOKIE
    }

    pub fn matches_headers(&self, headers: &axum::http::HeaderMap) -> bool {
        if let Some(presented) = extract_header_token(headers) {
            if self.matches(&presented) {
                return true;
            }
        }
        let jar = CookieJar::from_headers(headers);
        jar.get(COOKIE)
            .is_some_and(|c| self.matches_cookie(c.value()))
    }
}

fn ct_eq_str(expected: &str, got: &str) -> bool {
    let expected = expected.as_bytes();
    let got = got.as_bytes();
    if expected.len() != got.len() {
        return false;
    }
    expected.ct_eq(got).into()
}

/// Present on every request that passed the token check (header or cookie).
pub struct Authed;

impl<S> FromRequestParts<S> for Authed
where
    S: Send + Sync,
    Token: axum::extract::FromRef<S>,
{
    type Rejection = StatusCode;

    async fn from_request_parts(parts: &mut Parts, state: &S) -> Result<Self, Self::Rejection> {
        let token = Token::from_ref(state);
        if token.matches_headers(&parts.headers) {
            Ok(Authed)
        } else {
            Err(StatusCode::UNAUTHORIZED)
        }
    }
}

fn extract_header_token(headers: &axum::http::HeaderMap) -> Option<String> {
    if let Some(value) = headers.get(header::AUTHORIZATION) {
        if let Ok(raw) = value.to_str() {
            if let Some(token) = from_authorization(raw) {
                return Some(token);
            }
        }
    }
    if let Some(value) = headers.get("x-gist-token") {
        if let Ok(t) = value.to_str() {
            return Some(t.trim().to_string());
        }
    }
    None
}

fn from_authorization(raw: &str) -> Option<String> {
    let raw = raw.trim();
    if let Some(t) = raw
        .strip_prefix("Bearer ")
        .or_else(|| raw.strip_prefix("bearer "))
    {
        return Some(t.trim().to_string());
    }
    let b64 = raw
        .strip_prefix("Basic ")
        .or_else(|| raw.strip_prefix("basic "))?;
    use base64::Engine;
    let bytes = base64::engine::general_purpose::STANDARD
        .decode(b64.trim())
        .ok()?;
    let decoded = String::from_utf8(bytes).ok()?;
    let pass = decoded.split_once(':').map(|(_, p)| p).unwrap_or(&decoded);
    Some(pass.to_string())
}

/// Minimal FIPS 180-4 SHA-256 so deriving browser cookie values requires no
/// extra crate dependency.
fn sha256_hex(data: &[u8]) -> String {
    const K: [u32; 64] = [
        0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4,
        0xab1c5ed5, 0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe,
        0x9bdc06a7, 0xc19bf174, 0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f,
        0x4a7484aa, 0x5cb0a9dc, 0x76f988da, 0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7,
        0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967, 0x27b70a85, 0x2e1b2138, 0x4d2c6dfc,
        0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85, 0xa2bfe8a1, 0xa81a664b,
        0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070, 0x19a4c116,
        0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3,
        0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7,
        0xc67178f2,
    ];
    let mut h: [u32; 8] = [
        0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c, 0x1f83d9ab,
        0x5be0cd19,
    ];
    let bit_len = (data.len() as u64).wrapping_mul(8);
    let mut padded = Vec::with_capacity((data.len() + 9 + 63) & !63);
    padded.extend_from_slice(data);
    padded.push(0x80);
    while (padded.len() % 64) != 56 {
        padded.push(0);
    }
    padded.extend_from_slice(&bit_len.to_be_bytes());

    for chunk in padded.as_chunks::<64>().0 {
        let mut w = [0u32; 64];
        for i in 0..16 {
            w[i] = u32::from_be_bytes(chunk[i * 4..i * 4 + 4].try_into().unwrap());
        }
        for i in 16..64 {
            let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
            let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
            w[i] = w[i - 16]
                .wrapping_add(s0)
                .wrapping_add(w[i - 7])
                .wrapping_add(s1);
        }
        let [mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut hh] = h;
        for i in 0..64 {
            let s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
            let ch = (e & f) ^ ((!e) & g);
            let temp1 = hh
                .wrapping_add(s1)
                .wrapping_add(ch)
                .wrapping_add(K[i])
                .wrapping_add(w[i]);
            let s0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
            let maj = (a & b) ^ (a & c) ^ (b & c);
            let temp2 = s0.wrapping_add(maj);

            hh = g;
            g = f;
            f = e;
            e = d.wrapping_add(temp1);
            d = c;
            c = b;
            b = a;
            a = temp1.wrapping_add(temp2);
        }
        for (slot, delta) in h.iter_mut().zip([a, b, c, d, e, f, g, hh]) {
            *slot = slot.wrapping_add(delta);
        }
    }
    let mut out = String::with_capacity(64);
    for word in h {
        out.push_str(&format!("{word:08x}"));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn basic_uses_password_as_token() {
        use base64::Engine;
        let encoded = base64::engine::general_purpose::STANDARD.encode("gist:secret-token-ok");
        assert_eq!(
            from_authorization(&format!("Basic {encoded}")).as_deref(),
            Some("secret-token-ok")
        );
    }

    #[test]
    fn bearer_still_works() {
        assert_eq!(from_authorization("Bearer abc").as_deref(), Some("abc"));
    }

    #[test]
    fn sha256_matches_nist_vector() {
        assert_eq!(
            sha256_hex(b"abc"),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
    }

    #[test]
    fn cookie_value_is_derived_not_raw_token() {
        let tok = Token("super-secret-token-123".into());
        let val = tok.cookie_value();
        assert_ne!(val, tok.0);
        assert!(tok.matches_cookie(&val));
        assert!(!tok.matches_cookie(&tok.0));
    }
}
