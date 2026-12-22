// Dokey for macOS - reading what other apps publish through Accessibility.
// Copyright (c) 2026 Do Huy Toan. All rights reserved.

use std::ptr::{self, NonNull};

use objc2_application_services::{AXError, AXUIElement};
use objc2_core_foundation::{CFRetained, CFString, CFType};

/// The value of an accessibility attribute ("AXFocusedWindow", "AXTitle"…),
/// or `None` when the element has none or does not answer.
pub fn copy_attribute(element: &AXUIElement, attribute: &'static str) -> Option<CFRetained<CFType>> {
    let attribute = CFString::from_static_str(attribute);
    let mut value: *const CFType = ptr::null();
    // SAFETY: `value` is a valid place for the result.
    let error = unsafe { element.copy_attribute_value(&attribute, NonNull::from(&mut value)) };
    let value = NonNull::new(value.cast_mut())?;
    // SAFETY: a "copy" function hands over one reference to a valid object.
    let value = unsafe { CFRetained::from_raw(value) };
    (error == AXError::Success).then_some(value)
}

/// The process an accessibility element belongs to.
pub fn process_of(element: &AXUIElement) -> Option<i32> {
    let mut pid = 0;
    // SAFETY: `pid` is a valid place for the result.
    let error = unsafe { element.pid(NonNull::from(&mut pid)) };
    (error == AXError::Success).then_some(pid)
}
