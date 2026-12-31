use std::collections::HashMap;
use std::net::IpAddr;
use std::time::{Duration, Instant};

use lan_protocol::pairing::{pin_from_u32, pin_is_valid};
use parking_lot::Mutex;
use rand::Rng;
use uuid::Uuid;

#[derive(Clone)]
struct Session {
    token: String,
    client_id: String,
    created: Instant,
}

/// PIN + session-token store. The PIN is generated once per host process and
/// can pair multiple LAN clients; each successful pair issues a bearer token.
/// Failed PIN attempts allowed per source IP before lockout.
const MAX_PIN_FAILURES: u32 = 5;
/// How long a source IP stays locked out after too many failed PIN attempts.
const PIN_LOCKOUT: Duration = Duration::from_secs(5 * 60);

#[derive(Clone, Copy)]
struct PinAttempts {
    failures: u32,
    locked_until: Option<Instant>,
}

pub enum PinCheck {
    Ok,
    Wrong,
    LockedOut,
}

pub struct PairingState {
    pin: String,
    sessions: Mutex<HashMap<String, Session>>,
    attempts: Mutex<HashMap<IpAddr, PinAttempts>>,
    ttl: Duration,
}

impl PairingState {
    pub fn new(pin: Option<String>) -> Self {
        let pin = pin.unwrap_or_else(|| pin_from_u32(rand::thread_rng().gen()));
        Self {
            pin,
            sessions: Mutex::new(HashMap::new()),
            attempts: Mutex::new(HashMap::new()),
            ttl: Duration::from_secs(12 * 60 * 60),
        }
    }

    pub fn pin(&self) -> &str {
        &self.pin
    }

    pub fn verify_pin(&self, pin: &str) -> bool {
        pin_is_valid(pin) && constant_time_eq(pin.as_bytes(), self.pin.as_bytes())
    }

    /// Verify a PIN from a specific source IP, with brute-force lockout:
    /// after MAX_PIN_FAILURES consecutive failures the IP is locked out
    /// for PIN_LOCKOUT, even if it later presents the correct PIN.
    pub fn verify_pin_from(&self, ip: IpAddr, pin: &str) -> PinCheck {
        let now = Instant::now();
        {
            let attempts = self.attempts.lock();
            if let Some(a) = attempts.get(&ip) {
                if a.locked_until.map(|t| t > now).unwrap_or(false) {
                    return PinCheck::LockedOut;
                }
            }
        }
        if self.verify_pin(pin) {
            self.attempts.lock().remove(&ip);
            return PinCheck::Ok;
        }
        let mut attempts = self.attempts.lock();
        let entry = attempts.entry(ip).or_insert(PinAttempts {
            failures: 0,
            locked_until: None,
        });
        entry.failures += 1;
        if entry.failures >= MAX_PIN_FAILURES {
            entry.failures = 0;
            entry.locked_until = Some(now + PIN_LOCKOUT);
            return PinCheck::LockedOut;
        }
        PinCheck::Wrong
    }

    pub fn issue(&self, client_id: impl Into<String>) -> (String, String) {
        let session_id = Uuid::new_v4().to_string();
        let token = Uuid::new_v4().to_string();
        self.sessions.lock().insert(
            token.clone(),
            Session {
                token: token.clone(),
                client_id: client_id.into(),
                created: Instant::now(),
            },
        );
        (session_id, token)
    }

    pub fn validate_token(&self, token: &str) -> bool {
        let mut sessions = self.sessions.lock();
        sessions.retain(|_, s| s.created.elapsed() < self.ttl);
        sessions
            .get(token)
            .map(|s| s.token == token)
            .unwrap_or(false)
    }

    pub fn client_for_token(&self, token: &str) -> Option<String> {
        self.sessions.lock().get(token).map(|s| s.client_id.clone())
    }
}

fn constant_time_eq(a: &[u8], b: &[u8]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    let mut diff = 0u8;
    for (x, y) in a.iter().zip(b.iter()) {
        diff |= x ^ y;
    }
    diff == 0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pin_and_token_flow() {
        let state = PairingState::new(Some("482913".into()));
        assert!(state.verify_pin("482913"));
        assert!(!state.verify_pin("000000"));
        let (_sid, token) = state.issue("phone");
        assert!(state.validate_token(&token));
        assert!(!state.validate_token("nope"));
        assert_eq!(state.client_for_token(&token).as_deref(), Some("phone"));
    }

    #[test]
    fn pin_brute_force_lockout() {
        use std::net::Ipv4Addr;
        let state = PairingState::new(Some("482913".into()));
        let ip = IpAddr::V4(Ipv4Addr::new(192, 168, 1, 50));
        for _ in 0..MAX_PIN_FAILURES - 1 {
            assert!(matches!(state.verify_pin_from(ip, "000000"), PinCheck::Wrong));
        }
        assert!(matches!(
            state.verify_pin_from(ip, "000000"),
            PinCheck::LockedOut
        ));
        // Even the correct PIN is refused during lockout.
        assert!(matches!(
            state.verify_pin_from(ip, "482913"),
            PinCheck::LockedOut
        ));
        // A different IP is unaffected.
        let other = IpAddr::V4(Ipv4Addr::new(192, 168, 1, 51));
        assert!(matches!(state.verify_pin_from(other, "482913"), PinCheck::Ok));
    }
}
