//! Archive helpers that detect whichever unpacker is actually installed.
//!
//! Pathfinder used to look only for 7-Zip. Windows machines often have WinRAR,
//! NanaZip, PeaZip, or Bandizip instead, and `.rar` files in particular should
//! prefer WinRAR when that is the installed (or associated) app.

use std::collections::HashSet;
use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command as ProcessCommand;
use std::sync::{LazyLock, Mutex};

/// Extensions Pathfinder can browse as archives when a backend is available.
pub const ARCHIVE_EXTENSIONS: &[&str] = &[
    "zip", "7z", "rar", "tar", "gz", "tgz", "xz", "bz2", "tbz2", "zst", "tzst", "cab", "iso",
    "jar", "lz4", "txz",
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ArchiveBackendKind {
    SevenZip,
    NanaZip,
    PeaZip,
    WinRar,
    UnRar,
    Bandizip,
}

impl ArchiveBackendKind {
    pub fn display_name(self) -> &'static str {
        match self {
            Self::SevenZip => "7-Zip",
            Self::NanaZip => "NanaZip",
            Self::PeaZip => "PeaZip",
            Self::WinRar => "WinRAR",
            Self::UnRar => "UnRAR",
            Self::Bandizip => "Bandizip",
        }
    }

    fn seven_zip_cli(self) -> bool {
        matches!(self, Self::SevenZip | Self::NanaZip | Self::PeaZip)
    }

    fn winrar_cli(self) -> bool {
        matches!(self, Self::WinRar | Self::UnRar)
    }
}

#[derive(Debug, Clone)]
pub struct ArchiveBackend {
    pub kind: ArchiveBackendKind,
    pub exe: PathBuf,
}

#[derive(Debug, Clone)]
pub struct ListedArchiveEntry {
    pub name: String,
    pub size: u64,
    pub is_dir: bool,
    pub encrypted: bool,
}

#[derive(Debug, Clone, Default)]
struct DetectedTools {
    seven_zip: Option<ArchiveBackend>,
    nanazip: Option<ArchiveBackend>,
    peazip: Option<ArchiveBackend>,
    winrar: Option<ArchiveBackend>,
    unrar: Option<ArchiveBackend>,
    bandizip: Option<ArchiveBackend>,
}

static DETECTED: LazyLock<Mutex<Option<DetectedTools>>> = LazyLock::new(|| Mutex::new(None));

pub fn is_archive_ext(ext: &str) -> bool {
    let ext = ext.trim().trim_start_matches('.').to_ascii_lowercase();
    ARCHIVE_EXTENSIONS.iter().any(|candidate| *candidate == ext)
}

pub fn is_archive_path(path: &Path) -> bool {
    let name = path
        .file_name()
        .map(|n| n.to_string_lossy().to_ascii_lowercase())
        .unwrap_or_default();
    if name.ends_with(".tar.gz")
        || name.ends_with(".tar.bz2")
        || name.ends_with(".tar.xz")
        || name.ends_with(".tar.zst")
    {
        return true;
    }
    path.extension()
        .map(|e| is_archive_ext(&e.to_string_lossy()))
        .unwrap_or(false)
}

/// Folder name Extract Here should create. `.tar.gz` must become `archive`,
/// not `archive.tar`.
pub fn archive_extract_stem(name: &str) -> String {
    let lower = name.to_ascii_lowercase();
    for suffix in [
        ".tar.gz", ".tar.bz2", ".tar.xz", ".tar.zst", ".tgz", ".tbz2", ".txz", ".tzst",
    ] {
        if let Some(stem) = lower.strip_suffix(suffix) {
            let keep = name.len().saturating_sub(suffix.len());
            let original = name.get(..keep).unwrap_or(stem);
            if !original.is_empty() {
                return original.to_string();
            }
        }
    }
    Path::new(name)
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| name.to_string())
}

pub fn find_seven_zip() -> Option<PathBuf> {
    detected()
        .seven_zip
        .or_else(|| detected().nanazip)
        .or_else(|| detected().peazip)
        .map(|tool| tool.exe)
}

pub fn find_backend_for(path: &Path) -> Option<ArchiveBackend> {
    let ext = path
        .extension()
        .map(|e| e.to_string_lossy().to_ascii_lowercase())
        .unwrap_or_default();
    let tools = detected();
    let associated = associated_backend_for_ext(&ext);

    let prefer_winrar = matches!(ext.as_str(), "rar" | "rev" | "r00")
        || associated
            .as_ref()
            .is_some_and(|tool| tool.kind.winrar_cli());

    let mut order: Vec<Option<ArchiveBackend>> = Vec::new();
    if let Some(tool) = associated {
        order.push(Some(tool));
    }
    if prefer_winrar {
        order.extend([
            tools.winrar.clone(),
            tools.unrar.clone(),
            tools.seven_zip.clone(),
            tools.nanazip.clone(),
            tools.peazip.clone(),
            tools.bandizip.clone(),
        ]);
    } else {
        order.extend([
            tools.seven_zip.clone(),
            tools.nanazip.clone(),
            tools.peazip.clone(),
            tools.winrar.clone(),
            tools.unrar.clone(),
            tools.bandizip.clone(),
        ]);
    }

    let mut seen = HashSet::new();
    for tool in order.into_iter().flatten() {
        let key = tool.exe.to_string_lossy().to_ascii_lowercase();
        if seen.insert(key) {
            return Some(tool);
        }
    }
    None
}

pub fn missing_backend_message(path: &Path) -> String {
    let ext = path
        .extension()
        .map(|e| e.to_string_lossy().to_ascii_uppercase())
        .unwrap_or_else(|| "archive".to_string());
    if matches!(
        path.extension()
            .map(|e| e.to_string_lossy().to_ascii_lowercase())
            .as_deref(),
        Some("rar")
    ) {
        format!(
            "Cannot open this {ext} file. Install WinRAR, 7-Zip, NanaZip, or Bandizip and try again."
        )
    } else {
        format!(
            "Cannot open this {ext} file. Install 7-Zip, NanaZip, WinRAR, or Bandizip and try again."
        )
    }
}

pub fn list_archive_with_backend(
    path: &Path,
    max_items: usize,
) -> Result<Vec<ListedArchiveEntry>, String> {
    let backend = find_backend_for(path).ok_or_else(|| missing_backend_message(path))?;
    let mut entries = run_list(&backend, path)?;
    entries.retain(|entry| !is_archive_header_entry(path, &entry.name, entry.size));
    if entries.len() > max_items {
        entries.truncate(max_items);
    }
    Ok(entries)
}

pub fn extract_archive_with_backend(
    src: &Path,
    dest: &Path,
    selected: &[String],
    password: Option<&str>,
    conflict: &str,
) -> Result<(), String> {
    let backend = find_backend_for(src).ok_or_else(|| missing_backend_message(src))?;
    fs::create_dir_all(dest).map_err(|e| e.to_string())?;
    run_extract(&backend, src, dest, selected, password, conflict, false)
}

pub fn extract_member_with_backend(
    src: &Path,
    member: &str,
    dest_dir: &Path,
    password: Option<&str>,
) -> Result<(), String> {
    let backend = find_backend_for(src).ok_or_else(|| missing_backend_message(src))?;
    fs::create_dir_all(dest_dir).map_err(|e| e.to_string())?;
    run_extract(
        &backend,
        src,
        dest_dir,
        &[member.to_string()],
        password,
        "replace",
        true,
    )
}

pub fn create_archive_with_seven_zip(
    seven_zip: &Path,
    paths: &[String],
    dest: &Path,
    archive_type: &str,
) -> Result<(), String> {
    // 7-Zip cannot emit .tar.gz in one `-ttgzip` step. Build a .tar, then gzip it.
    if matches!(archive_type, "tar.gz" | "tgz") {
        let tar_tmp = dest.with_extension("tar.pf-tmp");
        let _ = fs::remove_file(&tar_tmp);
        run_seven_zip_create(seven_zip, paths, &tar_tmp, "tar")?;
        let gzip_inputs = [tar_tmp.to_string_lossy().into_owned()];
        let result = run_seven_zip_create(seven_zip, &gzip_inputs, dest, "gzip");
        let _ = fs::remove_file(&tar_tmp);
        return result;
    }
    run_seven_zip_create(seven_zip, paths, dest, archive_type)
}

fn run_seven_zip_create(
    seven_zip: &Path,
    paths: &[String],
    dest: &Path,
    kind: &str,
) -> Result<(), String> {
    let mut command = hidden_command(seven_zip);
    command.arg("a").arg(format!("-t{kind}")).arg(dest);
    if kind == "zip" {
        command.arg("-mx=5").arg("-mmt=on");
    }
    for path in paths {
        command.arg(path);
    }
    let output = command.output().map_err(|e| e.to_string())?;
    if output.status.success() {
        Ok(())
    } else {
        Err(command_error(&output, "Archive creation failed."))
    }
}

fn detected() -> DetectedTools {
    if let Ok(guard) = DETECTED.lock() {
        if let Some(cached) = guard.as_ref() {
            return cached.clone();
        }
    }
    let fresh = detect_tools();
    if let Ok(mut guard) = DETECTED.lock() {
        *guard = Some(fresh.clone());
    }
    fresh
}

fn detect_tools() -> DetectedTools {
    DetectedTools {
        seven_zip: first_existing(seven_zip_candidates()).map(|exe| ArchiveBackend {
            kind: ArchiveBackendKind::SevenZip,
            exe,
        }),
        nanazip: first_existing(nanazip_candidates()).map(|exe| ArchiveBackend {
            kind: ArchiveBackendKind::NanaZip,
            exe,
        }),
        peazip: first_existing(peazip_candidates()).map(|exe| ArchiveBackend {
            kind: ArchiveBackendKind::PeaZip,
            exe,
        }),
        winrar: first_existing(winrar_candidates()).map(|exe| ArchiveBackend {
            kind: ArchiveBackendKind::WinRar,
            exe,
        }),
        unrar: first_existing(unrar_candidates()).map(|exe| ArchiveBackend {
            kind: ArchiveBackendKind::UnRar,
            exe,
        }),
        bandizip: first_existing(bandizip_candidates()).map(|exe| ArchiveBackend {
            kind: ArchiveBackendKind::Bandizip,
            exe,
        }),
    }
}

fn first_existing(candidates: Vec<PathBuf>) -> Option<PathBuf> {
    candidates.into_iter().find(|path| {
        if path.as_os_str().is_empty() {
            return false;
        }
        if path.components().count() == 1 {
            return path_on_env(path);
        }
        path.is_file()
    })
}

fn path_on_env(name: &Path) -> bool {
    let Some(path_var) = env::var_os("PATH") else {
        return false;
    };
    env::split_paths(&path_var).any(|dir| {
        let candidate = dir.join(name);
        candidate.is_file()
            || candidate.with_extension("exe").is_file()
            || dir.join(format!("{}.exe", name.display())).is_file()
    })
}

fn seven_zip_candidates() -> Vec<PathBuf> {
    let mut out = vec![PathBuf::from("7z"), PathBuf::from("7z.exe")];
    out.extend(windows_program_files(&[r"7-Zip\7z.exe", r"7-Zip\7za.exe"]));
    if let Some(local) = env::var_os("LOCALAPPDATA") {
        out.push(PathBuf::from(local).join(r"Programs\7-Zip\7z.exe"));
    }
    #[cfg(windows)]
    {
        if let Some(path) = app_paths_exe("7z.exe").or_else(|| app_paths_exe("7zFM.exe")) {
            if path
                .file_name()
                .is_some_and(|n| n.to_string_lossy().eq_ignore_ascii_case("7zFM.exe"))
            {
                if let Some(dir) = path.parent() {
                    out.push(dir.join("7z.exe"));
                }
            } else {
                out.push(path);
            }
        }
    }
    out
}

fn nanazip_candidates() -> Vec<PathBuf> {
    let mut out = windows_program_files(&[
        r"NanaZip\7z.exe",
        r"NanaZip\NanaZipC.exe",
        r"NanaZip\NanaZip.exe",
    ]);
    if let Some(local) = env::var_os("LOCALAPPDATA") {
        out.push(PathBuf::from(&local).join(r"Programs\NanaZip\7z.exe"));
        out.push(PathBuf::from(local).join(r"Microsoft\WindowsApps\nanazip.exe"));
    }
    out
}

fn peazip_candidates() -> Vec<PathBuf> {
    windows_program_files(&[r"PeaZip\res\bin\7z\7z.exe", r"PeaZip\res\7z\7z.exe"])
}

fn winrar_candidates() -> Vec<PathBuf> {
    let mut out = windows_program_files(&[r"WinRAR\Rar.exe", r"WinRAR\WinRAR.exe"]);
    #[cfg(windows)]
    {
        if let Some(path) = app_paths_exe("WinRAR.exe") {
            if let Some(dir) = path.parent() {
                out.insert(0, dir.join("Rar.exe"));
            }
            out.insert(0, path);
        }
    }
    #[cfg(not(windows))]
    {
        let _ = &mut out;
    }
    out
}

fn unrar_candidates() -> Vec<PathBuf> {
    let mut out = vec![PathBuf::from("unrar"), PathBuf::from("UnRAR.exe")];
    out.extend(windows_program_files(&[r"WinRAR\UnRAR.exe"]));
    out
}

fn bandizip_candidates() -> Vec<PathBuf> {
    let mut out = vec![PathBuf::from("bz"), PathBuf::from("bz.exe")];
    out.extend(windows_program_files(&[
        r"Bandizip\bz.exe",
        r"Bandizip\Bandizip.exe",
    ]));
    out
}

fn windows_program_files(relatives: &[&str]) -> Vec<PathBuf> {
    let mut roots = Vec::new();
    for key in ["ProgramFiles", "ProgramFiles(x86)", "ProgramW6432"] {
        if let Some(value) = env::var_os(key) {
            roots.push(PathBuf::from(value));
        }
    }
    if roots.is_empty() {
        roots.push(PathBuf::from(r"C:\Program Files"));
        roots.push(PathBuf::from(r"C:\Program Files (x86)"));
    }
    let mut out = Vec::new();
    for root in roots {
        for relative in relatives {
            out.push(root.join(relative));
        }
    }
    out
}

fn associated_backend_for_ext(ext: &str) -> Option<ArchiveBackend> {
    let exe = crate::file_handlers::default_app_executable_for_ext(ext)?;
    classify_archive_exe(&exe)
}

fn classify_archive_exe(exe: &Path) -> Option<ArchiveBackend> {
    let name = exe
        .file_name()
        .map(|n| n.to_string_lossy().to_ascii_lowercase())
        .unwrap_or_default();
    let full = exe.to_string_lossy().to_ascii_lowercase();
    let kind = if name.contains("winrar") || name == "rar.exe" || full.contains(r"\winrar\") {
        ArchiveBackendKind::WinRar
    } else if name.contains("unrar") {
        ArchiveBackendKind::UnRar
    } else if name.contains("nanazip") || full.contains(r"\nanazip\") {
        ArchiveBackendKind::NanaZip
    } else if name.contains("peazip") || full.contains(r"\peazip\") {
        ArchiveBackendKind::PeaZip
    } else if name.contains("bandizip") || name == "bz.exe" || full.contains(r"\bandizip\") {
        ArchiveBackendKind::Bandizip
    } else if name.starts_with("7z") || full.contains(r"\7-zip\") {
        ArchiveBackendKind::SevenZip
    } else {
        return None;
    };

    // Prefer a CLI helper sitting next to a GUI executable.
    let exe = cli_helper_for(kind, exe).unwrap_or_else(|| exe.to_path_buf());
    if exe.is_file() || exe.components().count() == 1 {
        Some(ArchiveBackend { kind, exe })
    } else {
        None
    }
}

fn cli_helper_for(kind: ArchiveBackendKind, exe: &Path) -> Option<PathBuf> {
    let dir = exe.parent()?;
    let helper = match kind {
        ArchiveBackendKind::WinRar => dir.join("Rar.exe"),
        ArchiveBackendKind::UnRar => dir.join("UnRAR.exe"),
        ArchiveBackendKind::SevenZip | ArchiveBackendKind::NanaZip => dir.join("7z.exe"),
        ArchiveBackendKind::PeaZip => dir.join(r"res\bin\7z\7z.exe"),
        ArchiveBackendKind::Bandizip => dir.join("bz.exe"),
    };
    helper.is_file().then_some(helper)
}

fn run_list(backend: &ArchiveBackend, path: &Path) -> Result<Vec<ListedArchiveEntry>, String> {
    if backend.kind.seven_zip_cli() {
        let output = hidden_command(&backend.exe)
            .args(["l", "-slt", "-p"])
            .arg(path)
            .output()
            .map_err(|e| e.to_string())?;
        if !output.status.success() {
            return Err(command_error(
                &output,
                &format!(
                    "{} could not list that archive.",
                    backend.kind.display_name()
                ),
            ));
        }
        return Ok(parse_7z_slt_listing(&String::from_utf8_lossy(
            &output.stdout,
        )));
    }
    if backend.kind.winrar_cli() {
        let output = hidden_command(&backend.exe)
            .args(["lt", "-p-"])
            .arg(path)
            .output()
            .map_err(|e| e.to_string())?;
        if !output.status.success() {
            return Err(command_error(
                &output,
                &format!(
                    "{} could not list that archive.",
                    backend.kind.display_name()
                ),
            ));
        }
        return Ok(parse_unrar_tech_listing(&String::from_utf8_lossy(
            &output.stdout,
        )));
    }
    // Bandizip: `bz l` is a simple listing; fall back to 7z-style if present.
    let output = hidden_command(&backend.exe)
        .args(["l"])
        .arg(path)
        .output()
        .map_err(|e| e.to_string())?;
    if !output.status.success() {
        return Err(command_error(
            &output,
            &format!(
                "{} could not list that archive.",
                backend.kind.display_name()
            ),
        ));
    }
    Ok(parse_bandizip_listing(&String::from_utf8_lossy(
        &output.stdout,
    )))
}

fn run_extract(
    backend: &ArchiveBackend,
    src: &Path,
    dest: &Path,
    selected: &[String],
    password: Option<&str>,
    conflict: &str,
    flatten: bool,
) -> Result<(), String> {
    let mut command = hidden_command(&backend.exe);
    if backend.kind.seven_zip_cli() {
        command.arg(if flatten { "e" } else { "x" });
        command.arg(src);
        command.arg(format!("-o{}", dest.display()));
        command.arg(match conflict {
            "replace" => "-aoa",
            "skip" => "-aos",
            _ => "-aou",
        });
        command.arg("-y");
        if let Some(password) = password.filter(|p| !p.is_empty()) {
            command.arg(format!("-p{password}"));
        } else {
            command.arg("-p");
        }
        for item in selected {
            command.arg(item);
        }
    } else if backend.kind.winrar_cli() {
        command.arg(if flatten { "e" } else { "x" });
        command.arg(match conflict {
            "replace" => "-o+",
            "skip" => "-o-",
            _ => "-or",
        });
        command.arg("-y");
        command.arg("-ibck");
        if let Some(password) = password.filter(|p| !p.is_empty()) {
            command.arg(format!("-p{password}"));
        } else {
            command.arg("-p-");
        }
        command.arg(src);
        command.arg(dest);
        for item in selected {
            command.arg(item);
        }
    } else {
        command.arg("x");
        command.arg("-y");
        command.arg(format!("-o:{}", dest.display()));
        if let Some(password) = password.filter(|p| !p.is_empty()) {
            command.arg(format!("-p:{password}"));
        }
        command.arg(src);
        for item in selected {
            command.arg(item);
        }
    }
    let output = command.output().map_err(|e| e.to_string())?;
    if output.status.success() {
        Ok(())
    } else {
        Err(command_error(
            &output,
            &format!(
                "{} could not extract that archive.",
                backend.kind.display_name()
            ),
        ))
    }
}

pub fn parse_7z_slt_listing(stdout: &str) -> Vec<ListedArchiveEntry> {
    let mut entries = Vec::new();
    let mut name = String::new();
    let mut size = 0_u64;
    let mut is_dir = false;
    let mut encrypted = false;
    for line in stdout.lines() {
        if let Some(value) = line.strip_prefix("Path = ") {
            if !name.is_empty() {
                entries.push(ListedArchiveEntry {
                    name: std::mem::take(&mut name),
                    size,
                    is_dir,
                    encrypted,
                });
            }
            name = value.to_string();
            size = 0;
            is_dir = false;
            encrypted = false;
        } else if let Some(value) = line.strip_prefix("Size = ") {
            size = value.trim().parse().unwrap_or(0);
        } else if let Some(value) = line.strip_prefix("Folder = ") {
            is_dir = value.trim() == "+";
        } else if let Some(value) = line.strip_prefix("Encrypted = ") {
            encrypted = value.trim() == "+";
        }
    }
    if !name.is_empty() {
        entries.push(ListedArchiveEntry {
            name,
            size,
            is_dir,
            encrypted,
        });
    }
    entries
}

pub fn parse_unrar_tech_listing(stdout: &str) -> Vec<ListedArchiveEntry> {
    let mut entries = Vec::new();
    let mut name = String::new();
    let mut size = 0_u64;
    let mut is_dir = false;
    let mut encrypted = false;
    let flush = |entries: &mut Vec<ListedArchiveEntry>,
                 name: &mut String,
                 size: &mut u64,
                 is_dir: &mut bool,
                 encrypted: &mut bool| {
        if !name.is_empty() {
            entries.push(ListedArchiveEntry {
                name: std::mem::take(name),
                size: *size,
                is_dir: *is_dir,
                encrypted: *encrypted,
            });
        }
        *size = 0;
        *is_dir = false;
        *encrypted = false;
    };
    for raw in stdout.lines() {
        let line = raw.trim();
        if let Some(value) = line.strip_prefix("Name: ") {
            flush(
                &mut entries,
                &mut name,
                &mut size,
                &mut is_dir,
                &mut encrypted,
            );
            name = value.trim().to_string();
        } else if let Some(value) = line.strip_prefix("Size: ") {
            size = value.trim().parse().unwrap_or(0);
        } else if let Some(value) = line.strip_prefix("Type: ") {
            is_dir = value.trim().eq_ignore_ascii_case("Directory");
        } else if line.to_ascii_lowercase().contains("encrypted") {
            encrypted = true;
        }
    }
    flush(
        &mut entries,
        &mut name,
        &mut size,
        &mut is_dir,
        &mut encrypted,
    );
    entries
}

fn parse_bandizip_listing(stdout: &str) -> Vec<ListedArchiveEntry> {
    let mut entries = Vec::new();
    for line in stdout.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty()
            || trimmed.starts_with("Bandizip")
            || trimmed.starts_with("---")
            || trimmed.starts_with("Date")
            || trimmed.starts_with("Listing")
        {
            continue;
        }
        // Typical: `2024-01-01 12:00:00  1234  folder/file.txt`
        let parts: Vec<&str> = trimmed.split_whitespace().collect();
        let name = parts.last().copied().unwrap_or(trimmed);
        if name.is_empty() || name.eq_ignore_ascii_case("name") {
            continue;
        }
        let size = parts
            .iter()
            .rev()
            .nth(1)
            .and_then(|value| value.replace(',', "").parse().ok())
            .unwrap_or(0);
        entries.push(ListedArchiveEntry {
            name: name.to_string(),
            size,
            is_dir: name.ends_with('/') || name.ends_with('\\'),
            encrypted: false,
        });
    }
    entries
}

fn is_archive_header_entry(archive: &Path, entry_name: &str, entry_size: u64) -> bool {
    let normalized = entry_name.replace('/', "\\");
    let archive_text = archive.to_string_lossy().replace('/', "\\");
    if normalized.eq_ignore_ascii_case(&archive_text) {
        return true;
    }
    if let Some(file_name) = archive.file_name() {
        if entry_name.eq_ignore_ascii_case(&file_name.to_string_lossy()) {
            if let Ok(meta) = fs::metadata(archive) {
                return meta.len() == entry_size;
            }
        }
    }
    false
}

fn hidden_command(exe: &Path) -> ProcessCommand {
    let command = ProcessCommand::new(exe);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        let mut command = command;
        command.creation_flags(0x0800_0000);
        command
    }
    #[cfg(not(windows))]
    {
        command
    }
}

fn command_error(output: &std::process::Output, fallback: &str) -> String {
    let stderr = String::from_utf8_lossy(&output.stderr).trim().to_string();
    let stdout = String::from_utf8_lossy(&output.stdout).trim().to_string();
    if !stderr.is_empty() {
        stderr
    } else if !stdout.is_empty() {
        stdout
    } else {
        fallback.to_string()
    }
}

#[cfg(windows)]
fn app_paths_exe(exe_name: &str) -> Option<PathBuf> {
    crate::file_handlers::app_paths_executable(exe_name)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn archive_extensions_include_common_windows_formats() {
        for ext in ["rar", "zip", "7z", "tgz", "bz2", "zst", "cab", "iso", "jar"] {
            assert!(is_archive_ext(ext), "{ext}");
        }
        assert!(!is_archive_ext("txt"));
        assert!(is_archive_path(Path::new("pack.tar.gz")));
        assert!(is_archive_path(Path::new("GAME.RAR")));
    }

    #[test]
    fn extract_stem_strips_compound_suffixes() {
        assert_eq!(archive_extract_stem("backup.tar.gz"), "backup");
        assert_eq!(archive_extract_stem("backup.tgz"), "backup");
        assert_eq!(archive_extract_stem("photos.rar"), "photos");
        assert_eq!(archive_extract_stem("src.tar.bz2"), "src");
    }

    #[test]
    fn parses_7z_technical_listing() {
        let stdout = "\
Path = C:\\tmp\\demo.rar
Size = 99
Type = Rar

Path = docs\\readme.txt
Size = 12
Folder = -
Encrypted = -

Path = docs
Size = 0
Folder = +
Encrypted = -
";
        let entries = parse_7z_slt_listing(stdout);
        assert_eq!(entries.len(), 3);
        assert_eq!(entries[1].name, "docs\\readme.txt");
        assert_eq!(entries[1].size, 12);
        assert!(entries[2].is_dir);
    }

    #[test]
    fn parses_unrar_technical_listing() {
        let stdout = "\
Archive: demo.rar
Details: RAR 5

        Name: docs/readme.txt
        Type: File
        Size: 12
 Packed size: 12
       Flags: 

        Name: secret.bin
        Type: File
        Size: 4
       Flags: encrypted
";
        let entries = parse_unrar_tech_listing(stdout);
        assert_eq!(entries.len(), 2);
        assert_eq!(entries[0].name, "docs/readme.txt");
        assert!(!entries[0].encrypted);
        assert!(entries[1].encrypted);
    }

    #[test]
    fn rar_missing_tool_message_mentions_winrar() {
        let message = missing_backend_message(Path::new("pack.rar"));
        assert!(message.contains("WinRAR"), "{message}");
        assert!(message.contains("7-Zip"), "{message}");
    }
}
