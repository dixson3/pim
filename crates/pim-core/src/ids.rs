//! Identifier newtypes.
//!
//! Content ids ([`NodeId`], [`EdgeId`], [`RefId`]) are 32-byte sha256 digests
//! rendered as lowercase hex. String ids ([`ReplicaId`], [`ActorId`],
//! [`Namespace`]) are plain string newtypes.

use std::fmt;
use std::str::FromStr;

use serde::{Deserialize, Deserializer, Serialize, Serializer};

use crate::Error;

/// Number of hex characters in a display prefix produced by `short()`.
pub const SHORT_HEX_LEN: usize = 12;

macro_rules! hash_id {
    ($(#[$doc:meta])* $name:ident) => {
        $(#[$doc])*
        #[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
        #[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
        pub struct $name(#[cfg_attr(feature = "schema", schemars(with = "String"))] pub [u8; 32]);

        impl $name {
            /// The all-zero id, used as the placeholder while hashing the
            /// iota that creates the entity.
            pub const ZERO: $name = $name([0u8; 32]);

            /// Construct from raw digest bytes.
            pub const fn from_bytes(bytes: [u8; 32]) -> Self {
                $name(bytes)
            }

            /// Raw digest bytes.
            pub const fn as_bytes(&self) -> &[u8; 32] {
                &self.0
            }

            /// Full lowercase hex (64 characters).
            pub fn to_hex(&self) -> String {
                hex::encode(self.0)
            }

            /// Display prefix: the first [`SHORT_HEX_LEN`] hex characters.
            pub fn short(&self) -> String {
                let mut s = self.to_hex();
                s.truncate(SHORT_HEX_LEN);
                s
            }

            /// Parse from full (64 character) hex, case-insensitive.
            pub fn parse(s: &str) -> crate::Result<Self> {
                let bytes = hex::decode(s).map_err(|e| {
                    Error::InvalidArgs(format!("{}: invalid hex {s:?}: {e}", stringify!($name)))
                })?;
                let arr: [u8; 32] = bytes.try_into().map_err(|_| {
                    Error::InvalidArgs(format!(
                        "{}: expected 64 hex characters, got {}",
                        stringify!($name),
                        s.len()
                    ))
                })?;
                Ok($name(arr))
            }

            /// True if this is the all-zero placeholder.
            pub fn is_zero(&self) -> bool {
                self.0 == [0u8; 32]
            }
        }

        impl fmt::Display for $name {
            fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str(&self.to_hex())
            }
        }

        impl fmt::Debug for $name {
            fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                write!(f, "{}({})", stringify!($name), self.short())
            }
        }

        impl FromStr for $name {
            type Err = Error;
            fn from_str(s: &str) -> crate::Result<Self> {
                Self::parse(s)
            }
        }

        impl Serialize for $name {
            fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
                s.serialize_str(&self.to_hex())
            }
        }

        impl<'de> Deserialize<'de> for $name {
            fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
                let s = String::deserialize(d)?;
                Self::parse(&s).map_err(serde::de::Error::custom)
            }
        }
    };
}

hash_id! {
    /// Node identifier: sha256 of the canonical form of the node's create
    /// iota (see [`crate::model::Iota`]).
    NodeId
}

hash_id! {
    /// Edge identifier: sha256 of the canonical form of the edge's add iota.
    EdgeId
}

hash_id! {
    /// External reference identifier: sha256 of the canonical form of the
    /// reference's add iota.
    RefId
}

macro_rules! string_id {
    ($(#[$doc:meta])* $name:ident, default = $default:expr) => {
        $(#[$doc])*
        #[derive(Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
        #[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
        #[serde(transparent)]
        pub struct $name(pub String);

        impl $name {
            /// Construct from anything string-like.
            pub fn new(s: impl Into<String>) -> Self {
                $name(s.into())
            }

            /// Borrow the inner string.
            pub fn as_str(&self) -> &str {
                &self.0
            }
        }

        impl Default for $name {
            fn default() -> Self {
                $name($default.to_string())
            }
        }

        impl fmt::Display for $name {
            fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str(&self.0)
            }
        }

        impl fmt::Debug for $name {
            fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                write!(f, "{}({:?})", stringify!($name), self.0)
            }
        }

        impl From<&str> for $name {
            fn from(s: &str) -> Self {
                $name(s.to_string())
            }
        }

        impl From<String> for $name {
            fn from(s: String) -> Self {
                $name(s)
            }
        }
    };
}

string_id! {
    /// Identifies the replica (writer) that produced an iota. Together with
    /// the lamport counter it totally orders iotas.
    ReplicaId, default = "local"
}

string_id! {
    /// Identifies the actor (human or agent) on whose behalf an iota was
    /// written.
    ActorId, default = ""
}

string_id! {
    /// Namespace that every iota belongs to. Journals and projections are
    /// partitioned by namespace. Default: `"local"`.
    Namespace, default = "local"
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hex_roundtrip_and_short() {
        let id = NodeId::from_bytes([0xab; 32]);
        let hex = id.to_string();
        assert_eq!(hex.len(), 64);
        assert_eq!(&hex[..4], "abab");
        assert_eq!(id.short(), "abababababab");
        assert_eq!(NodeId::parse(&hex).unwrap(), id);
        assert_eq!(hex.parse::<NodeId>().unwrap(), id);
        assert_eq!(NodeId::parse(&hex.to_uppercase()).unwrap(), id);
    }

    #[test]
    fn parse_rejects_bad_input() {
        let e = NodeId::parse("zz").unwrap_err();
        assert_eq!(e.code(), "invalid_args");
        let e = NodeId::parse("abcd").unwrap_err();
        assert_eq!(e.code(), "invalid_args");
        assert!(NodeId::parse(&"ab".repeat(31)).is_err());
    }

    #[test]
    fn serde_as_hex_string() {
        let id = EdgeId::from_bytes([1; 32]);
        let json = serde_json::to_string(&id).unwrap();
        assert_eq!(json, format!("\"{}\"", "01".repeat(32)));
        let back: EdgeId = serde_json::from_str(&json).unwrap();
        assert_eq!(back, id);
        assert!(serde_json::from_str::<RefId>("\"nope\"").is_err());
    }

    #[test]
    fn string_ids() {
        assert_eq!(Namespace::default().as_str(), "local");
        assert_eq!(ReplicaId::default().as_str(), "local");
        let a: ActorId = "alice".into();
        assert_eq!(a.to_string(), "alice");
        assert_eq!(serde_json::to_string(&a).unwrap(), "\"alice\"");
        let ns: Namespace = serde_json::from_str("\"work\"").unwrap();
        assert_eq!(ns, Namespace::new("work"));
    }

    #[test]
    fn zero_placeholder() {
        assert!(NodeId::ZERO.is_zero());
        assert!(!NodeId::from_bytes([1; 32]).is_zero());
    }
}
