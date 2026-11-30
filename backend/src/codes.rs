//! One-time SMS login codes, kept in memory.
//!
//! Protections: codes expire after 5 minutes, a number can request a new
//! code only once per minute, and 5 wrong guesses invalidate the code.

use std::collections::HashMap;
use std::time::{Duration, Instant};

use shared::{ErrorCode, RESEND_SECONDS};

pub const CODE_LIFETIME: Duration = Duration::from_secs(5 * 60);
pub const MAX_ATTEMPTS: u32 = 5;

struct Pending {
    code: String,
    sent_at: Instant,
    attempts: u32,
}

#[derive(Default)]
pub struct CodeStore {
    pending: HashMap<String, Pending>,
}

/// Compares in constant time, so response timing reveals nothing about the code.
fn same(a: &str, b: &str) -> bool {
    a.len() == b.len() && a.bytes().zip(b.bytes()).fold(0u8, |acc, (x, y)| acc | (x ^ y)) == 0
}

impl CodeStore {
    /// Creates and stores a new code for `phone`, or refuses if one was sent too recently.
    pub fn issue(&mut self, phone: &str, now: Instant) -> Result<String, ErrorCode> {
        self.pending.retain(|_, p| now.duration_since(p.sent_at) < CODE_LIFETIME);
        if let Some(p) = self.pending.get(phone)
            && now.duration_since(p.sent_at) < Duration::from_secs(RESEND_SECONDS.into())
        {
            return Err(ErrorCode::TooManyRequests);
        }
        let code = format!("{:06}", rand::random_range(0..1_000_000u32));
        self.pending.insert(phone.to_string(), Pending { code: code.clone(), sent_at: now, attempts: 0 });
        Ok(code)
    }

    /// Checks a code. A correct code can only be used once.
    pub fn verify(&mut self, phone: &str, code: &str, now: Instant) -> Result<(), ErrorCode> {
        let Some(p) = self.pending.get_mut(phone) else { return Err(ErrorCode::CodeExpired) };
        if now.duration_since(p.sent_at) >= CODE_LIFETIME {
            self.pending.remove(phone);
            return Err(ErrorCode::CodeExpired);
        }
        if same(&p.code, code) {
            self.pending.remove(phone);
            return Ok(());
        }
        p.attempts += 1;
        if p.attempts >= MAX_ATTEMPTS {
            self.pending.remove(phone);
            return Err(ErrorCode::TooManyAttempts);
        }
        Err(ErrorCode::WrongCode)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const PHONE: &str = "901234567";

    #[test]
    fn codes_are_six_digits() {
        let mut s = CodeStore::default();
        let code = s.issue(PHONE, Instant::now()).unwrap();
        assert_eq!(code.len(), 6);
        assert!(code.chars().all(|c| c.is_ascii_digit()));
    }

    #[test]
    fn correct_code_works_once() {
        let mut s = CodeStore::default();
        let now = Instant::now();
        let code = s.issue(PHONE, now).unwrap();
        assert_eq!(s.verify(PHONE, &code, now), Ok(()));
        assert_eq!(s.verify(PHONE, &code, now), Err(ErrorCode::CodeExpired));
    }

    #[test]
    fn resend_is_rate_limited() {
        let mut s = CodeStore::default();
        let now = Instant::now();
        s.issue(PHONE, now).unwrap();
        assert_eq!(s.issue(PHONE, now + Duration::from_secs(10)), Err(ErrorCode::TooManyRequests));
        assert!(s.issue(PHONE, now + Duration::from_secs(61)).is_ok());
    }

    #[test]
    fn code_expires() {
        let mut s = CodeStore::default();
        let now = Instant::now();
        let code = s.issue(PHONE, now).unwrap();
        assert_eq!(s.verify(PHONE, &code, now + CODE_LIFETIME), Err(ErrorCode::CodeExpired));
    }

    #[test]
    fn too_many_wrong_guesses_burn_the_code() {
        let mut s = CodeStore::default();
        let now = Instant::now();
        let code = s.issue(PHONE, now).unwrap();
        let wrong = if code == "000000" { "111111" } else { "000000" };
        for _ in 0..MAX_ATTEMPTS - 1 {
            assert_eq!(s.verify(PHONE, wrong, now), Err(ErrorCode::WrongCode));
        }
        assert_eq!(s.verify(PHONE, wrong, now), Err(ErrorCode::TooManyAttempts));
        assert_eq!(s.verify(PHONE, &code, now), Err(ErrorCode::CodeExpired));
    }
}
