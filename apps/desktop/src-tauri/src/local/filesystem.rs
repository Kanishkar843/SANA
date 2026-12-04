use super::grammar::App;
const MAX_SCAN: usize = 4_000;
const MAX_MATCHES: usize = 5;
const SEARCH_TIME: Duration = Duration::from_secs(2);
use std::{
    fs,
    path::{Component, Path, PathBuf},
    time::Duration,
};

#[cfg(windows)]
pub(super) fn system_program(file: &str) -> Result<PathBuf, String> {
    let windows = std::env::var_os("SystemRoot")
        .map(PathBuf::from)
        .filter(|path| path.is_absolute())
        .ok_or("The Windows system folder is unavailable.")?;
    Ok(windows.join(file))
}

#[cfg(windows)]
pub(super) fn launch(app: App) -> Result<String, String> {
    let (name, executable) = match app {
        App::Calculator => ("Calculator", "System32/calc.exe"),
        App::Notepad => ("Notepad", "System32/notepad.exe"),
        App::Paint => ("Paint", "System32/mspaint.exe"),
    };
    std::process::Command::new(system_program(executable)?)
        .spawn()
        .map_err(|_| format!("Windows could not open {name}."))?;
    Ok(format!("Opening {name}."))
}

#[cfg(not(windows))]
pub(super) fn launch(_: App) -> Result<String, String> {
    Err("App launching is supported on Windows.".into())
}

#[cfg(windows)]
pub(super) fn open_in_explorer(path: &Path) -> Result<(), String> {
    let _guard = pin_directory(path).map_err(|_| "The approved folder is unavailable.")?;
    std::process::Command::new(system_program("explorer.exe")?)
        .arg(display_path(path))
        .spawn()
        .map_err(|_| "Windows could not open the approved folder.")?;
    Ok(())
}

#[cfg(not(windows))]
pub(super) fn open_in_explorer(_: &Path) -> Result<(), String> {
    Err("Folder launching is supported on Windows.".into())
}

pub(super) fn display_path(path: &Path) -> String {
    let path = path.to_string_lossy();
    path.strip_prefix(r"\\?\").unwrap_or(&path).to_string()
}

fn reserved_path(path: &Path) -> bool {
    path.components().any(|piece| {
        let Component::Normal(name) = piece else {
            return false;
        };
        let name = name.to_string_lossy().to_ascii_lowercase();
        name.starts_with('.')
            || matches!(
                name.as_str(),
                "appdata"
                    | "windows"
                    | "programdata"
                    | "program files"
                    | "program files (x86)"
                    | "credentials"
                    | "credential manager"
                    | "login data"
                    | "local state"
                    | "ntuser.dat"
                    | "sam"
                    | "system volume information"
                    | "$recycle.bin"
                    | "id_rsa"
                    | "id_ed25519"
                    | "id_ecdsa"
                    | "keepass"
                    | "1password"
                    | "bitwarden"
                    | "passwords"
                    | "secrets"
                    | "tokens"
                    | "cookies"
            )
            || [".pem", ".key", ".kdbx", ".pfx", ".p12", ".dpapi"]
                .iter()
                .any(|extension| name.ends_with(extension))
    })
}

fn local_volume(path: &Path) -> bool {
    #[cfg(windows)]
    {
        use std::path::Prefix;
        matches!(path.components().next(),
            Some(Component::Prefix(prefix)) if matches!(prefix.kind(), Prefix::Disk(_) | Prefix::VerbatimDisk(_)))
    }
    #[cfg(not(windows))]
    {
        path.is_absolute()
    }
}

pub(super) fn checked_root(path: &Path) -> Result<PathBuf, String> {
    let generic = "Choose a local folder below your profile or on a local drive.";
    if !path.is_absolute()
        || !local_volume(path)
        || reserved_path(path)
        || path.components().any(|piece| piece == Component::ParentDir)
    {
        return Err(generic.into());
    }
    let canonical = fs::canonicalize(path).map_err(|_| "The selected folder is unavailable.")?;
    if canonical.to_str().is_none()
        || !local_volume(&canonical)
        || reserved_path(&canonical)
        || canonical
            .components()
            .filter(|piece| matches!(piece, Component::Normal(_)))
            .count()
            < 2
    {
        return Err(generic.into());
    }
    #[cfg(windows)]
    if let Some(home) =
        std::env::var_os("USERPROFILE").and_then(|value| fs::canonicalize(value).ok())
    {
        if display_path(&home).eq_ignore_ascii_case(&display_path(&canonical)) {
            return Err("Choose a specific folder rather than your entire user profile.".into());
        }
    }
    let _guard =
        pin_directory(&canonical).map_err(|_| "SANA could not verify the selected folder.")?;
    Ok(canonical)
}

pub(super) fn reopen_root(saved: &str) -> Result<PathBuf, String> {
    let canonical = checked_root(Path::new(saved))?;
    if display_path(&canonical) != saved {
        return Err("The approved folder moved. Choose it again in SANA settings.".into());
    }
    Ok(canonical)
}

fn is_restricted_metadata(metadata: &fs::Metadata) -> bool {
    if metadata.file_type().is_symlink() {
        return true;
    }
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        const HIDDEN: u32 = 0x02;
        const SYSTEM: u32 = 0x04;
        const REPARSE_POINT: u32 = 0x0400;
        metadata.file_attributes() & (HIDDEN | SYSTEM | REPARSE_POINT) != 0
    }
    #[cfg(not(windows))]
    {
        false
    }
}

#[cfg(windows)]
fn pin_directory(path: &Path) -> std::io::Result<fs::File> {
    use std::os::windows::fs::OpenOptionsExt;
    const FILE_SHARE_READ_WRITE: u32 = 0x03;
    const OPEN_DIRECTORY_NO_FOLLOW: u32 = 0x0220_0000;
    let file = fs::OpenOptions::new()
        .read(true)
        .share_mode(FILE_SHARE_READ_WRITE)
        .custom_flags(OPEN_DIRECTORY_NO_FOLLOW)
        .open(path)?;
    let metadata = file.metadata()?;
    if !metadata.is_dir() || is_restricted_metadata(&metadata) || fs::canonicalize(path)? != path {
        return Err(std::io::Error::other("Untrusted directory"));
    }
    Ok(file)
}

#[cfg(not(windows))]
fn pin_directory(path: &Path) -> std::io::Result<fs::File> {
    let metadata = fs::symlink_metadata(path)?;
    if !metadata.is_dir() || metadata.file_type().is_symlink() || fs::canonicalize(path)? != path {
        return Err(std::io::Error::other("Untrusted directory"));
    }
    fs::File::open(path)
}

pub(super) struct FileSearch<'a> {
    query: &'a str,
    pub(super) matches: Vec<String>,
    visited: usize,
    start: std::time::Instant,
}

impl<'a> FileSearch<'a> {
    pub(super) fn new(query: &'a str) -> Self {
        Self {
            query,
            matches: Vec::new(),
            visited: 0,
            start: std::time::Instant::now(),
        }
    }

    pub(super) fn full(&self) -> bool {
        self.matches.len() >= MAX_MATCHES
            || self.visited >= MAX_SCAN
            || self.start.elapsed() >= SEARCH_TIME
    }

    pub(super) fn scan(&mut self, root: &Path, folder: &Path, depth: u32) {
        if depth > 32 || self.full() {
            return;
        }
        // The directory handle excludes delete sharing on Windows. Keep ancestor
        // handles alive while descending and reject all reparse and hidden entries.
        let Ok(_guard) = pin_directory(folder) else {
            return;
        };
        let Ok(entries) = fs::read_dir(folder) else {
            return;
        };
        for entry in entries.flatten() {
            if self.full() {
                return;
            }
            self.visited += 1;
            let path = entry.path();
            let Ok(relative) = path.strip_prefix(root) else {
                continue;
            };
            if reserved_path(relative) {
                continue;
            }
            let Ok(metadata) = fs::symlink_metadata(&path) else {
                continue;
            };
            if is_restricted_metadata(&metadata) {
                continue;
            }
            if metadata.is_dir() {
                self.scan(root, &path, depth + 1);
            } else if metadata.is_file()
                && entry
                    .file_name()
                    .to_string_lossy()
                    .to_lowercase()
                    .contains(self.query)
            {
                let relative: String = relative
                    .to_string_lossy()
                    .chars()
                    .filter(|ch| !ch.is_control())
                    .take(160)
                    .collect();
                self.matches.push(relative);
            }
        }
    }
}
