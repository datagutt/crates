//! Reads JSON in the shape tinc gives a message, without a server.
//!
//! The REST server reads request bodies the same way: every field error is
//! collected rather than stopping at the first, and the message's
//! constraints are checked afterwards.

use crate::__private::{
    TincValidate, Tracker, TrackerDeserializer, TrackerFor, TrackerSharedState, TrackerWrapper,
    ValidationError, deserialize_tracker_target,
};

/// Why JSON could not be read into a message.
#[derive(Debug, thiserror::Error)]
#[non_exhaustive]
pub enum Error {
    /// The input is not JSON, or it ends early or has trailing data.
    #[error(transparent)]
    Json(#[from] serde_json::Error),
    /// The JSON was read, but fields are missing, unknown, of the wrong type
    /// or break their constraints.
    #[error("invalid message: {}", .0.iter().map(|v| format!("`{}`: {}", v.field, v.description)).collect::<Vec<_>>().join(", "))]
    Invalid(Vec<Violation>),
    /// A constraint could not be evaluated.
    #[error(transparent)]
    Validation(#[from] ValidationError),
}

/// One field that failed to read or validate.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Violation {
    /// The path of the field, such as `things["thing1"]`.
    pub field: String,
    /// What is wrong with it.
    pub description: String,
}

/// Reads a message from JSON bytes.
pub fn from_slice<T>(json: &[u8]) -> Result<T, Error>
where
    T: TincValidate + Default,
    <T as TrackerFor>::Tracker:
        TrackerWrapper + Tracker<Target = T> + Default + for<'de> TrackerDeserializer<'de>,
{
    let mut state = TrackerSharedState::default();
    let mut tracker = <<T as TrackerFor>::Tracker as Default>::default();
    let mut target = T::default();

    let mut de = serde_json::Deserializer::from_slice(json);
    deserialize_tracker_target(&mut state, &mut de, &mut tracker, &mut target)?;
    de.end()?;

    state.in_scope(|| target.validate(Some(&tracker)))?;

    if state.errors.is_empty() {
        Ok(target)
    } else {
        Err(Error::Invalid(
            state
                .errors
                .iter()
                .map(|error| Violation {
                    field: error.path.to_string(),
                    description: error.message().to_owned(),
                })
                .collect(),
        ))
    }
}

/// Reads a message from a JSON string.
pub fn from_str<T>(json: &str) -> Result<T, Error>
where
    T: TincValidate + Default,
    <T as TrackerFor>::Tracker:
        TrackerWrapper + Tracker<Target = T> + Default + for<'de> TrackerDeserializer<'de>,
{
    from_slice(json.as_bytes())
}
