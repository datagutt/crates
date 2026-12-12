//! Rust values carried in protobuf `bytes` fields.
//!
//! A `bytes` field annotated with `(tinc.field).typed` is generated as
//! `Option<Typed<T, C, TAG>>`: the message holds a `T`, the protobuf wire
//! carries the bytes codec `C` makes of it, and the JSON (REST) shape is `T`'s
//! own serde shape.
//!
//! ```protobuf
//! message SaveReply {
//!     bytes save = 1 [(tinc.field).typed = { rust_type: "::my_game::Save" }];
//! }
//! ```
//!
//! ```rust,ignore
//! let reply = SaveReply { save: Some(save.into()) };
//! let save: Option<&my_game::Save> = reply.save.as_deref();
//! ```

use std::marker::PhantomData;
use std::sync::OnceLock;

/// Turns a value into the bytes of a protobuf field and back.
pub trait Codec<T> {
    /// The error encoding or decoding reports.
    type Error: std::fmt::Display;

    /// Encodes the value.
    fn encode(value: &T) -> Result<Vec<u8>, Self::Error>;

    /// Decodes a value from the bytes [`Codec::encode`] made.
    fn decode(bytes: &[u8]) -> Result<T, Self::Error>;
}

/// The JSON codec: the field's bytes are the value's JSON text.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct Json;

impl<T> Codec<T> for Json
where
    T: serde::Serialize + serde::de::DeserializeOwned,
{
    type Error = serde_json::Error;

    fn encode(value: &T) -> Result<Vec<u8>, Self::Error> {
        serde_json::to_vec(value)
    }

    fn decode(bytes: &[u8]) -> Result<T, Self::Error> {
        serde_json::from_slice(bytes)
    }
}

/// A value of type `T` that travels as the protobuf `bytes` field number `TAG`,
/// encoded with the codec `C`.
///
/// It dereferences to `T`. The encoded bytes are kept after the first encode
/// (and after a decode) until the value is borrowed mutably, so a message is
/// encoded once even when prost asks for its length several times. A `T` that
/// changes through shared references (`Cell`, `RefCell`, atomics) must not be
/// used here, since such changes would not reach the kept bytes.
///
/// Encoding panics if the codec fails, since protobuf encoding cannot report
/// errors. With [`Json`] that only happens when `T`'s `Serialize` fails, for
/// example a map with keys that are not strings.
pub struct Typed<T, C, const TAG: u32> {
    value: T,
    encoded: OnceLock<Box<[u8]>>,
    _codec: PhantomData<fn() -> C>,
}

impl<T, C, const TAG: u32> Typed<T, C, TAG> {
    /// Wraps a value.
    pub fn new(value: T) -> Self {
        Self {
            value,
            encoded: OnceLock::new(),
            _codec: PhantomData,
        }
    }

    /// Returns the value.
    pub fn into_inner(self) -> T {
        self.value
    }
}

#[cfg(feature = "prost")]
impl<T, C: Codec<T>, const TAG: u32> Typed<T, C, TAG> {
    fn encoded(&self) -> &[u8] {
        self.encoded.get_or_init(|| match C::encode(&self.value) {
            Ok(bytes) => bytes.into_boxed_slice(),
            Err(error) => panic!(
                "tinc: failed to encode `{}` for protobuf field {TAG}: {error}",
                std::any::type_name::<T>()
            ),
        })
    }
}

impl<T, C, const TAG: u32> From<T> for Typed<T, C, TAG> {
    fn from(value: T) -> Self {
        Self::new(value)
    }
}

impl<T, C, const TAG: u32> std::ops::Deref for Typed<T, C, TAG> {
    type Target = T;

    fn deref(&self) -> &T {
        &self.value
    }
}

impl<T, C, const TAG: u32> std::ops::DerefMut for Typed<T, C, TAG> {
    fn deref_mut(&mut self) -> &mut T {
        self.encoded.take();
        &mut self.value
    }
}

impl<T, C, const TAG: u32> AsRef<T> for Typed<T, C, TAG> {
    fn as_ref(&self) -> &T {
        &self.value
    }
}

impl<T: Clone, C, const TAG: u32> Clone for Typed<T, C, TAG> {
    fn clone(&self) -> Self {
        Self {
            value: self.value.clone(),
            encoded: self.encoded.clone(),
            _codec: PhantomData,
        }
    }
}

impl<T: Default, C, const TAG: u32> Default for Typed<T, C, TAG> {
    fn default() -> Self {
        Self::new(T::default())
    }
}

impl<T: PartialEq, C, const TAG: u32> PartialEq for Typed<T, C, TAG> {
    fn eq(&self, other: &Self) -> bool {
        self.value == other.value
    }
}

impl<T: Eq, C, const TAG: u32> Eq for Typed<T, C, TAG> {}

impl<T: std::hash::Hash, C, const TAG: u32> std::hash::Hash for Typed<T, C, TAG> {
    fn hash<H: std::hash::Hasher>(&self, state: &mut H) {
        self.value.hash(state);
    }
}

impl<T: std::fmt::Debug, C, const TAG: u32> std::fmt::Debug for Typed<T, C, TAG> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        self.value.fmt(f)
    }
}

impl<T: serde::Serialize, C, const TAG: u32> serde::Serialize for Typed<T, C, TAG> {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        self.value.serialize(serializer)
    }
}

impl<'de, T: serde::Deserialize<'de>, C, const TAG: u32> serde::Deserialize<'de>
    for Typed<T, C, TAG>
{
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        T::deserialize(deserializer).map(Self::new)
    }
}

/// The functions prost-derive calls on the type of a `#[prost(oneof = "...")]` field.
/// tinc-build points typed fields at them; see `tinc-build/src/codegen/typed.rs`.
#[cfg(feature = "prost")]
impl<T, C: Codec<T>, const TAG: u32> Typed<T, C, TAG> {
    #[doc(hidden)]
    pub fn encode(&self, buf: &mut impl prost::bytes::BufMut) {
        let bytes = self.encoded();
        prost::encoding::encode_key(
            TAG,
            prost::encoding::wire_type::WireType::LengthDelimited,
            buf,
        );
        prost::encoding::encode_varint(bytes.len() as u64, buf);
        buf.put_slice(bytes);
    }

    #[doc(hidden)]
    pub fn merge(
        field: &mut Option<Self>,
        tag: u32,
        wire_type: prost::encoding::wire_type::WireType,
        buf: &mut impl prost::bytes::Buf,
        ctx: prost::encoding::DecodeContext,
    ) -> Result<(), prost::DecodeError> {
        debug_assert_eq!(tag, TAG);
        let mut bytes = Vec::new();
        prost::encoding::bytes::merge(wire_type, &mut bytes, buf, ctx)?;
        let value = C::decode(&bytes).map_err(|error| {
            // prost has no other public way for hand-written decoding to report
            // its own error. The message derive adds the field path to it.
            #[allow(deprecated)]
            prost::DecodeError::new(format!(
                "invalid `{}` bytes: {error}",
                std::any::type_name::<T>()
            ))
        })?;
        *field = Some(Self {
            value,
            encoded: OnceLock::from(bytes.into_boxed_slice()),
            _codec: PhantomData,
        });
        Ok(())
    }

    #[doc(hidden)]
    pub fn encoded_len(&self) -> usize {
        let len = self.encoded().len();
        prost::encoding::key_len(TAG) + prost::encoding::encoded_len_varint(len as u64) + len
    }
}
