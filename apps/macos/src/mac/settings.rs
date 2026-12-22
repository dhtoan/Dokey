// Dokey for macOS - user preferences.
// Copyright (c) 2026 Do Huy Toan. All rights reserved.

use std::sync::Once;

use dokey_core::{Language, Options};
use objc2::rc::Retained;
use objc2::runtime::AnyObject;
use objc2_foundation::{NSArray, NSDate, NSDictionary, NSLocale, NSNumber, NSString, NSUserDefaults};

use crate::apps::Tuning;
use crate::keys::SwitchHotkey;
use crate::l10n::decide_korean;
use crate::prefs::{self, key};

/// The standard user defaults, with Dokey's defaults registered on first use.
fn defaults() -> Retained<NSUserDefaults> {
    static REGISTER: Once = Once::new();
    let defaults = NSUserDefaults::standardUserDefaults();
    REGISTER.call_once(|| {
        let yes = || -> Retained<AnyObject> { NSNumber::new_bool(true).into() };
        let no = || -> Retained<AnyObject> { NSNumber::new_bool(false).into() };
        let number = |value: isize| -> Retained<AnyObject> { NSNumber::new_isize(value).into() };
        let values: [(&str, Retained<AnyObject>); 13] = [
            (key::VIETNAMESE, yes()),
            (key::METHOD, number(prefs::METHOD_TELEX)),
            (key::ENCODING, number(prefs::ENCODING_UNICODE)),
            (key::MODERN_TONE, yes()),
            (key::SPELLING, yes()),
            (key::HOTKEY, number(SwitchHotkey::ControlShift.raw_value())),
            (key::REMEMBER_PER_APP, yes()),
            (key::SLOW_MACHINE, no()),
            (key::QUICK_TELEX, no()),
            (key::UNDO_WITH_ESC, no()),
            (key::AUTO_UPDATE, yes()),
            (key::MACROS_ON, yes()),
            (key::MACRO_TEXT, NSString::from_str(prefs::SAMPLE_MACROS).into()),
        ];
        let names: Vec<Retained<NSString>> = values.iter().map(|(name, _)| NSString::from_str(name)).collect();
        let names: Vec<&NSString> = names.iter().map(|name| &**name).collect();
        let objects: Vec<Retained<AnyObject>> = values.into_iter().map(|(_, value)| value).collect();
        let dictionary = NSDictionary::from_retained_objects(&names, &objects);
        // SAFETY: the dictionary holds only strings and numbers, which are
        // property-list values, as `registerDefaults:` requires.
        unsafe { defaults.registerDefaults(&dictionary) };
    });
    defaults
}

fn flag(name: &str) -> bool {
    defaults().boolForKey(&NSString::from_str(name))
}

fn set_flag(name: &str, value: bool) {
    defaults().setBool_forKey(value, &NSString::from_str(name));
}

fn integer(name: &str) -> isize {
    defaults().integerForKey(&NSString::from_str(name))
}

fn set_integer(name: &str, value: isize) {
    defaults().setInteger_forKey(value, &NSString::from_str(name));
}

fn string(name: &str) -> Option<String> {
    defaults().stringForKey(&NSString::from_str(name)).map(|value| value.to_string())
}

fn set_object(name: &str, value: Option<&AnyObject>) {
    // SAFETY: every caller passes a property-list value (string, date, array
    // of strings, dictionary of numbers) or nil, which removes the default.
    unsafe { defaults().setObject_forKey(value, &NSString::from_str(name)) };
}

fn set_string(name: &str, value: Option<&str>) {
    let value = value.map(NSString::from_str);
    set_object(name, value.as_deref().map(|value| -> &AnyObject { value }));
}

/// An environment variable; these only exist for screenshots.
fn environment(name: &str) -> Option<String> {
    std::env::var(name).ok()
}

/// See `l10n::decide_korean`. Reads the defaults directly: the interface
/// language is needed before anything else.
pub fn interface_is_korean() -> bool {
    let chosen = NSUserDefaults::standardUserDefaults()
        .stringForKey(&NSString::from_str(key::UI_LANGUAGE))
        .map(|value| value.to_string());
    let preferred = NSLocale::preferredLanguages().firstObject().map(|value| value.to_string());
    decide_korean(environment("DOKEY_UI").as_deref(), chosen.as_deref(), preferred.as_deref())
}

pub fn vietnamese() -> bool {
    flag(key::VIETNAMESE)
}

pub fn set_vietnamese(on: bool) {
    set_flag(key::VIETNAMESE, on);
}

/// `prefs::METHOD_TELEX` or `prefs::METHOD_VNI`.
pub fn method() -> isize {
    integer(key::METHOD)
}

pub fn set_method(method: isize) {
    set_integer(key::METHOD, method);
}

/// `prefs::ENCODING_UNICODE` or `prefs::ENCODING_COMBINING`.
pub fn encoding() -> isize {
    integer(key::ENCODING)
}

pub fn set_encoding(encoding: isize) {
    set_integer(key::ENCODING, encoding);
}

pub fn modern_tone_style() -> bool {
    flag(key::MODERN_TONE)
}

pub fn set_modern_tone_style(on: bool) {
    set_flag(key::MODERN_TONE, on);
}

pub fn check_spelling() -> bool {
    flag(key::SPELLING)
}

pub fn set_check_spelling(on: bool) {
    set_flag(key::SPELLING, on);
}

pub fn hotkey() -> SwitchHotkey {
    SwitchHotkey::from_raw(integer(key::HOTKEY)).unwrap_or_default()
}

pub fn set_hotkey(hotkey: SwitchHotkey) {
    set_integer(key::HOTKEY, hotkey.raw_value());
}

pub fn remember_mode_per_app() -> bool {
    flag(key::REMEMBER_PER_APP)
}

pub fn set_remember_mode_per_app(on: bool) {
    set_flag(key::REMEMBER_PER_APP, on);
}

/// Adds extra pauses between synthetic events for older, slower Macs.
pub fn slow_machine_mode() -> bool {
    flag(key::SLOW_MACHINE)
}

pub fn set_slow_machine_mode(on: bool) {
    set_flag(key::SLOW_MACHINE, on);
}

/// Advanced, set with `defaults write`: see `AppKind::profile`.
pub fn tuning() -> Tuning {
    let Some(dictionary) = defaults().dictionaryForKey(&NSString::from_str(key::TUNING)) else {
        return Tuning::default();
    };
    let (names, values) = dictionary.to_vecs();
    let numbers = names.iter().zip(&values).filter_map(|(name, value)| {
        let number = value.downcast_ref::<NSNumber>()?;
        Some((name.to_string(), number.longLongValue()))
    });
    Tuning(numbers.collect())
}

pub fn debug_log() -> bool {
    flag(key::DEBUG_LOG)
}

/// Typing language: "vi" (default) or "ko" (Korean 2-beolsik). Chosen in the
/// menu or the control panel; still the same `language` key the hidden
/// prototype switch used (`defaults write com.dhtoan.dokey.mac language -string ko`).
pub fn language_code() -> &'static str {
    prefs::language_code(environment("DOKEY_LANG").as_deref(), string(key::LANGUAGE).as_deref())
}

pub fn set_language_code(code: &str) {
    set_string(key::LANGUAGE, Some(code));
}

pub fn korean() -> bool {
    language_code() == "ko"
}

pub fn language() -> Language {
    prefs::language_from_code(language_code())
}

pub fn quick_telex() -> bool {
    flag(key::QUICK_TELEX)
}

pub fn set_quick_telex(on: bool) {
    set_flag(key::QUICK_TELEX, on);
}

/// Esc while a word has marks shows the keys as typed (tiếng -> tieesng).
pub fn undo_with_esc() -> bool {
    flag(key::UNDO_WITH_ESC)
}

pub fn set_undo_with_esc(on: bool) {
    set_flag(key::UNDO_WITH_ESC, on);
}

pub fn macros_enabled() -> bool {
    flag(key::MACROS_ON)
}

pub fn set_macros_enabled(on: bool) {
    set_flag(key::MACROS_ON, on);
}

pub fn macro_text() -> String {
    string(key::MACRO_TEXT).unwrap_or_default()
}

pub fn set_macro_text(text: &str) {
    set_string(key::MACRO_TEXT, Some(text));
}

/// Number of shortcuts in `macro_text`.
pub fn macro_count() -> usize {
    prefs::macro_count(&macro_text())
}

/// The shortcut lines the engine gets: none while shortcuts are switched off.
pub fn active_macros() -> String {
    if macros_enabled() {
        macro_text()
    } else {
        String::new()
    }
}

/// Apps where Dokey never types Vietnamese.
pub fn excluded_apps() -> Vec<String> {
    let Some(list) = defaults().stringArrayForKey(&NSString::from_str(key::EXCLUDED)) else {
        return Vec::new();
    };
    list.iter().map(|id| id.to_string()).collect()
}

pub fn set_excluded_apps(apps: &[String]) {
    let ids: Vec<Retained<NSString>> = apps.iter().map(|id| NSString::from_str(id)).collect();
    let array = NSArray::from_retained_slice(&ids);
    set_object(key::EXCLUDED, Some(&array));
}

/// Seconds since 1970 of the last look for a new release.
pub fn last_update_check() -> Option<f64> {
    let value = defaults().objectForKey(&NSString::from_str(key::LAST_UPDATE_CHECK))?;
    Some(value.downcast_ref::<NSDate>()?.timeIntervalSince1970())
}

pub fn set_last_update_check_now() {
    // `+[NSDate date]`: `+now` only exists since macOS 10.15.
    set_object(key::LAST_UPDATE_CHECK, Some(&NSDate::date()));
}

/// Look for a new release in the background (twice a day) and tell the user.
pub fn auto_check_updates() -> bool {
    flag(key::AUTO_UPDATE)
}

pub fn set_auto_check_updates(on: bool) {
    set_flag(key::AUTO_UPDATE, on);
}

/// A release the user chose to skip: no reminder for it, only for newer ones.
pub fn skipped_version() -> Option<String> {
    string(key::SKIPPED_VERSION)
}

pub fn set_skipped_version(version: Option<&str>) {
    set_string(key::SKIPPED_VERSION, version);
}

/// The version that installed an update and relaunched, so the new copy can say so.
pub fn updated_from() -> Option<String> {
    string(key::UPDATED_FROM)
}

pub fn set_updated_from(version: Option<&str>) {
    set_string(key::UPDATED_FROM, version);
}

fn per_app_modes() -> Vec<(Retained<NSString>, Retained<AnyObject>)> {
    let Some(modes) = defaults().dictionaryForKey(&NSString::from_str(key::PER_APP_MODES)) else {
        return Vec::new();
    };
    let (ids, values) = modes.to_vecs();
    ids.into_iter().zip(values).collect()
}

pub fn saved_mode(bundle_id: &str) -> Option<bool> {
    let modes = per_app_modes();
    let (_, value) = modes.iter().find(|(id, _)| id.to_string() == bundle_id)?;
    Some(value.downcast_ref::<NSNumber>()?.boolValue())
}

pub fn save_mode(vietnamese: bool, bundle_id: &str) {
    let mut modes = per_app_modes();
    // Like the Swift app: a dictionary holding anything but numbers is replaced.
    if modes.iter().any(|(_, value)| value.downcast_ref::<NSNumber>().is_none()) {
        modes.clear();
    }
    modes.retain(|(id, _)| id.to_string() != bundle_id);
    modes.push((NSString::from_str(bundle_id), NSNumber::new_bool(vietnamese).into()));
    let ids: Vec<&NSString> = modes.iter().map(|(id, _)| &**id).collect();
    let values: Vec<Retained<AnyObject>> = modes.iter().map(|(_, value)| value.clone()).collect();
    let dictionary = NSDictionary::from_retained_objects(&ids, &values);
    set_object(key::PER_APP_MODES, Some(&dictionary));
}

pub fn engine_options() -> Options {
    prefs::engine_options(method(), encoding(), modern_tone_style(), check_spelling(), quick_telex())
}
