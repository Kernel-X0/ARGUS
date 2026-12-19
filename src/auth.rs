//! Accounts: Argon2id passwords, TOTP second factor (RFC 6238), roles.

use argon2::password_hash::{rand_core::OsRng, PasswordHash, PasswordHasher, PasswordVerifier, SaltString};
use argon2::Argon2;
use data_encoding::BASE32_NOPAD;
use hmac::{Hmac, Mac};
use rand::RngCore;
use sha1::Sha1;
use sha2::{Digest, Sha256};

pub const ROLES: &[&str] = &["admin", "analyste", "lecteur"];

pub fn hash_password(pw: &str) -> anyhow::Result<String> {
    let salt = SaltString::generate(&mut OsRng);
    Argon2::default().hash_password(pw.as_bytes(), &salt).map(|h| h.to_string()).map_err(|e| anyhow::anyhow!("hachage: {e}"))
}

pub fn verify_password(pw: &str, stored: &str) -> bool {
    PasswordHash::new(stored).map_or(false, |h| Argon2::default().verify_password(pw.as_bytes(), &h).is_ok())
}

/// At least 12 characters with three of: lower, upper, digit, symbol.
pub fn strong_enough(pw: &str) -> Result<(), &'static str> {
    if pw.chars().count() < 12 {
        return Err("12 caractères minimum");
    }
    let classes = [
        pw.chars().any(|c| c.is_lowercase()),
        pw.chars().any(|c| c.is_uppercase()),
        pw.chars().any(|c| c.is_ascii_digit()),
        pw.chars().any(|c| !c.is_alphanumeric()),
    ];
    if classes.iter().filter(|c| **c).count() < 3 {
        return Err("mélangez au moins trois types : minuscules, majuscules, chiffres, symboles");
    }
    Ok(())
}

pub fn new_totp_secret() -> String {
    let mut b = [0u8; 20];
    OsRng.fill_bytes(&mut b);
    BASE32_NOPAD.encode(&b)
}

fn hotp(key: &[u8], counter: u64, digits: u32) -> u32 {
    let mut mac = Hmac::<Sha1>::new_from_slice(key).expect("hmac key");
    mac.update(&counter.to_be_bytes());
    let h = mac.finalize().into_bytes();
    let off = (h[19] & 0x0f) as usize;
    let bin = u32::from_be_bytes([h[off] & 0x7f, h[off + 1], h[off + 2], h[off + 3]]);
    bin % 10u32.pow(digits)
}

/// Accepts the current 30-second window and one on each side (clock drift).
pub fn verify_totp(secret_b32: &str, code: &str, now: u64) -> bool {
    let Ok(key) = BASE32_NOPAD.decode(secret_b32.as_bytes()) else { return false };
    let Ok(code) = code.trim().parse::<u32>() else { return false };
    let step = now / 30;
    (step.saturating_sub(1)..=step + 1).any(|s| hotp(&key, s, 6) == code)
}

pub fn otpauth_uri(user: &str, secret: &str) -> String {
    format!("otpauth://totp/ARGUS:{user}?secret={secret}&issuer=ARGUS&digits=6&period=30")
}

pub fn new_token() -> String {
    let mut b = [0u8; 32];
    OsRng.fill_bytes(&mut b);
    BASE32_NOPAD.encode(&b)
}

/// Sessions are stored hashed: a leaked database does not leak live sessions.
pub fn token_hash(token: &str) -> String {
    BASE32_NOPAD.encode(&Sha256::digest(token.as_bytes()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rfc6238_vector() {
        // RFC 6238 appendix B, SHA-1, T = 59 s: 94287082 -> 287082 on 6 digits.
        assert_eq!(hotp(b"12345678901234567890", 59 / 30, 6), 287082);
        let secret = BASE32_NOPAD.encode(b"12345678901234567890");
        assert!(verify_totp(&secret, "287082", 59));
        assert!(!verify_totp(&secret, "000000", 59));
        assert!(!verify_totp(&secret, "287082", 59 + 300));
    }

    #[test]
    fn passwords() {
        let h = hash_password("Un-Mot-De-Passe-Solide-42").unwrap();
        assert!(verify_password("Un-Mot-De-Passe-Solide-42", &h));
        assert!(!verify_password("autre", &h));
        assert!(strong_enough("court").is_err());
        assert!(strong_enough("aaaaaaaaaaaaaaaa").is_err());
        assert!(strong_enough("Mot-De-Passe-42").is_ok());
    }
}
