//! DPoP proof generation for OAuth token requests.
//!
//! The key never leaves this type. Callers receive only the public JWK and a
//! compact proof, making it safe to attach proofs to HTTP requests.

use base64::{Engine as _, engine::general_purpose::URL_SAFE_NO_PAD};
use p256::ecdsa::{Signature, SigningKey, VerifyingKey, signature::Signer};
use serde::Serialize;
use sha2::{Digest, Sha256};
use std::collections::HashMap;
use std::sync::atomic::{AtomicI64, Ordering};
use std::sync::{Arc, Mutex};
use uuid::Uuid;

use crate::{JsonError, LarkError};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum DPoPMode {
    #[default]
    Disabled,
    Preferred,
    Required,
}

pub trait DPoPClock: Send + Sync + std::fmt::Debug {
    fn now_unix_seconds(&self) -> Result<i64, DPoPError>;
}

#[derive(Debug, Default)]
pub struct SystemDPoPClock;

impl DPoPClock for SystemDPoPClock {
    fn now_unix_seconds(&self) -> Result<i64, DPoPError> {
        Ok(std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_err(|_| DPoPError::Clock)?
            .as_secs() as i64)
    }
}

/// A clock that applies a caller-supplied, bounded correction to a base clock.
///
/// Applications can apply a trusted server timestamp directly or request
/// calibration through the Accounts OAuth client.
#[derive(Debug)]
pub struct OffsetDPoPClock {
    base: Arc<dyn DPoPClock>,
    offset_seconds: AtomicI64,
    max_offset_seconds: i64,
}

impl OffsetDPoPClock {
    pub fn new(max_offset_seconds: i64) -> Result<Self, LarkError> {
        Self::with_base(Arc::new(SystemDPoPClock), max_offset_seconds)
    }

    pub fn with_base(base: Arc<dyn DPoPClock>, max_offset_seconds: i64) -> Result<Self, LarkError> {
        if max_offset_seconds < 0 {
            return Err(DPoPError::NegativeOffsetLimit.into());
        }
        Ok(Self {
            base,
            offset_seconds: AtomicI64::new(0),
            max_offset_seconds,
        })
    }

    pub fn adjust_to_server_time(&self, server_unix_seconds: i64) -> Result<(), LarkError> {
        let local = self.base.now_unix_seconds()?;
        let offset = server_unix_seconds
            .checked_sub(local)
            .ok_or(DPoPError::ClockOverflow)?;
        if offset.unsigned_abs() > self.max_offset_seconds as u64 {
            return Err(DPoPError::OffsetLimit {
                offset,
                limit: self.max_offset_seconds,
            }
            .into());
        }
        self.offset_seconds.store(offset, Ordering::Relaxed);
        Ok(())
    }
}

impl DPoPClock for OffsetDPoPClock {
    fn now_unix_seconds(&self) -> Result<i64, DPoPError> {
        self.base
            .now_unix_seconds()?
            .checked_add(self.offset_seconds.load(Ordering::Relaxed))
            .ok_or(DPoPError::ClockOverflow)
    }
}

fn encode_part<T: Serialize>(value: &T) -> Result<String, DPoPError> {
    Ok(URL_SAFE_NO_PAD.encode(
        serde_json::to_vec(value)
            .map_err(|error| DPoPError::Serialize(JsonError::encode(error).redacted()))?,
    ))
}

/// Proof creation, token binding, and local DPoP provider failures.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
#[non_exhaustive]
pub enum DPoPError {
    /// No access token was supplied for the binding.
    #[error("DPoP access token is empty")]
    EmptyAccessToken,
    /// The target is not a valid HTTP(S) URL.
    #[error("invalid HTTP(S) proof target")]
    InvalidUrl,
    /// A proof claim could not be serialized.
    #[error("failed to serialize DPoP proof: {0}")]
    Serialize(#[source] JsonError),
    /// The proof clock was unavailable.
    #[error("failed to read DPoP clock")]
    Clock,
    /// A negative limit was supplied when creating a clock.
    #[error("maximum clock offset must be non-negative")]
    NegativeOffsetLimit,
    /// An offset calculation overflowed the supported range.
    #[error("DPoP clock offset overflow")]
    ClockOverflow,
    /// The server timestamp would exceed the configured correction limit.
    #[error("server clock offset {offset}s exceeds limit {limit}s")]
    OffsetLimit {
        /// Requested signed offset, in seconds.
        offset: i64,
        /// Maximum absolute offset, in seconds.
        limit: i64,
    },
    /// The proof key store failed.
    #[error("DPoP key store unavailable")]
    KeyStore,
    /// The configured key bytes could not initialize a P-256 signing key.
    #[error("invalid P-256 private key")]
    InvalidKey,
    /// A fixed key cannot be rotated in place.
    #[error("cannot rotate an explicitly configured DPoP key")]
    FixedKey,
    /// The signing key changed while the grant was in progress.
    #[error("DPoP key changed during token issuance")]
    KeyChanged,
    /// The selected user token and binding disagree.
    #[error("selected token does not match the DPoP binding")]
    TokenMismatch,
    /// The resource does not select a user access token.
    #[error("the request does not select a user access token")]
    WrongTokenKind,
    /// A caller-supplied header would override a proof or bound token.
    #[error("Authorization and DPoP headers cannot be overridden for a DPoP request")]
    HeaderConflict,
    /// A bound token does not form a legal Authorization header.
    #[error("invalid DPoP authorization header")]
    InvalidAuthorization,
    /// A proof does not form a legal DPoP header.
    #[error("invalid DPoP proof header")]
    InvalidProofHeader,
    /// A Bearer token was returned where DPoP was required.
    #[error("token endpoint did not return a DPoP token")]
    ExpectedBoundToken,
    /// A DPoP token was returned to a caller without a proof key.
    #[error("token endpoint returned DPoP without a request proof")]
    MissingProofKey,
}

pub trait DPoPKeyStore: Send + Sync + std::fmt::Debug {
    fn load(&self, key_id: &str) -> Result<Option<DPoPKey>, DPoPError>;
    fn save(&self, key_id: &str, key: &DPoPKey) -> Result<(), DPoPError>;
    fn remove(&self, key_id: &str) -> Result<(), DPoPError>;
    fn load_or_generate(&self, key_id: &str) -> Result<DPoPKey, DPoPError> {
        if let Some(key) = self.load(key_id)? {
            return Ok(key);
        }
        let key = DPoPKey::generate();
        self.save(key_id, &key)?;
        Ok(key)
    }
}

#[derive(Clone, Default)]
pub struct MemoryDPoPKeyStore {
    keys: Arc<Mutex<HashMap<String, DPoPKey>>>,
}

impl std::fmt::Debug for MemoryDPoPKeyStore {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("MemoryDPoPKeyStore")
            .field(
                "key_count",
                &self.keys.lock().map(|keys| keys.len()).unwrap_or_default(),
            )
            .finish()
    }
}

impl MemoryDPoPKeyStore {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn load_or_generate(&self, key_id: &str) -> Result<DPoPKey, LarkError> {
        <Self as DPoPKeyStore>::load_or_generate(self, key_id).map_err(Into::into)
    }
}

impl DPoPKeyStore for MemoryDPoPKeyStore {
    fn load(&self, key_id: &str) -> Result<Option<DPoPKey>, DPoPError> {
        self.keys
            .lock()
            .map_err(|_| DPoPError::KeyStore)
            .map(|keys| keys.get(key_id).cloned())
    }

    fn save(&self, key_id: &str, key: &DPoPKey) -> Result<(), DPoPError> {
        self.keys
            .lock()
            .map_err(|_| DPoPError::KeyStore)?
            .insert(key_id.to_string(), key.clone());
        Ok(())
    }

    fn remove(&self, key_id: &str) -> Result<(), DPoPError> {
        self.keys
            .lock()
            .map_err(|_| DPoPError::KeyStore)?
            .remove(key_id);
        Ok(())
    }
}

#[derive(Clone)]
pub struct DPoPKey {
    signing_key: SigningKey,
    kid: Option<String>,
}

impl std::fmt::Debug for DPoPKey {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("DPoPKey")
            .field("kid", &self.kid)
            .finish_non_exhaustive()
    }
}

impl DPoPKey {
    pub fn generate() -> Self {
        Self {
            signing_key: SigningKey::random(&mut rand_core::OsRng),
            kid: None,
        }
    }

    pub fn private_key_bytes(&self) -> [u8; 32] {
        self.signing_key.to_bytes().into()
    }

    pub fn from_private_key_bytes(bytes: [u8; 32]) -> Result<Self, LarkError> {
        let signing_key =
            SigningKey::from_bytes((&bytes).into()).map_err(|_| DPoPError::InvalidKey)?;
        Ok(Self {
            signing_key,
            kid: None,
        })
    }

    pub fn with_kid(mut self, kid: impl Into<String>) -> Self {
        self.kid = Some(kid.into());
        self
    }

    pub fn kid(&self) -> Option<&str> {
        self.kid.as_deref()
    }

    pub fn proof(&self, method: &str, uri: &str, iat: i64) -> Result<String, LarkError> {
        self.proof_with_access_token(method, uri, iat, None)
            .map_err(Into::into)
    }

    /// Generate a resource proof bound to an access token. Token endpoint
    /// proofs omit `ath`; resource proofs must include it.
    pub fn resource_proof(
        &self,
        method: &str,
        uri: &str,
        iat: i64,
        access_token: &str,
    ) -> Result<String, LarkError> {
        self.proof_with_access_token(method, uri, iat, Some(access_token))
            .map_err(Into::into)
    }

    fn proof_with_access_token(
        &self,
        method: &str,
        uri: &str,
        iat: i64,
        access_token: Option<&str>,
    ) -> Result<String, DPoPError> {
        let htu = proof_target(uri)?;
        let header = Header {
            typ: "dpop+jwt",
            alg: "ES256",
            jwk: self.jwk(),
        };
        let claims = Claims {
            jti: Uuid::new_v4().to_string(),
            htm: method,
            htu,
            iat,
            ath: access_token.map(|token| URL_SAFE_NO_PAD.encode(Sha256::digest(token.as_bytes()))),
        };
        let signing = format!("{}.{}", encode_part(&header)?, encode_part(&claims)?);
        let sig: Signature = self.signing_key.sign(signing.as_bytes());
        Ok(format!(
            "{}.{}",
            signing,
            URL_SAFE_NO_PAD.encode(sig.to_bytes())
        ))
    }

    fn jwk(&self) -> Jwk {
        let point = VerifyingKey::from(&self.signing_key).to_encoded_point(false);
        Jwk {
            kty: "EC",
            crv: "P-256",
            x: URL_SAFE_NO_PAD.encode(point.x().unwrap()),
            y: URL_SAFE_NO_PAD.encode(point.y().unwrap()),
        }
    }

    pub fn thumbprint(&self) -> String {
        let jwk = self.jwk();
        let canonical = format!(
            r#"{{"crv":"P-256","kty":"EC","x":"{}","y":"{}"}}"#,
            jwk.x, jwk.y
        );
        URL_SAFE_NO_PAD.encode(Sha256::digest(canonical.as_bytes()))
    }
}

// Lark signs the RFC 3986 target. Check the raw authority first because
// the URL parser can repair a missing host by consuming a path segment.
fn proof_target(uri: &str) -> Result<String, DPoPError> {
    let invalid = || DPoPError::InvalidUrl;
    let (scheme, rest) = uri.split_once("://").ok_or_else(invalid)?;
    let target = rest.split(['?', '#']).next().unwrap_or_default();
    let (authority, path) = target.split_once('/').unwrap_or((target, ""));
    if !(scheme.eq_ignore_ascii_case("http") || scheme.eq_ignore_ascii_case("https"))
        || authority.is_empty()
        || authority.contains('@')
        || target.contains(['\\', '\r', '\n', '\t'])
    {
        return Err(invalid());
    }

    // Decode only unreserved bytes. In particular, %2F must stay inside
    // its segment and %252F must never be decoded twice.
    let mut normalized = format!("{scheme}://{authority}/");
    let mut parts = path.split('%');
    normalized.push_str(parts.next().unwrap_or_default());
    for part in parts {
        let (hex, suffix) = part.split_at_checked(2).ok_or_else(invalid)?;
        if !hex.bytes().all(|b| b.is_ascii_hexdigit()) {
            return Err(invalid());
        }
        let byte = u8::from_str_radix(hex, 16).map_err(|_| invalid())?;
        if byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'.' | b'_' | b'~') {
            normalized.push(char::from(byte));
        } else {
            normalized.push('%');
            normalized.push_str(&hex.to_ascii_uppercase());
        }
        normalized.push_str(suffix);
    }
    // Normalize host case, default ports and dot segments after decoding.
    let url = url::Url::parse(&normalized).map_err(|_| invalid())?;
    Ok(url.into())
}

/// An access token issued with `token_type=DPoP` and its corresponding key.
/// Construct this only after validating the token endpoint response.
#[derive(Clone)]
pub struct DPoPBinding {
    access_token: String,
    key: DPoPKey,
}

impl std::fmt::Debug for DPoPBinding {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("DPoPBinding")
            .field("access_token", &"[redacted]")
            .field("key_thumbprint", &self.key.thumbprint())
            .finish()
    }
}

impl DPoPBinding {
    pub fn new(access_token: impl Into<String>, key: DPoPKey) -> Result<Self, LarkError> {
        let access_token = access_token.into();
        if access_token.is_empty() {
            return Err(DPoPError::EmptyAccessToken.into());
        }
        Ok(Self { access_token, key })
    }

    pub fn access_token(&self) -> &str {
        &self.access_token
    }

    pub fn key_thumbprint(&self) -> String {
        self.key.thumbprint()
    }

    // Lark's WebSocket discovery proof carries only jti, htm, htu and iat.
    // Keep the access-token hash on ordinary resource proofs.
    #[cfg(feature = "ws")]
    pub(crate) fn websocket_proof(&self, uri: &str, iat: i64) -> Result<String, LarkError> {
        self.key.proof("POST", uri, iat)
    }

    pub fn proof(&self, method: &str, uri: &str, iat: i64) -> Result<String, LarkError> {
        self.key
            .resource_proof(method, uri, iat, &self.access_token)
    }
}

#[derive(Serialize)]
struct Header<'a> {
    typ: &'a str,
    alg: &'a str,
    jwk: Jwk,
}
#[derive(Serialize)]
struct Claims<'a> {
    jti: String,
    htm: &'a str,
    htu: String,
    iat: i64,
    #[serde(skip_serializing_if = "Option::is_none")]
    ath: Option<String>,
}
#[derive(Serialize)]
struct Jwk {
    kty: &'static str,
    crv: &'static str,
    x: String,
    y: String,
}

#[cfg(test)]
mod tests {
    #[derive(Debug)]
    struct FixedClock(i64);

    impl super::DPoPClock for FixedClock {
        fn now_unix_seconds(&self) -> Result<i64, super::DPoPError> {
            Ok(self.0)
        }
    }

    #[test]
    fn offset_clock_applies_bounded_server_correction() {
        let clock =
            super::OffsetDPoPClock::with_base(std::sync::Arc::new(FixedClock(100)), 30).unwrap();
        assert_eq!(super::DPoPClock::now_unix_seconds(&clock).unwrap(), 100);
        clock.adjust_to_server_time(115).unwrap();
        assert_eq!(super::DPoPClock::now_unix_seconds(&clock).unwrap(), 115);
        assert!(clock.adjust_to_server_time(200).is_err());
        assert_eq!(super::DPoPClock::now_unix_seconds(&clock).unwrap(), 115);
    }

    #[test]
    fn memory_store_reuses_and_removes_keys() {
        let store = super::MemoryDPoPKeyStore::new();
        let first = store.load_or_generate("tenant-a").unwrap();
        let second = store.load_or_generate("tenant-a").unwrap();
        assert_eq!(first.thumbprint(), second.thumbprint());
        assert!(store.load("tenant-b").unwrap().is_none());
        store.remove("tenant-a").unwrap();
        assert!(store.load("tenant-a").unwrap().is_none());
    }

    #[test]
    fn private_key_bytes_round_trip_and_invalid_input() {
        let key = super::DPoPKey::generate().with_kid("round-trip");
        let restored = super::DPoPKey::from_private_key_bytes(key.private_key_bytes()).unwrap();
        assert_eq!(key.thumbprint(), restored.thumbprint());
        assert!(super::DPoPKey::from_private_key_bytes([0; 32]).is_err());
    }

    #[test]
    fn offset_clock_rejects_negative_limit() {
        assert!(super::OffsetDPoPClock::new(-1).is_err());
    }
    #[test]
    fn proof_target_normalizes_only_the_signed_uri() {
        for (uri, expected) in [
            ("https://EXAMPLE.com:443", "https://example.com/"),
            ("http://example.com:80/A//B/", "http://example.com/A//B/"),
            (
                "https://example.com:8443/A?x=1#f",
                "https://example.com:8443/A",
            ),
            (
                "https://example.com/a/%2e%2e/b/%2f/%3f/%23",
                "https://example.com/b/%2F/%3F/%23",
            ),
            ("https://example.com/a/b/..", "https://example.com/a/"),
            ("https://example.com/../../x", "https://example.com/x"),
            (
                "https://example.com/%41%7a%30%2d%2e%5f%7e",
                "https://example.com/Az0-._~",
            ),
            ("https://[2001:DB8::1]:443/a", "https://[2001:db8::1]/a"),
            (
                "https://[2001:db8::1]:8443/a",
                "https://[2001:db8::1]:8443/a",
            ),
            ("https://example.com/a%252Fb", "https://example.com/a%252Fb"),
        ] {
            assert_eq!(proof_target(uri).unwrap(), expected);
        }
        for uri in [
            "",
            "/relative",
            "https:///missing-host",
            "https://user:pass@example.com/a",
            "ftp://example.com/a",
            "https://example.com/%zz",
            "https://example.com:bad/a",
            "https://example.com/%",
            "https://example.com/%+1",
            "https://example.com/%a",
            "https://example.com/%zz/..",
            "https://@example.com/",
        ] {
            assert!(
                matches!(proof_target(uri), Err(DPoPError::InvalidUrl)),
                "{uri}"
            );
        }
    }

    #[test]
    fn resource_proof_binds_token_and_preserves_non_default_port() {
        use base64::{Engine as _, engine::general_purpose::URL_SAFE_NO_PAD};
        use sha2::{Digest, Sha256};

        let key = super::DPoPKey::generate();
        let proof = key
            .resource_proof(
                "GET",
                "https://example.com:8443/path?q=secret#part",
                123,
                "bound-token",
            )
            .unwrap();
        let payload = proof.split('.').nth(1).unwrap();
        let claims: serde_json::Value =
            serde_json::from_slice(&URL_SAFE_NO_PAD.decode(payload).unwrap()).unwrap();
        assert_eq!(claims["htu"], "https://example.com:8443/path");
        assert_eq!(claims["htm"], "GET");
        assert_eq!(
            claims["ath"],
            URL_SAFE_NO_PAD.encode(Sha256::digest(b"bound-token"))
        );
        assert!(!proof.contains("bound-token"));
    }
    use super::*;

    #[test]
    fn proof_contains_dpop_jwt_parts_and_bound_request() {
        let proof = DPoPKey::generate()
            .proof(
                "POST",
                "https://accounts.feishu.cn/oauth/token?x=1",
                1_700_000_000,
            )
            .unwrap();
        let parts: Vec<_> = proof.split('.').collect();
        assert_eq!(parts.len(), 3);
        let header: serde_json::Value =
            serde_json::from_slice(&URL_SAFE_NO_PAD.decode(parts[0]).unwrap()).unwrap();
        let claims: serde_json::Value =
            serde_json::from_slice(&URL_SAFE_NO_PAD.decode(parts[1]).unwrap()).unwrap();
        assert_eq!(header["typ"], "dpop+jwt");
        assert_eq!(header["alg"], "ES256");
        assert_eq!(claims["htm"], "POST");
        assert_eq!(claims["htu"], "https://accounts.feishu.cn/oauth/token");
        assert_eq!(claims["iat"], 1_700_000_000);
        assert!(claims["jti"].as_str().is_some());
    }

    #[test]
    fn debug_does_not_expose_private_key() {
        let key = DPoPKey::generate().with_kid("test-kid");
        let rendered = format!("{key:?}");
        assert!(rendered.contains("test-kid"));
        assert!(!rendered.contains("signing_key"));
    }
}
