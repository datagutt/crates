//! Generated tinc message types in a crate that has no server runtime.
//!
//! `tinc` is used with `default-features = false, features = ["prost"]` and
//! the build script turns off the client and server codegen, so this crate
//! builds for `wasm32-unknown-unknown`. The exported functions keep the
//! protobuf and JSON code paths in the release binary, which makes its size a
//! fair measure of what the slim types cost.

use prost::Message;

#[allow(clippy::all, missing_docs)]
pub mod pb {
    tinc::include_proto!("slim");
}

/// Held in `Lantern.settings`, which carries it as JSON bytes on the wire.
#[derive(Debug, Clone, Default, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Settings {
    /// From 0 to 1.
    pub brightness: f32,
    /// Whether the flame flickers.
    pub flicker: bool,
}

/// Decodes a protobuf `Lantern` and returns it as JSON.
pub fn proto_to_json(proto: &[u8]) -> Result<Vec<u8>, String> {
    let lantern = pb::Lantern::decode(proto).map_err(|err| err.to_string())?;
    serde_json::to_vec(&lantern).map_err(|err| err.to_string())
}

/// Reads a `Lantern` from JSON, checks its constraints and returns it as
/// protobuf.
pub fn json_to_proto(json: &[u8]) -> Result<Vec<u8>, String> {
    let lantern: pb::Lantern = tinc::json::from_slice(json).map_err(|err| err.to_string())?;
    Ok(lantern.encode_to_vec())
}

/// Allocates `len` bytes in the module's memory for the host to write into.
#[unsafe(no_mangle)]
pub extern "C" fn slim_alloc(len: usize) -> *mut u8 {
    let mut buf = Vec::<u8>::with_capacity(len);
    let ptr = buf.as_mut_ptr();
    std::mem::forget(buf);
    ptr
}

/// Frees a buffer from [`slim_alloc`] or one returned by a conversion.
///
/// # Safety
///
/// `ptr` and `len` must describe a buffer this module handed out.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn slim_free(ptr: *mut u8, len: usize) {
    // SAFETY: the caller passes back a buffer that was allocated with this
    // capacity by `slim_alloc` or `into_raw`.
    drop(unsafe { Vec::from_raw_parts(ptr, 0, len) });
}

/// Converts a protobuf `Lantern` at `ptr` into JSON. Writes the length of the
/// result to `out_len` and returns it, or null when the input is invalid.
///
/// # Safety
///
/// `ptr` and `len` must describe readable memory and `out_len` must be
/// writable.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn slim_proto_to_json(
    ptr: *const u8,
    len: usize,
    out_len: *mut usize,
) -> *mut u8 {
    // SAFETY: the caller guarantees `ptr` and `len` describe readable memory.
    let input = unsafe { std::slice::from_raw_parts(ptr, len) };
    match proto_to_json(input) {
        // SAFETY: the caller guarantees `out_len` is writable.
        Ok(json) => unsafe { into_raw(json, out_len) },
        Err(_) => std::ptr::null_mut(),
    }
}

/// Converts a JSON `Lantern` at `ptr` into protobuf. Writes the length of the
/// result to `out_len` and returns it, or null when the input is invalid.
///
/// # Safety
///
/// `ptr` and `len` must describe readable memory and `out_len` must be
/// writable.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn slim_json_to_proto(
    ptr: *const u8,
    len: usize,
    out_len: *mut usize,
) -> *mut u8 {
    // SAFETY: the caller guarantees `ptr` and `len` describe readable memory.
    let input = unsafe { std::slice::from_raw_parts(ptr, len) };
    match json_to_proto(input) {
        // SAFETY: the caller guarantees `out_len` is writable.
        Ok(proto) => unsafe { into_raw(proto, out_len) },
        Err(_) => std::ptr::null_mut(),
    }
}

unsafe fn into_raw(mut bytes: Vec<u8>, out_len: *mut usize) -> *mut u8 {
    bytes.shrink_to_fit();
    // SAFETY: the caller guarantees `out_len` is writable.
    unsafe { *out_len = bytes.len() };
    let ptr = bytes.as_mut_ptr();
    std::mem::forget(bytes);
    ptr
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn json_is_checked_against_the_constraints() {
        let err = json_to_proto(
            br#"{"name": "", "colour": "AMBER", "settings": {"brightness": 1, "flicker": false}, "lit_at": null}"#,
        )
        .unwrap_err();
        assert!(err.contains("`name`"), "{err}");
    }

    #[test]
    fn proto_round_trips_through_json() {
        let lantern = pb::Lantern {
            name: "wisp".into(),
            colour: pb::Colour::Teal as i32,
            settings: Some(
                Settings {
                    brightness: 0.5,
                    flicker: true,
                }
                .into(),
            ),
            lit_at: None,
            fuel: Some(pb::lantern::Fuel::Oil(3)),
        };
        let json = proto_to_json(&lantern.encode_to_vec()).unwrap();
        let value: serde_json::Value = serde_json::from_slice(&json).unwrap();
        assert_eq!(value["name"], "wisp");
        assert_eq!(value["settings"]["flicker"], true);
        assert_eq!(json_to_proto(&json).unwrap(), lantern.encode_to_vec());
    }
}
