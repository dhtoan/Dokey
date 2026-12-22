// Dokey for Windows - finds a newer release on GitHub and installs it in place.
// Copyright (c) 2026 Do Huy Toan. All rights reserved.

use std::ffi::c_void;
use std::fs::{self, File, OpenOptions};
use std::io::{Read, Write};
use std::marker::PhantomData;
use std::os::windows::ffi::OsStrExt;
use std::os::windows::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};
use std::ptr::{null, null_mut};
use std::slice;

use windows_sys::core::GUID;
use windows_sys::Win32::Foundation::{GetLastError, ERROR_INVALID_NAME};
use windows_sys::Win32::Globalization::{CompareStringOrdinal, CSTR_EQUAL};
use windows_sys::Win32::Networking::WinHttp::{
    WinHttpCloseHandle, WinHttpConnect, WinHttpCrackUrl, WinHttpOpen, WinHttpOpenRequest, WinHttpQueryHeaders,
    WinHttpReadData, WinHttpReceiveResponse, WinHttpSendRequest, WinHttpSetOption, WinHttpSetTimeouts, URL_COMPONENTS,
    WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY, WINHTTP_FLAG_SECURE, WINHTTP_INTERNET_SCHEME_HTTPS,
    WINHTTP_OPTION_REDIRECT_POLICY, WINHTTP_OPTION_REDIRECT_POLICY_DISALLOW_HTTPS_TO_HTTP, WINHTTP_QUERY_FLAG_NUMBER,
    WINHTTP_QUERY_STATUS_CODE,
};
use windows_sys::Win32::Security::Cryptography::{
    BCryptCloseAlgorithmProvider, BCryptCreateHash, BCryptDestroyHash, BCryptFinishHash, BCryptHashData,
    BCryptOpenAlgorithmProvider, BCRYPT_ALG_HANDLE, BCRYPT_HASH_HANDLE, BCRYPT_SHA256_ALGORITHM,
};
use windows_sys::Win32::Storage::FileSystem::{
    GetFileVersionInfoSizeW, GetFileVersionInfoW, VerQueryValueW, FILE_SHARE_READ, VS_FIXEDFILEINFO,
};
use windows_sys::Win32::System::Com::CoTaskMemFree;
use windows_sys::Win32::UI::Shell::{
    FOLDERID_ProgramFiles, FOLDERID_ProgramFilesX86, SHGetKnownFolderPath, ShellExecuteExW, SEE_MASK_NOASYNC,
    SHELLEXECUTEINFOW,
};
use windows_sys::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;

use crate::release::{file_version_matches, hex, installer_arguments, parse_release, Release};
use crate::util::{from_wide, tr, wide, APP_VERSION};

const LATEST_URL: &str = "https://api.github.com/repos/dhtoan/Dokey/releases/latest";

/// A release is a few KB.
const MAX_RELEASE_BYTES: usize = 4 * 1024 * 1024;

/// The installer is a few MB. Nothing larger than this is downloaded, also
/// when GitHub gave no size or a senseless one.
const MAX_INSTALLER_BYTES: u64 = 512 * 1024 * 1024;

/// `dwSignature` of every VS_FIXEDFILEINFO.
const VERSION_SIGNATURE: u32 = 0xFEEF_04BD;

/// A path as NUL-terminated UTF-16. `None` when it has a NUL inside: Win32
/// would take the part before it for the whole path.
fn wide_path(path: &Path) -> Option<Vec<u16>> {
    let mut text: Vec<u16> = path.as_os_str().encode_wide().collect();
    if text.contains(&0) {
        return None;
    }
    text.push(0);
    Some(text)
}

// ---- HTTP ------------------------------------------------------------------------------

/// A WinHTTP handle, closed on drop.
struct Internet(*mut c_void);

impl Internet {
    fn new(handle: *mut c_void) -> Option<Internet> {
        (!handle.is_null()).then_some(Internet(handle))
    }
}

impl Drop for Internet {
    fn drop(&mut self) {
        // SAFETY: the handle is open and this is its only owner.
        unsafe { WinHttpCloseHandle(self.0) };
    }
}

/// Host, port and path with query of an https URL. `None` for any other URL.
fn crack_https_url(url: &str) -> Option<(String, u16, String)> {
    if url.contains('\0') {
        return None; // WinHTTP would read the URL up to there only
    }
    let url = wide(url);
    let (mut host, mut path) = ([0u16; 256], [0u16; 2048]);
    let mut parts = URL_COMPONENTS {
        dwStructSize: size_of::<URL_COMPONENTS>() as u32,
        lpszHostName: host.as_mut_ptr(),
        dwHostNameLength: host.len() as u32,
        lpszUrlPath: path.as_mut_ptr(),
        dwUrlPathLength: path.len() as u32,
        ..Default::default()
    };
    // SAFETY: the URL is NUL-terminated (length 0: up to the NUL) and the two
    // buffers have the lengths given; a part that does not fit makes the call fail.
    let cracked = unsafe { WinHttpCrackUrl(url.as_ptr(), 0, 0, &mut parts) };
    if cracked == 0 || parts.nScheme != WINHTTP_INTERNET_SCHEME_HTTPS {
        return None;
    }
    // The extra information is not asked for, so WinHTTP leaves it on the
    // path: the query, which is sent, and then the fragment, which never is.
    let target = from_wide(&path).split('#').next().unwrap_or_default().to_string();
    Some((from_wide(&host), parts.nPort, target))
}

/// Where the body of a reply goes.
enum Sink<'a> {
    /// A small reply, kept in memory: the release as JSON.
    Memory(&'a mut Vec<u8>),
    /// The installer: `expected` bytes (0: unknown), each block reported to
    /// `progress`, which returns `false` to cancel.
    File { file: &'a mut File, expected: u64, progress: &'a mut dyn FnMut(u64, u64) -> bool },
}

/// Why a GET failed: the status when the server answered with something other
/// than 200, `None` for the rest.
type Failure = Option<u32>;

/// No connection, a broken or oversized transfer, cancelled.
const FAILED: Failure = None;

/// GET over HTTPS; the body goes to `sink`.
fn http_get(url: &str, mut sink: Sink) -> Result<(), Failure> {
    let (host, port, target) = crack_https_url(url).ok_or(FAILED)?;
    let (host, target) = (wide(&host), wide(&target));
    let agent = wide(&format!("Dokey/{APP_VERSION} (Windows)"));
    // SAFETY: the agent is NUL-terminated; no proxy name and no bypass list are given.
    let session = unsafe { WinHttpOpen(agent.as_ptr(), WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY, null(), null(), 0) };
    let session = Internet::new(session).ok_or(FAILED)?;
    // SAFETY: the session is open. Resolve, connect, send, receive, in milliseconds.
    unsafe { WinHttpSetTimeouts(session.0, 15_000, 15_000, 20_000, 60_000) };
    // SAFETY: the session is open and the host is NUL-terminated.
    let connection = Internet::new(unsafe { WinHttpConnect(session.0, host.as_ptr(), port, 0) }).ok_or(FAILED)?;
    let verb = wide("GET");
    // SAFETY: the connection is open, verb and target are NUL-terminated; the
    // default HTTP version, no referrer and the default accept types are null.
    let request = unsafe {
        WinHttpOpenRequest(connection.0, verb.as_ptr(), target.as_ptr(), null(), null(), null(), WINHTTP_FLAG_SECURE)
    };
    let request = Internet::new(request).ok_or(FAILED)?;
    // GitHub redirects the download to another host. WinHTTP follows that, but
    // never from https to http: its default, set here because the download
    // counts on it.
    let policy: u32 = WINHTTP_OPTION_REDIRECT_POLICY_DISALLOW_HTTPS_TO_HTTP;
    let (option, length) = (std::ptr::from_ref(&policy).cast(), size_of::<u32>() as u32);
    // SAFETY: the request is open; the option is the one u32 that `option` points at.
    if unsafe { WinHttpSetOption(request.0, WINHTTP_OPTION_REDIRECT_POLICY, option, length) } == 0 {
        return Err(FAILED);
    }
    let headers = wide(match sink {
        Sink::Memory(_) => "Accept: application/vnd.github+json\r\n",
        Sink::File { .. } => "Accept: application/octet-stream\r\n",
    });
    // SAFETY: the request is open; the headers are NUL-terminated (length -1:
    // up to the NUL) and there is no request body.
    let answered = unsafe {
        WinHttpSendRequest(request.0, headers.as_ptr(), u32::MAX, null(), 0, 0, 0) != 0
            && WinHttpReceiveResponse(request.0, null_mut()) != 0
    };
    if !answered {
        return Err(FAILED);
    }
    let (mut status, mut size) = (0u32, size_of::<u32>() as u32);
    // SAFETY: the request has its response; the status goes to the `size` bytes of `status`.
    let queried = unsafe {
        WinHttpQueryHeaders(
            request.0,
            WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER,
            null(),
            std::ptr::from_mut(&mut status).cast(),
            &mut size,
            null_mut(),
        )
    };
    if queried == 0 {
        return Err(FAILED);
    }
    if status != 200 {
        return Err((status != 0).then_some(status));
    }

    let mut received = 0u64;
    let mut buffer = vec![0u8; 64 * 1024];
    loop {
        let mut read = 0u32;
        // SAFETY: the buffer has the length given.
        let ok = unsafe { WinHttpReadData(request.0, buffer.as_mut_ptr().cast(), buffer.len() as u32, &mut read) };
        if ok == 0 {
            return Err(FAILED);
        }
        if read == 0 {
            return Ok(());
        }
        let block = buffer.get(..read as usize).ok_or(FAILED)?;
        received += u64::from(read);
        match &mut sink {
            Sink::Memory(body) => {
                if body.len() + block.len() > MAX_RELEASE_BYTES {
                    return Err(FAILED);
                }
                body.extend_from_slice(block);
            }
            Sink::File { file, expected, progress } => {
                // More than GitHub announced, or than any installer: not even written.
                let limit = if *expected == 0 { MAX_INSTALLER_BYTES } else { MAX_INSTALLER_BYTES.min(*expected) };
                if received > limit {
                    return Err(FAILED);
                }
                file.write_all(block).map_err(|_| FAILED)?;
                if !(*progress)(received, *expected) {
                    return Err(FAILED);
                }
            }
        }
    }
}

/// The latest release. Blocks: call it off the UI thread.
pub fn fetch_latest_release() -> Option<Release> {
    let mut body = Vec::new();
    http_get(LATEST_URL, Sink::Memory(&mut body)).ok()?;
    parse_release(&String::from_utf8_lossy(&body))
}

// ---- SHA-256 -----------------------------------------------------------------------------

/// The SHA-256 provider of Windows, closed on drop.
struct Algorithm(BCRYPT_ALG_HANDLE);

impl Algorithm {
    fn sha256() -> Option<Algorithm> {
        let mut handle = null_mut();
        // SAFETY: a valid out pointer and algorithm name; null: the default provider.
        let status = unsafe { BCryptOpenAlgorithmProvider(&mut handle, BCRYPT_SHA256_ALGORITHM, null(), 0) };
        (status == 0 && !handle.is_null()).then_some(Algorithm(handle))
    }
}

impl Drop for Algorithm {
    fn drop(&mut self) {
        // SAFETY: the provider is open and this is its only owner.
        unsafe { BCryptCloseAlgorithmProvider(self.0, 0) };
    }
}

/// A hash in the making, destroyed on drop and before its provider closes.
struct Hash<'a>(BCRYPT_HASH_HANDLE, PhantomData<&'a Algorithm>);

impl<'a> Hash<'a> {
    fn new(algorithm: &'a Algorithm) -> Option<Hash<'a>> {
        let mut handle = null_mut();
        // SAFETY: the provider is open and the out pointer valid; Windows
        // allocates the hash object itself and there is no key.
        let status = unsafe { BCryptCreateHash(algorithm.0, &mut handle, null_mut(), 0, null(), 0, 0) };
        (status == 0 && !handle.is_null()).then_some(Hash(handle, PhantomData))
    }

    fn update(&mut self, data: &[u8]) -> bool {
        let Ok(length) = u32::try_from(data.len()) else {
            return false;
        };
        // SAFETY: the hash is open and `data` has the length given.
        unsafe { BCryptHashData(self.0, data.as_ptr(), length, 0) == 0 }
    }

    fn finish(self) -> Option<[u8; 32]> {
        let mut digest = [0u8; 32];
        // SAFETY: the hash is open; a SHA-256 digest is the 32 bytes of `digest`.
        let status = unsafe { BCryptFinishHash(self.0, digest.as_mut_ptr(), digest.len() as u32, 0) };
        (status == 0).then_some(digest)
    }
}

impl Drop for Hash<'_> {
    fn drop(&mut self) {
        // SAFETY: the hash is open and this is its only owner.
        unsafe { BCryptDestroyHash(self.0) };
    }
}

/// Lower-case hex SHA-256 of a file, `None` when it cannot be read.
pub fn sha256_file(path: &Path) -> Option<String> {
    // Nobody writes to the file while it is read.
    let mut file = OpenOptions::new().read(true).share_mode(FILE_SHARE_READ).open(path).ok()?;
    let algorithm = Algorithm::sha256()?;
    let mut hash = Hash::new(&algorithm)?;
    let mut buffer = vec![0u8; 256 * 1024];
    loop {
        let read = file.read(&mut buffer).ok()?;
        if read == 0 {
            break;
        }
        if !hash.update(buffer.get(..read)?) {
            return None;
        }
    }
    hash.finish().map(|digest| hex(&digest))
}

// ---- the installer -------------------------------------------------------------------------

/// A writable folder for the download: `%TEMP%\Dokey-update`.
pub fn update_folder() -> PathBuf {
    let folder = std::env::temp_dir().join("Dokey-update");
    // It may be there already; if it cannot be made the download says so.
    let _ = fs::create_dir(&folder);
    folder
}

/// `dwFileVersionMS` and `dwFileVersionLS` of a file's version resource.
fn file_version(path: &Path) -> Option<(u32, u32)> {
    let name = wide_path(path)?;
    let mut ignored = 0u32;
    // SAFETY: the name is NUL-terminated and the out pointer valid.
    let size = unsafe { GetFileVersionInfoSizeW(name.as_ptr(), &mut ignored) };
    if size == 0 {
        return None;
    }
    let mut data = vec![0u8; size as usize];
    // SAFETY: `data` has the `size` bytes that GetFileVersionInfoSizeW asked for.
    if unsafe { GetFileVersionInfoW(name.as_ptr(), 0, size, data.as_mut_ptr().cast()) } == 0 {
        return None;
    }
    let (mut info, mut length) = (null_mut::<c_void>(), 0u32);
    let root = wide("\\");
    // SAFETY: `data` is the block that GetFileVersionInfoW filled; the out pointers are valid.
    let found = unsafe { VerQueryValueW(data.as_ptr().cast(), root.as_ptr(), &mut info, &mut length) };
    if found == 0 || info.is_null() || (length as usize) < size_of::<VS_FIXEDFILEINFO>() {
        return None;
    }
    // SAFETY: `info` points at `length` bytes inside `data`, enough for the
    // structure; nothing says that they are aligned.
    let info = unsafe { info.cast::<VS_FIXEDFILEINFO>().read_unaligned() };
    (info.dwSignature == VERSION_SIGNATURE).then_some((info.dwFileVersionMS, info.dwFileVersionLS))
}

/// The installer's file version must be the release's.
fn installer_version_matches(path: &Path, version: &str) -> bool {
    file_version(path).is_some_and(|(most, least)| file_version_matches(most, least, version))
}

/// The checks on a downloaded installer: its size, SHA-256 and version.
/// `size` is what the file system says, `None` when it does not.
fn verify_installer(release: &Release, path: &Path, size: Option<u64>) -> Result<(), String> {
    if release.size != 0 && size != Some(release.size) {
        return Err(tr("tệp tải về sai kích thước", "내려받은 파일의 크기가 맞지 않습니다").into());
    }
    if !release.sha256.is_empty() && sha256_file(path).as_deref() != Some(release.sha256.as_str()) {
        return Err(tr("tệp tải về sai mã SHA-256", "내려받은 파일의 SHA-256이 맞지 않습니다").into());
    }
    if !installer_version_matches(path, &release.version) {
        return Err(tr("bộ cài không đúng phiên bản", "설치 파일의 버전이 맞지 않습니다").into());
    }
    Ok(())
}

/// Downloads the installer to `path` and checks its size, SHA-256 and version.
/// `progress(received, total)` is called while downloading; it returns `false`
/// to cancel. The error is a sentence for the user (see `util::tr`).
pub fn download_installer(
    release: &Release,
    path: &Path,
    progress: &mut dyn FnMut(u64, u64) -> bool,
) -> Result<(), String> {
    if release.installer.is_empty() {
        return Err(
            tr("bản phát hành này không có bộ cài cho Windows", "이 릴리스에는 Windows 설치 파일이 없습니다").into()
        );
    }
    // Nobody else opens the file while it is written.
    let Ok(mut file) = OpenOptions::new().write(true).create(true).truncate(true).share_mode(0).open(path) else {
        return Err(format!("{}{}", tr("không ghi được tệp ", "파일을 쓸 수 없습니다: "), path.display()));
    };
    let downloaded = http_get(&release.installer, Sink::File { file: &mut file, expected: release.size, progress });
    let size = file.metadata().map(|metadata| metadata.len()).ok();
    drop(file);
    let result = match downloaded {
        Ok(()) => verify_installer(release, path, size),
        Err(Some(status)) => Err(format!("{}{status}", tr("máy chủ trả lời HTTP ", "서버 응답 HTTP "))),
        Err(FAILED) => Err(tr("tải về không thành công", "내려받지 못했습니다").into()),
    };
    if result.is_err() {
        // Nothing unchecked stays behind; if this fails the next download writes over it.
        let _ = fs::remove_file(path);
    }
    result
}

/// The path of a known folder such as Program Files, without a NUL.
fn known_folder(id: &GUID) -> Option<Vec<u16>> {
    let mut known: *mut u16 = null_mut();
    // SAFETY: a valid folder id and out pointer; no token: the current user.
    let found = unsafe { SHGetKnownFolderPath(id, 0, null_mut(), &mut known) } >= 0 && !known.is_null();
    let path = found.then(|| {
        // SAFETY: after a success `known` is a NUL-terminated string; it is copied before it is freed.
        unsafe {
            let mut length = 0;
            while *known.add(length) != 0 {
                length += 1;
            }
            slice::from_raw_parts(known, length).to_vec()
        }
    });
    // SAFETY: the caller frees what SHGetKnownFolderPath returned, also after a failure; null is fine.
    unsafe { CoTaskMemFree(known.cast()) };
    path
}

/// Whether `path` is something inside `folder` (neither has a NUL). The case of letters does not count.
fn is_inside(path: &[u16], folder: &[u16]) -> bool {
    let mut prefix = folder.to_vec();
    prefix.push(u16::from(b'\\'));
    let Ok(length) = i32::try_from(prefix.len()) else {
        return false;
    };
    // SAFETY: both strings have at least `length` units.
    path.len() > prefix.len()
        && unsafe { CompareStringOrdinal(path.as_ptr(), length, prefix.as_ptr(), length, 1) } == CSTR_EQUAL
}

/// Starts the installer silently. It closes this Dokey, installs over it in
/// the same place (per user or for all users) and starts the new Dokey.
pub fn run_installer(path: &Path) -> Result<(), String> {
    let cannot_start =
        |code: u32| format!("{} ({code})", tr("không chạy được bộ cài", "설치 프로그램을 시작할 수 없습니다"));
    let own: Vec<u16> = std::env::current_exe().map(|exe| exe.as_os_str().encode_wide().collect()).unwrap_or_default();
    let all_users = [FOLDERID_ProgramFiles, FOLDERID_ProgramFilesX86]
        .iter()
        .any(|id| known_folder(id).is_some_and(|folder| is_inside(&own, &folder)));
    let (verb, arguments) = (wide("open"), wide(&installer_arguments(all_users)));
    let Some(file) = wide_path(path) else {
        return Err(cannot_start(ERROR_INVALID_NAME));
    };
    let mut info = SHELLEXECUTEINFOW {
        cbSize: size_of::<SHELLEXECUTEINFOW>() as u32,
        fMask: SEE_MASK_NOASYNC,
        lpVerb: verb.as_ptr(),
        lpFile: file.as_ptr(),
        lpParameters: arguments.as_ptr(),
        nShow: SW_SHOWNORMAL,
        ..Default::default()
    };
    // SAFETY: the structure is filled in and its strings are NUL-terminated and outlive the call.
    if unsafe { ShellExecuteExW(&mut info) } == 0 {
        // SAFETY: no arguments; the error of the call just made on this thread.
        return Err(cannot_start(unsafe { GetLastError() }));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A folder for one test, removed with all that is in it when the test ends.
    struct Folder(PathBuf);

    impl Folder {
        fn new(name: &str) -> Folder {
            let path = std::env::temp_dir().join(format!("dokey-updater-test-{}-{name}", std::process::id()));
            let _ = fs::remove_dir_all(&path);
            fs::create_dir_all(&path).expect("a folder for the test");
            Folder(path)
        }

        fn file(&self, name: &str, content: &[u8]) -> PathBuf {
            let path = self.0.join(name);
            fs::write(&path, content).expect("a file for the test");
            path
        }
    }

    impl Drop for Folder {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    /// A file of Windows that has a version resource and is not ours to change.
    fn system_file() -> PathBuf {
        PathBuf::from(std::env::var_os("SystemRoot").expect("SystemRoot")).join("System32").join("kernel32.dll")
    }

    fn units(text: &str) -> Vec<u16> {
        text.encode_utf16().collect()
    }

    // ---- SHA-256 ----

    #[test]
    fn sha256_of_known_files() {
        let folder = Folder::new("sha256");
        let digest = |name: &str, content: &[u8]| sha256_file(&folder.file(name, content)).expect("a digest");
        assert_eq!(digest("empty", b""), "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855");
        assert_eq!(digest("abc", b"abc"), "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad");
        assert_eq!(
            digest("two-blocks", b"abcdbcdecdefdefgefghfghighijhijkijkljklmklmnlmnomnopnopq"),
            "248d6a61d20638b8e5c026930c3e6039a33ce45964ff2167f6ecedd419db06c1"
        );
        // Larger than the read buffer: a million times "a".
        assert_eq!(
            digest("million", &vec![b'a'; 1_000_000]),
            "cdc76e5c9914fb9281a1c7e284d73e67f1809a48a497200e046d39ccc7112cd0"
        );
        // The same file again: nothing is left over from the hash before.
        assert_eq!(digest("abc", b"abc"), "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad");
    }

    #[test]
    fn sha256_of_what_cannot_be_read() {
        let folder = Folder::new("sha256-none");
        assert_eq!(sha256_file(&folder.0.join("missing")), None);
        assert_eq!(sha256_file(&folder.0), None, "a folder");
        assert_eq!(sha256_file(Path::new("")), None);
        assert_eq!(sha256_file(Path::new("a\0b")), None);
        // Somebody is still writing to it.
        let path = folder.file("busy", b"abc");
        let writer = OpenOptions::new().write(true).open(&path).expect("open for writing");
        assert_eq!(sha256_file(&path), None);
        drop(writer);
        assert!(sha256_file(&path).is_some());
    }

    // ---- URLs ----

    #[test]
    fn https_urls() {
        let crack = |url: &str| crack_https_url(url);
        let some = |host: &str, port: u16, target: &str| Some((host.to_string(), port, target.to_string()));
        assert_eq!(crack(LATEST_URL), some("api.github.com", 443, "/repos/dhtoan/Dokey/releases/latest"));
        assert_eq!(crack("https://example.com"), some("example.com", 443, ""));
        assert_eq!(crack("https://example.com/"), some("example.com", 443, "/"));
        assert_eq!(crack("https://example.com:8443/a/b.exe"), some("example.com", 8443, "/a/b.exe"));
        assert_eq!(crack("https://example.com/a?x=1&y=2"), some("example.com", 443, "/a?x=1&y=2"), "the query is kept");
        assert_eq!(crack("https://example.com/a?x=1#part"), some("example.com", 443, "/a?x=1"), "the fragment is not");
        assert_eq!(crack("https://example.com/a#part"), some("example.com", 443, "/a"));
        assert_eq!(crack("HTTPS://EXAMPLE.com/A"), some("EXAMPLE.com", 443, "/A"));
        assert_eq!(
            crack("https://github.com@example.com/a"),
            some("example.com", 443, "/a"),
            "the host is after the @"
        );
        // Only https.
        for url in [
            "",
            "http://example.com/a.exe",
            "http://example.com:443/a.exe",
            "ftp://example.com/a.exe",
            "file:///C:/Windows/System32/kernel32.dll",
            "C:\\Windows\\System32\\kernel32.dll",
            "\\\\server\\share\\a.exe",
            "//example.com/a.exe",
            "example.com/a.exe",
            "https:example.com",
            "https//example.com",
            " https://example.com/",
            "javascript:alert(1)",
            "https://example.com/a\0b",
        ] {
            assert_eq!(crack(url), None, "{url:?}");
        }
        // A part that does not fit in its buffer.
        assert_eq!(crack(&format!("https://{}.com/", "a".repeat(300))), None);
        assert_eq!(crack(&format!("https://example.com/{}", "a".repeat(3000))), None);
        assert_eq!(crack(&format!("https://example.com/?{}", "a".repeat(3000))), None);
        assert_eq!(crack(&format!("https://example.com/{}?{}", "a".repeat(1100), "b".repeat(1100))), None);
        let long = format!("/{}?{}", "a".repeat(1000), "b".repeat(1000));
        assert_eq!(crack(&format!("https://example.com{long}#{}", "c".repeat(40))), some("example.com", 443, &long));
    }

    #[test]
    fn a_download_that_cannot_start() {
        let folder = Folder::new("download");
        let path = folder.0.join("Dokey-9.9.9-Windows-Setup.exe");
        let mut calls = 0;
        let mut progress = |_: u64, _: u64| {
            calls += 1;
            true
        };
        let release =
            |installer: &str| Release { version: "9.9.9".into(), installer: installer.into(), ..Release::default() };

        // No installer: nothing is written.
        assert!(download_installer(&release(""), &path, &mut progress).is_err());
        assert!(!path.exists());
        // Not https: refused before anything is sent, and the file does not stay.
        for url in
            ["http://127.0.0.1:9/Dokey-9.9.9-Windows-Setup.exe", "ftp://127.0.0.1/a.exe", "a.exe", "https://a\0b/"]
        {
            assert!(download_installer(&release(url), &path, &mut progress).is_err(), "{url:?}");
            assert!(!path.exists(), "{url:?}");
        }
        // A file that was there before goes as well.
        fs::write(&path, b"old").expect("write");
        assert!(download_installer(&release("http://127.0.0.1:9/a.exe"), &path, &mut progress).is_err());
        assert!(!path.exists());
        // A folder that is not there.
        let nowhere = folder.0.join("missing").join("a.exe");
        let error = download_installer(&release("http://127.0.0.1:9/a.exe"), &nowhere, &mut progress).unwrap_err();
        assert!(error.contains("missing"), "{error}");
        assert_eq!(calls, 0);
    }

    // ---- the checks on the installer ----

    #[test]
    fn file_versions() {
        let (most, least) = file_version(&system_file()).expect("kernel32.dll has a version");
        assert!(most >> 16 >= 6, "Windows {}.{}.{}", most >> 16, most & 0xFFFF, least >> 16);
        let version = format!("{}.{}.{}", most >> 16, most & 0xFFFF, least >> 16);
        assert!(installer_version_matches(&system_file(), &version));
        assert!(installer_version_matches(&system_file(), &format!("v{version}-beta")));
        assert!(!installer_version_matches(&system_file(), &format!("{version}1")));
        assert!(!installer_version_matches(&system_file(), "0.0.0"));
        assert!(!installer_version_matches(&system_file(), ""));

        let folder = Folder::new("version");
        assert_eq!(file_version(&folder.file("text.exe", b"not a program")), None);
        assert_eq!(file_version(&folder.file("empty.exe", b"")), None);
        assert_eq!(file_version(&folder.0.join("missing.exe")), None);
        assert_eq!(file_version(&folder.0), None);
        assert_eq!(file_version(Path::new("a\0b")), None);
        // Without a version resource nothing matches, not even 0.0.0.
        assert!(!installer_version_matches(&folder.file("zero.exe", b"MZ"), "0.0.0"));
        assert!(!installer_version_matches(&folder.0.join("missing.exe"), ""));
    }

    #[test]
    fn a_downloaded_installer_is_checked() {
        let file = system_file();
        let size = fs::metadata(&file).expect("metadata").len();
        let (most, least) = file_version(&file).expect("a version");
        let good = Release {
            version: format!("{}.{}.{}", most >> 16, most & 0xFFFF, least >> 16),
            size,
            sha256: sha256_file(&file).expect("a digest"),
            ..Release::default()
        };
        assert_eq!(verify_installer(&good, &file, Some(size)), Ok(()));

        // The size.
        assert!(verify_installer(&good, &file, Some(size + 1)).is_err());
        assert!(verify_installer(&good, &file, Some(0)).is_err());
        assert!(verify_installer(&good, &file, None).is_err());
        assert!(verify_installer(&Release { size: size - 1, ..good.clone() }, &file, Some(size)).is_err());
        // The digest: one digit off, upper case, cut short.
        let mut digits = good.sha256.clone().into_bytes();
        digits[63] = if digits[63] == b'0' { b'1' } else { b'0' };
        let off = String::from_utf8(digits).expect("hex");
        assert!(verify_installer(&Release { sha256: off, ..good.clone() }, &file, Some(size)).is_err());
        assert!(verify_installer(&Release { sha256: good.sha256.to_uppercase(), ..good.clone() }, &file, Some(size))
            .is_err());
        assert!(
            verify_installer(&Release { sha256: good.sha256[..62].into(), ..good.clone() }, &file, Some(size)).is_err()
        );
        // The version.
        let (major, minor, patch) = (most >> 16, most & 0xFFFF, least >> 16);
        let next = [(major + 1, minor, patch), (major, minor + 1, patch), (major, minor, patch + 1)];
        let mut versions: Vec<String> = next.iter().map(|(a, b, c)| format!("{a}.{b}.{c}")).collect();
        versions.extend(["0.6.0", "", "garbage"].map(String::from));
        for version in versions {
            let wrong = Release { version: version.clone(), ..good.clone() };
            assert!(verify_installer(&wrong, &file, Some(size)).is_err(), "{version:?}");
        }
        // As in the C++: without a size or a digest from GitHub only the rest is checked.
        let bare = Release { size: 0, sha256: String::new(), ..good.clone() };
        assert_eq!(verify_installer(&bare, &file, None), Ok(()));

        // A file that is not a program fails even with the right size and digest.
        let folder = Folder::new("verify");
        let text = folder.file("Dokey-0.0.0-Windows-Setup.exe", b"abc");
        let release = Release {
            version: "0.0.0".into(),
            size: 3,
            sha256: "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad".into(),
            ..Release::default()
        };
        assert!(verify_installer(&release, &text, Some(3)).is_err());
        assert!(text.exists(), "checking alone deletes nothing");
    }

    // ---- where Dokey is installed ----

    #[test]
    fn inside_a_folder() {
        let inside = |path: &str, folder: &str| is_inside(&units(path), &units(folder));
        assert!(inside("C:\\Program Files\\Dokey\\Dokey.exe", "C:\\Program Files"));
        assert!(inside("c:\\program files\\dokey\\dokey.exe", "C:\\Program Files"), "the case does not count");
        assert!(inside("C:\\PROGRAM FILES\\x", "c:\\Program Files"));
        assert!(!inside("C:\\Program Files (x86)\\Dokey\\Dokey.exe", "C:\\Program Files"));
        assert!(!inside("C:\\Program Files", "C:\\Program Files"));
        assert!(!inside("C:\\Program Files\\", "C:\\Program Files"), "the folder itself");
        assert!(!inside("C:\\Program FilesX\\Dokey.exe", "C:\\Program Files"));
        assert!(!inside("D:\\Program Files\\Dokey\\Dokey.exe", "C:\\Program Files"));
        assert!(!inside("C:\\Users\\x\\AppData\\Local\\Programs\\Dokey\\Dokey.exe", "C:\\Program Files"));
        assert!(!inside("", "C:\\Program Files"));
        assert!(inside("C:\\Thư mục\\Dokey.exe", "c:\\THƯ MỤC"));
    }

    #[test]
    fn known_folders() {
        let program_files = known_folder(&FOLDERID_ProgramFiles).expect("Program Files");
        assert!(!program_files.is_empty() && !program_files.contains(&0));
        assert!(from_wide(&program_files).contains(":\\"), "{}", from_wide(&program_files));
        // The tests are not run from Program Files.
        let own: Vec<u16> = std::env::current_exe().expect("this test").as_os_str().encode_wide().collect();
        assert!(!is_inside(&own, &program_files));
        let mut file = program_files.clone();
        file.extend(units("\\Dokey\\Dokey.exe"));
        assert!(is_inside(&file, &program_files));
    }

    #[test]
    fn the_update_folder() {
        let folder = update_folder();
        assert!(folder.ends_with("Dokey-update"));
        assert!(folder.is_dir());
        assert_eq!(folder.parent(), Some(std::env::temp_dir().as_path()));
    }

    #[test]
    fn paths_for_win32() {
        assert_eq!(wide_path(Path::new("C:\\a b\\ệ.exe")), Some(wide("C:\\a b\\ệ.exe")));
        assert_eq!(wide_path(Path::new("")), Some(vec![0]));
        assert_eq!(wide_path(Path::new("C:\\a\0b.exe")), None);
    }
}
