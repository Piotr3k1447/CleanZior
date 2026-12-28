//! Instalacja dla bieżącego użytkownika, bez uprawnień administratora: jeden plik exe, skróty i wpis na liście aplikacji.
use crate::tr;
use crate::{win, NAME};
use std::{fs, os::windows::process::CommandExt, path::{Path, PathBuf}, process::Command};
use windows::{core::{Interface, HSTRING, PWSTR}, Win32::{Foundation::MAX_PATH, System::Com::*, UI::Shell::*}};

pub const UNINSTALL: &str = "--odinstaluj";
pub const QUIET: &str = "--cicho";

pub struct Place { pub dir: PathBuf, pub programs: PathBuf, pub desktop: PathBuf, /** klucz pod HKCU */ pub key: String, /** `%LOCALAPPDATA%\Cleaner` */ pub data: PathBuf }

pub(crate) fn known(id: &windows::core::GUID) -> Option<PathBuf> {
    unsafe {
        let p: PWSTR = SHGetKnownFolderPath(id, KF_FLAG_DEFAULT, None).ok()?;
        let s = p.to_string().ok(); CoTaskMemFree(Some(p.0 as _)); s.map(PathBuf::from)
    }
}
fn com<T>(f: impl FnOnce() -> windows::core::Result<T>) -> Result<T, String> {
    unsafe {
        let init = CoInitializeEx(None, COINIT_APARTMENTTHREADED).is_ok();
        let r = f().map_err(|e| e.message());
        if init { CoUninitialize(); }
        r
    }
}
fn shortcut(at: &Path, exe: &Path) -> Result<(), String> {
    com(|| unsafe {
        let l: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER)?;
        l.SetPath(&HSTRING::from(exe))?;
        l.SetWorkingDirectory(&HSTRING::from(exe.parent().unwrap_or(exe)))?;
        l.SetDescription(&HSTRING::from(tr!("Odzyskiwanie miejsca na dysku")))?;
        l.cast::<IPersistFile>()?.Save(&HSTRING::from(at), true)
    })
}
pub fn shortcut_target(at: &Path) -> Option<PathBuf> {
    com(|| unsafe {
        let l: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER)?;
        l.cast::<IPersistFile>()?.Load(&HSTRING::from(at), STGM_READ)?;
        let mut b = [0u16; MAX_PATH as usize];
        l.GetPath(&mut b, std::ptr::null_mut(), 0)?;
        Ok(PathBuf::from(String::from_utf16_lossy(&b[..b.iter().position(|c| *c == 0).unwrap_or(0)])))
    }).ok()
}
fn same(a: &Path, b: &Path) -> bool { a.to_string_lossy().eq_ignore_ascii_case(&b.to_string_lossy()) }

impl Place {
    pub fn real() -> Option<Self> {
        let local = known(&FOLDERID_LocalAppData)?;
        Some(Self { dir: known(&FOLDERID_UserProgramFiles).unwrap_or_else(|| local.join("Programs")).join(NAME), programs: known(&FOLDERID_Programs)?, desktop: known(&FOLDERID_Desktop)?,
            key: format!(r"Software\Microsoft\Windows\CurrentVersion\Uninstall\{NAME}"), data: local.join("Cleaner") })
    }
    pub fn exe(&self) -> PathBuf { self.dir.join(format!("{NAME}.exe")) }
    fn links(&self) -> [PathBuf; 2] { [&self.programs, &self.desktop].map(|d| d.join(format!("{NAME}.lnk"))) }
    pub fn installed(&self) -> bool { self.exe().is_file() }

    pub fn install(&self, bytes: &[u8], desktop: bool) -> Result<(), String> {
        fs::create_dir_all(&self.dir).map_err(|e| tr!("Nie udało się utworzyć folderu {1}: {2}", self.dir.display(), e))?;
        // Najpierw cały nowy plik obok, potem podmiana, więc przerwana instalacja nie psuje starej wersji.
        let (exe, new) = (self.exe(), self.dir.join(format!("{NAME}.nowy")));
        fs::write(&new, bytes).map_err(|e| tr!("Nie udało się zapisać programu: {1}", e))?;
        if fs::rename(&new, &exe).is_err() {
            let _ = fs::remove_file(&new);
            return Err(tr!("Nie udało się podmienić programu. Zamknij {1} i spróbuj ponownie.", NAME));
        }
        let [menu, desk] = self.links();
        shortcut(&menu, &exe).map_err(|e| tr!("Program jest zainstalowany, ale nie udało się dodać skrótu w menu Start: {1}", e))?;
        if desktop { shortcut(&desk, &exe).map_err(|e| tr!("Program jest zainstalowany, ale nie udało się dodać skrótu na pulpicie: {1}", e))?; }
        let q = format!("\"{}\"", exe.display());
        let ok = [("DisplayName", NAME.to_string()), ("DisplayVersion", env!("CARGO_PKG_VERSION").into()), ("Publisher", "Nubzior".into()), ("DisplayIcon", exe.to_string_lossy().into_owned()),
            ("InstallLocation", self.dir.to_string_lossy().into_owned()), ("URLInfoAbout", "https://github.com/Piotr3k1447/CleanZior".into()),
            ("UninstallString", format!("{q} {UNINSTALL}")), ("QuietUninstallString", format!("{q} {UNINSTALL} {QUIET}"))]
            .iter().all(|(n, v)| win::user_set(&self.key, n, v))
            & [("EstimatedSize", bytes.len().div_ceil(1024) as u32), ("NoModify", 1), ("NoRepair", 1)].iter().all(|(n, v)| win::user_set_num(&self.key, n, *v));
        if ok { Ok(()) } else { Err(tr!("Program jest zainstalowany, ale nie udało się dodać go do listy aplikacji Windows.").into()) }
    }

    /// Po aktualizacji: nowy numer wersji na liście aplikacji, jeśli to zainstalowany program.
    pub fn refresh(&self, exe: &Path) {
        if !same(exe, &self.exe()) || !win::user_has(&self.key) { return; }
        win::user_set(&self.key, "DisplayVersion", env!("CARGO_PKG_VERSION"));
        if let Ok(m) = fs::metadata(exe) { win::user_set_num(&self.key, "EstimatedSize", m.len().div_ceil(1024) as u32); }
    }

    /// Usuwa skróty do tej instalacji, wpis na liście aplikacji i dane okna. Kopie rejestru zostają.
    /// Sam plik exe usuwa `remove_exe`, bo działający program nie może skasować siebie.
    pub fn uninstall(&self, data: bool) {
        for l in self.links() { if shortcut_target(&l).is_some_and(|t| same(&t, &self.exe())) { let _ = fs::remove_file(&l); } }
        if data { // otwarta wersja portable korzysta z tych samych danych
            let _ = fs::remove_dir_all(self.data.join("WebView2"));
            for f in ["usuniete.json", "jezyk.txt"] { let _ = fs::remove_file(self.data.join(f)); }
            let _ = fs::remove_dir(&self.data); // tylko pusty
        }
        win::user_del_key(&self.key);
    }
    pub fn remove_exe(&self) {
        let (e, d) = (self.exe(), self.dir.clone());
        let sys = PathBuf::from(std::env::var_os("SystemRoot").unwrap_or_else(|| r"C:\Windows".into())).join("System32");
        let ping = sys.join("PING.EXE");
        let line = format!("/d /c \"(for /l %i in (1,1,20) do @if exist \"{0}\" (\"{1}\" -n 2 127.0.0.1 >nul & del /f /q \"{0}\")) & rmdir \"{2}\"\"", e.display(), ping.display(), d.display());
        let _ = Command::new(sys.join("cmd.exe")).raw_arg(line).current_dir(std::env::temp_dir()).creation_flags(0x0800_0000).spawn();
    }
}
