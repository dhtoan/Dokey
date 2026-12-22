// Dokey for macOS - start at login.
// Copyright (c) 2026 Do Huy Toan. All rights reserved.
//
// macOS 13+ uses SMAppService; older systems get a per-user LaunchAgent.

use std::path::Path;

use objc2::rc::Retained;
use objc2::runtime::{AnyClass, AnyObject};
use objc2::{available, msg_send};
use objc2_foundation::{NSBundle, NSError, NSHomeDirectory, NSInteger};

use super::util::ns;
use crate::l10n::tr;
use crate::launch_agent;

// SMAppService lives in ServiceManagement. The framework itself exists on
// every macOS Dokey supports, so linking it is safe; the class is looked up
// by name because it is missing before macOS 13.
#[link(name = "ServiceManagement", kind = "framework")]
extern "C" {}

/// `SMAppService.Status.enabled`
const STATUS_ENABLED: NSInteger = 1;

/// `SMAppService.mainApp`, on the systems that have it.
fn main_app_service() -> Option<Retained<AnyObject>> {
    if !available!(macos = 13.0) {
        return None;
    }
    let class = AnyClass::get(c"SMAppService").or_else(|| {
        // The framework is linked, so this is not expected to be needed.
        let framework = NSBundle::bundleWithPath(&ns("/System/Library/Frameworks/ServiceManagement.framework"))?;
        // SAFETY: loads a system framework, whose initialisers are trusted.
        unsafe { framework.load() }.then(|| AnyClass::get(c"SMAppService")).flatten()
    })?;
    // SAFETY: `+[SMAppService mainAppService]` takes no arguments and returns
    // an object that is never nil.
    Some(unsafe { msg_send![class, mainAppService] })
}

fn agent_path() -> String {
    launch_agent::path(&NSHomeDirectory().to_string())
}

pub fn is_enabled() -> bool {
    if let Some(service) = main_app_service() {
        // SAFETY: `status` takes no arguments and returns an NSInteger enum.
        let status: NSInteger = unsafe { msg_send![&*service, status] };
        return status == STATUS_ENABLED;
    }
    Path::new(&agent_path()).exists()
}

/// Returns an error message, or `None` on success.
pub fn set_enabled(enabled: bool) -> Option<String> {
    if let Some(service) = main_app_service() {
        // SAFETY: both methods take a pointer to an NSError out-parameter and
        // return whether they succeeded, which is what `_` stands for.
        let result: Result<(), Retained<NSError>> = unsafe {
            if enabled {
                msg_send![&*service, registerAndReturnError: _]
            } else {
                msg_send![&*service, unregisterAndReturnError: _]
            }
        };
        return result.err().map(|error| error.localizedDescription().to_string());
    }
    let result = if enabled { write_agent() } else { remove_agent() };
    result.err()
}

fn write_agent() -> Result<(), String> {
    let Some(executable) = NSBundle::mainBundle().executablePath() else {
        return Err(tr("Không tìm thấy tệp chạy của Dokey.", "Dokey 실행 파일을 찾을 수 없습니다.").to_string());
    };
    let path = agent_path();
    let describe = |error: std::io::Error| error.to_string();
    if let Some(folder) = Path::new(&path).parent() {
        std::fs::create_dir_all(folder).map_err(describe)?;
    }
    // Written beside the final file and then renamed, so that launchd never
    // sees half a property list.
    let temporary = format!("{path}.tmp");
    std::fs::write(&temporary, launch_agent::plist(&executable.to_string())).map_err(describe)?;
    std::fs::rename(&temporary, &path).map_err(|error| {
        // Nothing useful can be done if the leftover cannot be removed either.
        let _ = std::fs::remove_file(&temporary);
        describe(error)
    })
}

fn remove_agent() -> Result<(), String> {
    let path = agent_path();
    if !Path::new(&path).exists() {
        return Ok(());
    }
    std::fs::remove_file(&path).map_err(|error| error.to_string())
}
