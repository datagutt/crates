use std::marker::PhantomData;

use super::{DeserializeContent, Expected, Tracker, TrackerDeserializer, TrackerFor};
use crate::typed::Typed;

/// Picks the tracker of a typed field. The Tracker derive maps a field marked
/// `#[tinc(typed)]` to `Required` and one marked `#[tinc(typed(nullable))]` to
/// `Nullable`.
pub trait TypedHelper {
    type Required;
    type Nullable;
}

impl<T, C, const TAG: u32> TypedHelper for Option<Typed<T, C, TAG>> {
    type Required = TypedField<T, C, TAG, false>;
    type Nullable = TypedField<T, C, TAG, true>;
}

pub struct TypedField<T, C, const TAG: u32, const NULLABLE: bool>(PhantomData<fn() -> (T, C)>);

impl<T, C, const TAG: u32, const NULLABLE: bool> TrackerFor for TypedField<T, C, TAG, NULLABLE> {
    type Tracker = TypedTracker<T, C, TAG, NULLABLE>;
}

/// Fills the `Option` of a typed field from the value's own serde shape. Only a
/// nullable field reads `null` as `None`; otherwise `null` goes to `T`.
pub struct TypedTracker<T, C, const TAG: u32, const NULLABLE: bool>(PhantomData<fn() -> (T, C)>);

impl<T, C, const TAG: u32, const NULLABLE: bool> std::fmt::Debug
    for TypedTracker<T, C, TAG, NULLABLE>
{
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "TypedTracker<{}>", std::any::type_name::<T>())
    }
}

impl<T, C, const TAG: u32, const NULLABLE: bool> Default for TypedTracker<T, C, TAG, NULLABLE> {
    fn default() -> Self {
        Self(PhantomData)
    }
}

impl<T, C, const TAG: u32> Expected for Typed<T, C, TAG> {
    fn expecting(formatter: &mut std::fmt::Formatter) -> std::fmt::Result {
        write!(formatter, "{}", std::any::type_name::<T>())
    }
}

impl<T, C, const TAG: u32, const NULLABLE: bool> Tracker for TypedTracker<T, C, TAG, NULLABLE> {
    type Target = Option<Typed<T, C, TAG>>;

    fn allow_duplicates(&self) -> bool {
        false
    }
}

impl<'de, T, C, const TAG: u32, const NULLABLE: bool> TrackerDeserializer<'de>
    for TypedTracker<T, C, TAG, NULLABLE>
where
    T: serde::Deserialize<'de>,
{
    fn deserialize<D>(&mut self, value: &mut Self::Target, deserializer: D) -> Result<(), D::Error>
    where
        D: DeserializeContent<'de>,
    {
        *value = if NULLABLE {
            deserializer.deserialize::<Option<T>>()?.map(Typed::new)
        } else {
            Some(Typed::new(deserializer.deserialize::<T>()?))
        };
        Ok(())
    }
}
