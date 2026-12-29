use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::{DEFAULT_PORT, PAIRING_SCHEME};

/// Parsed pairing payload shown as text and encoded in the QR code.
///
/// Canonical form: `lanremote://192.168.1.10:17890/?pin=482913`
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PairingUri {
    pub host: String,
    pub port: u16,
    pub pin: String,
}

#[derive(Debug, Error, PartialEq, Eq)]
pub enum PairingParseError {
    #[error("empty pairing payload")]
    Empty,
    #[error("unsupported pairing scheme")]
    Scheme,
    #[error("missing host")]
    Host,
    #[error("missing pin")]
    Pin,
    #[error("invalid port")]
    Port,
}

impl PairingUri {
    pub fn new(host: impl Into<String>, port: u16, pin: impl Into<String>) -> Self {
        Self {
            host: host.into(),
            port,
            pin: pin.into(),
        }
    }

    pub fn to_uri(&self) -> String {
        format!(
            "{PAIRING_SCHEME}://{}:{}/?pin={}",
            self.host, self.port, self.pin
        )
    }

    pub fn parse(raw: &str) -> Result<Self, PairingParseError> {
        let raw = raw.trim();
        if raw.is_empty() {
            return Err(PairingParseError::Empty);
        }

        // Accept compact manual form: 192.168.1.10:17890/482913
        if !raw.contains("://") {
            return parse_compact(raw);
        }

        let url = url::Url::parse(raw).map_err(|_| PairingParseError::Scheme)?;
        if url.scheme() != PAIRING_SCHEME && url.scheme() != "http" && url.scheme() != "https" {
            return Err(PairingParseError::Scheme);
        }
        let host = url.host_str().ok_or(PairingParseError::Host)?.to_string();
        let port = url.port().unwrap_or(DEFAULT_PORT);
        let pin = url
            .query_pairs()
            .find(|(k, _)| k == "pin")
            .map(|(_, v)| v.to_string())
            .filter(|p| !p.is_empty())
            .ok_or(PairingParseError::Pin)?;
        Ok(Self { host, port, pin })
    }
}

fn parse_compact(raw: &str) -> Result<PairingUri, PairingParseError> {
    // host:port/pin  or  host/pin
    let (addr, pin) = raw.rsplit_once('/').ok_or(PairingParseError::Pin)?;
    if pin.is_empty() {
        return Err(PairingParseError::Pin);
    }
    let (host, port) = if let Some((h, p)) = addr.rsplit_once(':') {
        let port: u16 = p.parse().map_err(|_| PairingParseError::Port)?;
        (h.to_string(), port)
    } else {
        (addr.to_string(), DEFAULT_PORT)
    };
    if host.is_empty() {
        return Err(PairingParseError::Host);
    }
    Ok(PairingUri {
        host,
        port,
        pin: pin.to_string(),
    })
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PairRequest {
    pub pin: String,
    #[serde(default)]
    pub client_id: Option<String>,
    #[serde(default)]
    pub client_name: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PairResponse {
    pub token: String,
    pub session_id: String,
    pub host_name: String,
    pub protocol: u32,
}

/// Generate a 6-digit numeric PIN from random bytes.
pub fn pin_from_u32(n: u32) -> String {
    format!("{:06}", n % 1_000_000)
}

pub fn pin_is_valid(pin: &str) -> bool {
    pin.len() == 6 && pin.chars().all(|c| c.is_ascii_digit())
}

#[cfg(test)]
mod tests {
    use super::*;
    use pretty_assertions::assert_eq;

    #[test]
    fn uri_roundtrip() {
        let uri = PairingUri::new("192.168.0.12", 17890, "482913");
        let text = uri.to_uri();
        assert_eq!(text, "lanremote://192.168.0.12:17890/?pin=482913");
        assert_eq!(PairingUri::parse(&text).unwrap(), uri);
    }

    #[test]
    fn parse_http_and_compact() {
        let a = PairingUri::parse("http://10.0.0.8:17890/?pin=000123").unwrap();
        assert_eq!(a.host, "10.0.0.8");
        assert_eq!(a.pin, "000123");
        let b = PairingUri::parse("10.0.0.8:19000/654321").unwrap();
        assert_eq!(b.port, 19000);
        assert_eq!(b.pin, "654321");
    }

    #[test]
    fn rejects_missing_pin() {
        assert_eq!(
            PairingUri::parse("lanremote://10.0.0.8:17890/"),
            Err(PairingParseError::Pin)
        );
    }

    #[test]
    fn pin_format() {
        assert_eq!(pin_from_u32(42), "000042");
        assert!(pin_is_valid("482913"));
        assert!(!pin_is_valid("12345"));
        assert!(!pin_is_valid("abcdef"));
    }
}
