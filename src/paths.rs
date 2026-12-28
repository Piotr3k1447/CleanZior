//! Ścieżki bazowe i druga, niezależna blokada miejsc, których nie wolno usuwać.
use std::path::{Path, PathBuf};

pub struct AppPaths {
    pub profile: PathBuf, pub local: PathBuf, pub roaming: PathBuf, pub temp: PathBuf,
    pub windows: PathBuf, pub program_data: PathBuf, pub drive: PathBuf, pub recycle_bin: bool,
    containers: Vec<String>, content: Vec<String>,
}

fn norm(p: &Path) -> String { p.to_string_lossy().trim_end_matches('\\').to_lowercase() }
fn under(child: &str, parent: &str) -> bool {
    child.strip_prefix(parent).is_some_and(|r| r.is_empty() || r.starts_with('\\'))
}

impl AppPaths {
    pub fn new(profile: PathBuf, local: PathBuf, roaming: PathBuf, windows: PathBuf, program_data: PathBuf, drive: PathBuf, recycle_bin: bool) -> Self {
        let temp = local.join("Temp");
        // Foldery bazowe: nie wolno usunąć ich ani niczego, co je zawiera.
        let mut containers: Vec<String> = [&profile, &local, &roaming, &temp, &windows, &program_data, &drive].iter().map(|p| norm(p)).collect();
        for d in ["Desktop", "Documents", "Downloads", "Pictures", "Videos", "Music", "source", ".claude", ".trae", ".codex", ".ollama", ".ssh"] { containers.push(norm(&profile.join(d))); }
        for d in ["System32", "WinSxS", "Installer"] { containers.push(norm(&windows.join(d))); }
        // Rozmowy, ustawienia i logowania: nie wolno też usunąć niczego w środku.
        let mut content: Vec<String> = [r".claude\projects", r".claude\uploads", r".claude\plugins", r".codex\sessions", ".ssh", "Pictures", "Videos", "Music"]
            .iter().map(|d| norm(&profile.join(d))).collect();
        for app in ["Trae", "Code", "Claude"] {
            for d in ["User", "ModularData", "Local Storage", "IndexedDB", "Backups", "Network"] { content.push(norm(&roaming.join(app).join(d))); }
        }
        // Kopie pulpitu i rejestru, które zrobił ten program.
        for d in ["Pulpit", "Kopie rejestru"] { content.push(norm(&local.join("Cleaner").join(d))); }
        Self { profile, local, roaming, temp, windows, program_data, drive, recycle_bin, containers, content }
    }

    pub fn real() -> Option<Self> {
        let e = |n: &str| std::env::var_os(n).map(PathBuf::from).filter(|p| p.is_absolute());
        let drive = PathBuf::from(format!("{}\\", std::env::var("SystemDrive").ok()?));
        Some(Self::new(e("USERPROFILE")?, e("LOCALAPPDATA")?, e("APPDATA")?, e("SystemRoot")?, e("ProgramData")?, drive, true))
    }
    pub fn drive_str(&self) -> String { self.drive.to_string_lossy().into_owned() }

    pub fn may_delete(&self, path: &str) -> bool {
        let p = path.trim_end_matches('\\').to_lowercase();
        if p.len() < 4 || p.ends_with(r"\sessiondata.vhdx") || p.split('\\').any(|s| s == "..") { return false; }
        !self.containers.iter().any(|c| under(c, &p)) && !self.content.iter().any(|c| under(c, &p) || under(&p, c))
    }
}
