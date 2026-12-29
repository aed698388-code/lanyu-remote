use std::collections::HashMap;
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
pub struct PairingState {
    pin: String,
    sessions: Mutex<HashMap<String, Session>>,
    ttl: Duration,
}

impl PairingState {
    pub fn new(pin: Option<String>) -> Self {
        let pin = pin.unwrap_or_else(|| pin_from_u32(rand::thread_rng().gen()));
        Self {
            pin,
            sessions: Mutex::new(HashMap::new()),
            ttl: Duration::from_secs(12 * 60 * 60),
        }
    }

    pub fn pin(&self) -> &str {
        &self.pin
    }

    pub fn verify_pin(&self, pin: &str) -> bool {
        pin_is_valid(pin) && pin == self.pin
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
}
