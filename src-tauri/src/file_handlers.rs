//! Detect the apps Windows (or PATH) already registered for a file type.
//!
//! Open With, Properties, and archive backends use this so a `.rar` can name
//! WinRAR, a `.mkv` can name VLC, and so on — without hardcoding 7-Zip.

use std::path::{Path, PathBuf};
use std::sync::{LazyLock, Mutex};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FileHandler {
    pub name: String,
    pub executable: String,
    pub is_default: bool,
}

static TYPE_CACHE: LazyLock<Mutex<std::collections::HashMap<String, String>>> =
    LazyLock::new(|| Mutex::new(std::collections::HashMap::new()));
static APP_CACHE: LazyLock<Mutex<std::collections::HashMap<String, String>>> =
    LazyLock::new(|| Mutex::new(std::collections::HashMap::new()));

pub fn friendly_type_name(ext: &str) -> Option<String> {
    let ext = normalize_ext(ext);
    if ext.is_empty() {
        return None;
    }
    if let Ok(cache) = TYPE_CACHE.lock() {
        if let Some(hit) = cache.get(&ext) {
            return Some(hit.clone());
        }
    }
    let found = query_friendly_type(&ext);
    if let Some(name) = found.as_ref() {
        if let Ok(mut cache) = TYPE_CACHE.lock() {
            cache.insert(ext, name.clone());
        }
    }
    found
}

pub fn default_app_name_for_path(path: &str) -> Option<String> {
    let ext = Path::new(path)
        .extension()
        .map(|e| e.to_string_lossy().into_owned())?;
    default_app_name_for_ext(&ext)
}

pub fn default_app_name_for_ext(ext: &str) -> Option<String> {
    let ext = normalize_ext(ext);
    if ext.is_empty() {
        return None;
    }
    if let Ok(cache) = APP_CACHE.lock() {
        if let Some(hit) = cache.get(&ext) {
            return Some(hit.clone());
        }
    }
    let found = query_default_app_name(&ext);
    if let Some(name) = found.as_ref() {
        if let Ok(mut cache) = APP_CACHE.lock() {
            cache.insert(ext, name.clone());
        }
    }
    found
}

pub fn default_app_executable_for_ext(ext: &str) -> Option<PathBuf> {
    query_default_app_executable(&normalize_ext(ext))
}

pub fn list_handlers_for_path(path: &str) -> Vec<FileHandler> {
    let ext = Path::new(path)
        .extension()
        .map(|e| e.to_string_lossy().into_owned())
        .unwrap_or_default();
    let mut handlers = query_handlers(path, &normalize_ext(&ext));
    // Always surface a detected archive tool for archive types, even when the
    // shell association list is empty (common on fresh WinRAR installs).
    if crate::archive_tools::is_archive_ext(&ext) {
        if let Some(backend) = crate::archive_tools::find_backend_for(Path::new(path)) {
            let exe = backend.exe.to_string_lossy().into_owned();
            if !handlers
                .iter()
                .any(|handler| same_exe(&handler.executable, &exe))
            {
                handlers.insert(
                    0,
                    FileHandler {
                        name: backend.kind.display_name().to_string(),
                        executable: exe,
                        is_default: handlers.is_empty(),
                    },
                );
            }
        }
    }
    handlers
}

pub fn open_with_executable(path: &str, executable: &str) -> Result<(), String> {
    if executable.trim().is_empty() {
        return Err("No application was selected.".to_string());
    }
    let mut command = std::process::Command::new(executable);
    command.arg(path);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(0x0800_0000);
    }
    #[cfg(not(windows))]
    {
        let _ = &mut command;
    }
    command
        .spawn()
        .map(|_| ())
        .map_err(|e| format!("Could not start {executable}: {e}"))
}

fn normalize_ext(ext: &str) -> String {
    ext.trim().trim_start_matches('.').to_ascii_lowercase()
}

fn same_exe(a: &str, b: &str) -> bool {
    Path::new(a)
        .file_name()
        .map(|n| n.to_string_lossy().to_ascii_lowercase())
        == Path::new(b)
            .file_name()
            .map(|n| n.to_string_lossy().to_ascii_lowercase())
}

#[cfg(not(windows))]
fn query_friendly_type(_ext: &str) -> Option<String> {
    None
}

#[cfg(not(windows))]
fn query_default_app_name(_ext: &str) -> Option<String> {
    None
}

#[cfg(not(windows))]
fn query_default_app_executable(_ext: &str) -> Option<PathBuf> {
    None
}

#[cfg(not(windows))]
fn query_handlers(_path: &str, _ext: &str) -> Vec<FileHandler> {
    Vec::new()
}

#[cfg(windows)]
fn query_friendly_type(ext: &str) -> Option<String> {
    assoc_query(ext, windows::Win32::UI::Shell::ASSOCSTR_FRIENDLYDOCNAME)
}

#[cfg(windows)]
fn query_default_app_name(ext: &str) -> Option<String> {
    assoc_query(ext, windows::Win32::UI::Shell::ASSOCSTR_FRIENDLYAPPNAME)
}

#[cfg(windows)]
fn query_default_app_executable(ext: &str) -> Option<PathBuf> {
    assoc_query(ext, windows::Win32::UI::Shell::ASSOCSTR_EXECUTABLE).map(PathBuf::from)
}

#[cfg(windows)]
fn assoc_query(ext: &str, kind: windows::Win32::UI::Shell::ASSOCSTR) -> Option<String> {
    use std::ffi::OsStr;
    use std::os::windows::ffi::OsStrExt;
    use windows::Win32::UI::Shell::{ASSOCF_NONE, AssocQueryStringW};
    use windows::core::{PCWSTR, PWSTR};

    if ext.is_empty() {
        return None;
    }
    let assoc = format!(".{ext}");
    let wide: Vec<u16> = OsStr::new(&assoc)
        .encode_wide()
        .chain(std::iter::once(0))
        .collect();
    let mut len = 0u32;
    unsafe {
        let _ = AssocQueryStringW(
            ASSOCF_NONE,
            kind,
            PCWSTR(wide.as_ptr()),
            PCWSTR::null(),
            None,
            &mut len,
        );
    }
    if len == 0 {
        return None;
    }
    let mut buf = vec![0u16; len as usize];
    let hr = unsafe {
        AssocQueryStringW(
            ASSOCF_NONE,
            kind,
            PCWSTR(wide.as_ptr()),
            PCWSTR::null(),
            Some(PWSTR(buf.as_mut_ptr())),
            &mut len,
        )
    };
    if hr.is_err() {
        return None;
    }
    let end = buf.iter().position(|c| *c == 0).unwrap_or(buf.len());
    let value = String::from_utf16_lossy(&buf[..end]).trim().to_string();
    if value.is_empty() { None } else { Some(value) }
}

#[cfg(windows)]
fn query_handlers(path: &str, ext: &str) -> Vec<FileHandler> {
    let mut handlers = Vec::new();
    if let Some(name) = query_default_app_name(ext) {
        let exe = query_default_app_executable(ext)
            .map(|p| p.to_string_lossy().into_owned())
            .unwrap_or_default();
        handlers.push(FileHandler {
            name,
            executable: exe,
            is_default: true,
        });
    }
    for handler in enum_assoc_handlers(ext) {
        if handlers.iter().any(|existing| {
            existing.name.eq_ignore_ascii_case(&handler.name)
                || (!handler.executable.is_empty()
                    && same_exe(&existing.executable, &handler.executable))
        }) {
            continue;
        }
        handlers.push(handler);
    }
    let _ = path;
    handlers
}

#[cfg(windows)]
fn enum_assoc_handlers(ext: &str) -> Vec<FileHandler> {
    use windows::Win32::System::Com::{COINIT_APARTMENTTHREADED, CoInitializeEx};
    use windows::Win32::UI::Shell::{
        ASSOC_FILTER_RECOMMENDED, IEnumAssocHandlers, SHAssocEnumHandlers,
    };
    use windows::core::{Interface, PCWSTR};

    if ext.is_empty() {
        return Vec::new();
    }
    unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
    }
    let assoc = format!(".{ext}");
    let wide: Vec<u16> = assoc.encode_utf16().chain(std::iter::once(0)).collect();
    let enumerator: IEnumAssocHandlers =
        match unsafe { SHAssocEnumHandlers(PCWSTR(wide.as_ptr()), ASSOC_FILTER_RECOMMENDED) } {
            Ok(value) => value,
            Err(_) => return Vec::new(),
        };

    let mut out = Vec::new();
    loop {
        let mut fetched = 0u32;
        let mut item = [None];
        let next = unsafe { enumerator.Next(&mut item, Some(std::ptr::from_mut(&mut fetched))) };
        if next.is_err() || fetched == 0 {
            break;
        }
        let Some(handler) = item[0].take() else {
            break;
        };
        let name = unsafe { handler.GetUIName() }
            .ok()
            .map(|pw| pwstr_to_string(pw))
            .unwrap_or_default();
        let executable = unsafe { handler.GetName() }
            .ok()
            .map(|pw| pwstr_to_string(pw))
            .unwrap_or_default();
        if name.is_empty() && executable.is_empty() {
            continue;
        }
        out.push(FileHandler {
            name: if name.is_empty() {
                Path::new(&executable)
                    .file_stem()
                    .map(|s| s.to_string_lossy().into_owned())
                    .unwrap_or_else(|| executable.clone())
            } else {
                name
            },
            executable,
            is_default: false,
        });
        if out.len() >= 12 {
            break;
        }
    }
    out
}

#[cfg(windows)]
fn pwstr_to_string(value: windows::core::PWSTR) -> String {
    if value.is_null() {
        return String::new();
    }
    unsafe { value.to_string().unwrap_or_default() }
}

#[cfg(windows)]
pub fn app_paths_executable(exe_name: &str) -> Option<PathBuf> {
    use windows::Win32::System::Registry::{HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE};
    let sub = format!(r"SOFTWARE\Microsoft\Windows\CurrentVersion\App Paths\{exe_name}");
    read_reg_sz(HKEY_CURRENT_USER, &sub, None)
        .or_else(|| read_reg_sz(HKEY_LOCAL_MACHINE, &sub, None))
        .map(PathBuf::from)
        .filter(|path| path.is_file())
}

#[cfg(windows)]
fn read_reg_sz(
    root: windows::Win32::System::Registry::HKEY,
    subkey: &str,
    value_name: Option<&str>,
) -> Option<String> {
    use std::ffi::OsStr;
    use std::os::windows::ffi::OsStrExt;
    use windows::Win32::Foundation::ERROR_SUCCESS;
    use windows::Win32::System::Registry::{
        KEY_READ, REG_VALUE_TYPE, RegCloseKey, RegOpenKeyExW, RegQueryValueExW,
    };
    use windows::core::PCWSTR;

    let wide_key: Vec<u16> = OsStr::new(subkey)
        .encode_wide()
        .chain(std::iter::once(0))
        .collect();
    let mut handle = windows::Win32::System::Registry::HKEY::default();
    let opened = unsafe {
        RegOpenKeyExW(
            root,
            PCWSTR(wide_key.as_ptr()),
            Some(0),
            KEY_READ,
            &mut handle,
        )
    };
    if opened != ERROR_SUCCESS {
        return None;
    }
    let wide_value = value_name.map(|name| {
        OsStr::new(name)
            .encode_wide()
            .chain(std::iter::once(0))
            .collect::<Vec<u16>>()
    });
    let value_ptr = wide_value
        .as_ref()
        .map(|v| PCWSTR(v.as_ptr()))
        .unwrap_or(PCWSTR::null());
    let mut kind = REG_VALUE_TYPE::default();
    let mut size = 0u32;
    let sized = unsafe {
        RegQueryValueExW(
            handle,
            value_ptr,
            None,
            Some(&mut kind),
            None,
            Some(&mut size),
        )
    };
    if sized != ERROR_SUCCESS || size == 0 {
        unsafe {
            let _ = RegCloseKey(handle);
        }
        return None;
    }
    let mut buf = vec![0u8; size as usize];
    let read = unsafe {
        RegQueryValueExW(
            handle,
            value_ptr,
            None,
            Some(&mut kind),
            Some(buf.as_mut_ptr()),
            Some(&mut size),
        )
    };
    unsafe {
        let _ = RegCloseKey(handle);
    }
    if read != ERROR_SUCCESS {
        return None;
    }
    let wide: Vec<u16> = buf
        .chunks_exact(2)
        .map(|chunk| u16::from_le_bytes([chunk[0], chunk[1]]))
        .take_while(|c| *c != 0)
        .collect();
    let text = String::from_utf16_lossy(&wide).trim().to_string();
    if text.is_empty() { None } else { Some(text) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalize_and_empty_ext_are_safe() {
        assert!(friendly_type_name("").is_none());
        assert!(list_handlers_for_path("notes").is_empty() || cfg!(windows));
    }
}
