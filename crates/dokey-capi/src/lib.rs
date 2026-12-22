// Dokey Core - C API for platform layers (Swift, C++, Kotlin/JNI...).
// Copyright (c) 2026 Do Huy Toan. All rights reserved.
//
// The declarations live in include/dokey/dokey.h. Every function accepts a
// null engine (and does nothing), so a platform layer cannot crash Dokey by
// calling in the wrong order.

#![allow(non_camel_case_types, clippy::missing_safety_doc)]

use std::ffi::{c_char, c_int, CStr};

use dokey_core::{parse_macros, Dokey, Edit, Encoding, InputMethod, Language, Options};

pub const DOKEY_TELEX: c_int = 0;
pub const DOKEY_VNI: c_int = 1;
pub const DOKEY_UNICODE: c_int = 0;
pub const DOKEY_UNICODE_COMBINING: c_int = 1;
pub const DOKEY_LANG_VIETNAMESE: c_int = 0;
pub const DOKEY_LANG_KOREAN: c_int = 1;

/// Large enough for text shortcuts (macros).
pub const DOKEY_MAX_EDIT: usize = 256;

#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct dokey_options {
    pub method: c_int,
    pub encoding: c_int,
    pub modern_tone_style: c_int,
    pub check_spelling: c_int,
    pub quick_telex: c_int,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct dokey_edit {
    /// Characters to delete first.
    pub backspaces: c_int,
    /// UTF-16 units in `text`.
    pub length: c_int,
    /// Text to insert.
    pub text: [u16; DOKEY_MAX_EDIT],
}

/// Opaque engine handle.
pub struct dokey_engine {
    inner: Dokey,
}

fn convert(options: Option<&dokey_options>) -> Options {
    let Some(o) = options else {
        return Options::default();
    };
    Options {
        method: if o.method == DOKEY_VNI { InputMethod::Vni } else { InputMethod::Telex },
        encoding: if o.encoding == DOKEY_UNICODE_COMBINING { Encoding::UnicodeCombining } else { Encoding::Unicode },
        modern_tone_style: o.modern_tone_style != 0,
        check_spelling: o.check_spelling != 0,
        quick_telex: o.quick_telex != 0,
    }
}

/// Copies `edit` into `out`. Returns 1 when the platform must apply it.
fn to_c(engine: &mut dokey_engine, edit: Edit, out: &mut dokey_edit) -> c_int {
    out.backspaces = 0;
    out.length = 0;
    if !edit.handled {
        return 0;
    }
    let units: Vec<u16> = edit.insert.encode_utf16().collect();
    let backspaces = c_int::try_from(edit.backspaces).ok();
    match backspaces {
        Some(backspaces) if units.len() <= DOKEY_MAX_EDIT => {
            out.backspaces = backspaces;
            out.length = units.len() as c_int;
            out.text[..units.len()].copy_from_slice(&units);
            1
        }
        _ => {
            engine.inner.reset(); // cannot express it: give up on this word
            0
        }
    }
}

#[no_mangle]
pub unsafe extern "C" fn dokey_create(options: *const dokey_options) -> *mut dokey_engine {
    // SAFETY: the caller passes null or a valid dokey_options.
    let options = convert(unsafe { options.as_ref() });
    Box::into_raw(Box::new(dokey_engine { inner: Dokey::new(options) }))
}

#[no_mangle]
pub unsafe extern "C" fn dokey_set_options(engine: *mut dokey_engine, options: *const dokey_options) {
    // SAFETY: the caller passes null or pointers obtained from this API.
    if let Some(engine) = unsafe { engine.as_mut() } {
        // SAFETY: `options` is null or points to a `dokey_options` the caller keeps alive for this call.
        let options = unsafe { options.as_ref() };
        engine.inner.set_options(convert(options));
    }
}

#[no_mangle]
pub unsafe extern "C" fn dokey_set_language(engine: *mut dokey_engine, language: c_int) {
    // SAFETY: null or a handle from dokey_create.
    if let Some(engine) = unsafe { engine.as_mut() } {
        let language = if language == DOKEY_LANG_KOREAN { Language::Korean } else { Language::Vietnamese };
        engine.inner.set_language(language);
    }
}

/// Returns 1 if the platform must apply `out` and swallow the key, 0 if the
/// original key should go through unchanged.
#[no_mangle]
pub unsafe extern "C" fn dokey_key(engine: *mut dokey_engine, ch: u32, out: *mut dokey_edit) -> c_int {
    // SAFETY: null or valid pointers, per the header.
    let (Some(engine), Some(out)) = (unsafe { engine.as_mut() }, unsafe { out.as_mut() }) else {
        return 0;
    };
    let Some(ch) = char::from_u32(ch) else {
        // Not a character (a lone surrogate): it moves the caret like any key we do not know.
        engine.inner.reset();
        out.backspaces = 0;
        out.length = 0;
        return 0;
    };
    let edit = engine.inner.key(ch);
    to_c(engine, edit, out)
}

#[no_mangle]
pub unsafe extern "C" fn dokey_backspace(engine: *mut dokey_engine) {
    // SAFETY: null or a handle from dokey_create.
    if let Some(engine) = unsafe { engine.as_mut() } {
        engine.inner.backspace();
    }
}

#[no_mangle]
pub unsafe extern "C" fn dokey_backspace_edit(engine: *mut dokey_engine, out: *mut dokey_edit) -> c_int {
    // SAFETY: null or valid pointers, per the header.
    let (Some(engine), Some(out)) = (unsafe { engine.as_mut() }, unsafe { out.as_mut() }) else {
        return 0;
    };
    let edit = engine.inner.backspace_edit();
    to_c(engine, edit, out)
}

#[no_mangle]
pub unsafe extern "C" fn dokey_undo(engine: *mut dokey_engine, out: *mut dokey_edit) -> c_int {
    // SAFETY: null or valid pointers, per the header.
    let (Some(engine), Some(out)) = (unsafe { engine.as_mut() }, unsafe { out.as_mut() }) else {
        return 0;
    };
    let edit = engine.inner.undo();
    to_c(engine, edit, out)
}

/// Text shortcuts as UTF-8 lines "shortcut=expansion" (or
/// "shortcut:expansion"); lines starting with # are comments. NULL or ""
/// turns them off.
#[no_mangle]
pub unsafe extern "C" fn dokey_set_macros(engine: *mut dokey_engine, utf8_lines: *const c_char) {
    // SAFETY: null or a handle from dokey_create.
    let Some(engine) = (unsafe { engine.as_mut() }) else {
        return;
    };
    let lines = if utf8_lines.is_null() {
        String::new()
    } else {
        // SAFETY: the caller passes a NUL-terminated string.
        unsafe { CStr::from_ptr(utf8_lines) }.to_string_lossy().into_owned()
    };
    engine.inner.set_macros(&parse_macros(&lines));
}

#[no_mangle]
pub unsafe extern "C" fn dokey_reset(engine: *mut dokey_engine) {
    // SAFETY: null or a handle from dokey_create.
    if let Some(engine) = unsafe { engine.as_mut() } {
        engine.inner.reset();
    }
}

#[no_mangle]
pub unsafe extern "C" fn dokey_destroy(engine: *mut dokey_engine) {
    if !engine.is_null() {
        // SAFETY: the handle came from dokey_create and is not used again.
        drop(unsafe { Box::from_raw(engine) });
    }
}

/// The version of Dokey Core, as a NUL-terminated string ("0.6.0").
#[no_mangle]
pub extern "C" fn dokey_version() -> *const c_char {
    concat!(env!("CARGO_PKG_VERSION"), "\0").as_ptr().cast()
}

#[cfg(test)]
mod tests {
    use super::*;

    const OPTIONS: dokey_options = dokey_options {
        method: DOKEY_TELEX,
        encoding: DOKEY_UNICODE,
        modern_tone_style: 1,
        check_spelling: 1,
        quick_telex: 0,
    };

    fn blank() -> dokey_edit {
        dokey_edit { backspaces: 0, length: 0, text: [0; DOKEY_MAX_EDIT] }
    }

    #[test]
    fn typing_through_the_c_api() {
        // SAFETY: the engine and the edit are live for every call, and the engine is destroyed once.
        unsafe {
            let engine = dokey_create(&OPTIONS);
            let mut edit = blank();
            assert_eq!(dokey_key(engine, 'a' as u32, &mut edit), 0);
            assert_eq!(dokey_key(engine, 'a' as u32, &mut edit), 1);
            assert_eq!((edit.backspaces, edit.length, edit.text[0]), (1, 1, 0x00E2));
            dokey_destroy(engine);
        }
    }

    #[test]
    fn macros_undo_and_backspace() {
        // SAFETY: as above; the macro text is a NUL-terminated C string literal.
        unsafe {
            let engine = dokey_create(&OPTIONS);
            let mut edit = blank();
            dokey_set_macros(engine, c"# comment\nbtw = by the way\r\nvn:Vi\u{1EC7}t Nam\n".as_ptr());
            for c in "btw".chars() {
                dokey_key(engine, c as u32, &mut edit);
            }
            // "btw" -> "by the way ": keeps the b.
            assert_eq!(dokey_key(engine, ' ' as u32, &mut edit), 1);
            assert_eq!((edit.backspaces, edit.length), (2, 10));
            for c in "tieengs".chars() {
                dokey_key(engine, c as u32, &mut edit);
            }
            assert_eq!(dokey_undo(engine, &mut edit), 1);
            assert!(edit.length >= 4);
            dokey_reset(engine);
            for c in "hoanf".chars() {
                dokey_key(engine, c as u32, &mut edit);
            }
            assert_eq!(dokey_backspace_edit(engine, &mut edit), 0);
            dokey_set_language(engine, DOKEY_LANG_KOREAN);
            for c in "gks".chars() {
                dokey_key(engine, c as u32, &mut edit);
            }
            assert_eq!(String::from_utf16_lossy(&edit.text[..edit.length as usize]), "한");
            dokey_destroy(engine);
        }
    }

    #[test]
    fn null_and_invalid_input_are_ignored() {
        // SAFETY: NULL is the input under test; every other pointer is live for its call.
        unsafe {
            let mut edit = blank();
            assert_eq!(dokey_key(std::ptr::null_mut(), 'a' as u32, &mut edit), 0);
            dokey_backspace(std::ptr::null_mut());
            dokey_reset(std::ptr::null_mut());
            dokey_destroy(std::ptr::null_mut());
            let engine = dokey_create(std::ptr::null());
            assert_eq!(dokey_key(engine, 'a' as u32, std::ptr::null_mut()), 0);
            assert_eq!(dokey_key(engine, 0xD800, &mut edit), 0);
            dokey_set_macros(engine, std::ptr::null());
            dokey_destroy(engine);
            assert!(!dokey_version().is_null());
        }
    }

    #[test]
    fn an_edit_too_long_for_the_buffer_passes_through() {
        // SAFETY: `long` ends with a NUL and outlives the call that reads it.
        unsafe {
            let engine = dokey_create(&OPTIONS);
            let mut edit = blank();
            let long = format!("big = {}\0", "x".repeat(DOKEY_MAX_EDIT + 10));
            dokey_set_macros(engine, long.as_ptr().cast());
            for c in "big".chars() {
                dokey_key(engine, c as u32, &mut edit);
            }
            assert_eq!(dokey_key(engine, ' ' as u32, &mut edit), 0);
            assert_eq!((edit.backspaces, edit.length), (0, 0));
            dokey_destroy(engine);
        }
    }
}
