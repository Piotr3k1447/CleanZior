//! Cienka warstwa na Windows API.
use crate::tr;
use std::{cell::RefCell, collections::HashSet, mem, os::windows::ffi::OsStrExt, path::Path, ptr};
use windows_sys::Win32::{
    Foundation::*, Storage::FileSystem::*, System::{Threading::*, Com::*, Diagnostics::ToolHelp::*, Ioctl::*, IO::DeviceIoControl, Registry::*, SystemInformation::GetLocalTime}, UI::{Shell::*, WindowsAndMessaging::*},
};

pub const DIR: u32 = FILE_ATTRIBUTE_DIRECTORY;
pub const LINK: u32 = FILE_ATTRIBUTE_REPARSE_POINT;

pub fn wide(s: &str) -> Vec<u16> { s.encode_utf16().chain([0]).collect() }

/// Ścieżka z prefiksem \\?\, żeby działały też bardzo długie nazwy. Bez końcowego zera.
pub fn long(p: &Path) -> Vec<u16> {
    let mut v: Vec<u16> = r"\\?\".encode_utf16().collect();
    v.extend(p.as_os_str().encode_wide());
    v
}
pub fn child(dir: &[u16], name: &[u16]) -> Vec<u16> {
    let mut v = Vec::with_capacity(dir.len() + name.len() + 2);
    v.extend_from_slice(dir);
    if v.last() != Some(&92) { v.push(92); }
    v.extend_from_slice(name);
    v
}
pub fn z(p: &[u16]) -> Vec<u16> { let mut v = p.to_vec(); v.push(0); v }
/// Do wyświetlania i porównań: bez prefiksu \\?\.
pub fn show(p: &[u16]) -> String {
    let s = String::from_utf16_lossy(p);
    s.strip_prefix(r"\\?\").map(str::to_owned).unwrap_or(s)
}

pub struct Raw<'a> { pub name: &'a [u16], pub attr: u32, pub len: u64, pub newest: i64, /** z uwzględnieniem ostatniego odczytu */ pub used: i64 }

thread_local!(static BUF: RefCell<Vec<Vec<u64>>> = const { RefCell::new(Vec::new()) });

/// Czyta folder dużymi porcjami (64 KB). Zwraca false, gdy nie udało się odczytać całości.
pub fn each(dir: &[u16], mut f: impl FnMut(Raw)) -> bool {
    unsafe {
        let h = CreateFileW(z(dir).as_ptr(), FILE_LIST_DIRECTORY, 7, ptr::null(), OPEN_EXISTING,
            FILE_FLAG_BACKUP_SEMANTICS | FILE_FLAG_OPEN_REPARSE_POINT, ptr::null_mut());
        if h == INVALID_HANDLE_VALUE { return false; }
        let mut buf = BUF.with(|b| b.borrow_mut().pop()).unwrap_or_else(|| vec![0u64; 8192]);
        let base = buf.as_mut_ptr() as *mut u8;
        while GetFileInformationByHandleEx(h, FileFullDirectoryInfo, base as _, 65536) != 0 {
            let mut off = 0usize;
            loop {
                let e = base.add(off) as *const FILE_FULL_DIR_INFO;
                let name = std::slice::from_raw_parts(ptr::addr_of!((*e).FileName) as *const u16, (*e).FileNameLength as usize / 2);
                if name != [46] && name != [46, 46] {
                    f(Raw { name, attr: (*e).FileAttributes, len: (*e).EndOfFile as u64, newest: (*e).LastWriteTime.max((*e).CreationTime), used: (*e).LastWriteTime.max((*e).CreationTime).max((*e).LastAccessTime) });
                }
                if (*e).NextEntryOffset == 0 { break; }
                off += (*e).NextEntryOffset as usize;
            }
        }
        let ok = GetLastError() == ERROR_NO_MORE_FILES;
        CloseHandle(h);
        BUF.with(|b| b.borrow_mut().push(buf));
        ok
    }
}

/// (atrybuty, rozmiar, najnowsza z dat) samej pozycji, bez wchodzenia w link.
pub fn stat(p: &[u16]) -> Option<(u32, u64, i64)> { stat_all(p).map(|s| (s.0, s.1, s.2)) }
/// Jak `stat`, ale data uwzględnia też ostatni odczyt.
pub fn stat_used(p: &[u16]) -> Option<(u32, u64, i64)> { stat_all(p).map(|s| (s.0, s.1, s.2.max(s.3))) }
fn stat_all(p: &[u16]) -> Option<(u32, u64, i64, i64)> {
    unsafe {
        let mut d: WIN32_FILE_ATTRIBUTE_DATA = mem::zeroed();
        if GetFileAttributesExW(z(p).as_ptr(), GetFileExInfoStandard, &mut d as *mut _ as _) == 0 { return None; }
        let t = |f: FILETIME| ((f.dwHighDateTime as i64) << 32) | f.dwLowDateTime as i64;
        Some((d.dwFileAttributes, ((d.nFileSizeHigh as u64) << 32) | d.nFileSizeLow as u64, t(d.ftLastWriteTime).max(t(d.ftCreationTime)), t(d.ftLastAccessTime)))
    }
}

pub fn now() -> i64 {
    let d = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap();
    (d.as_nanos() / 100) as i64 + 116_444_736_000_000_000
}

pub enum Del { Ok, Gone, Failed }
fn outcome(ok: i32) -> Del {
    if ok != 0 { return Del::Ok; }
    match unsafe { GetLastError() } { ERROR_FILE_NOT_FOUND | ERROR_PATH_NOT_FOUND => Del::Gone, _ => Del::Failed }
}
pub fn delete_file(p: &[u16]) -> Del {
    let w = z(p);
    unsafe {
        let r = outcome(DeleteFileW(w.as_ptr()));
        if matches!(r, Del::Failed) {
            let a = GetFileAttributesW(w.as_ptr());
            if a != INVALID_FILE_ATTRIBUTES && a & FILE_ATTRIBUTE_READONLY != 0 {
                SetFileAttributesW(w.as_ptr(), a & !FILE_ATTRIBUTE_READONLY);
                let again = outcome(DeleteFileW(w.as_ptr()));
                if matches!(again, Del::Failed) { SetFileAttributesW(w.as_ptr(), a); }
                return again;
            }
        }
        r
    }
}
/// Usuwa pusty folder albo sam link (junction), nigdy jego cel.
pub fn delete_dir(p: &[u16]) -> Del {
    let w = z(p);
    unsafe {
        let r = outcome(RemoveDirectoryW(w.as_ptr()));
        if matches!(r, Del::Failed) {
            let a = GetFileAttributesW(w.as_ptr());
            if a != INVALID_FILE_ATTRIBUTES && a & FILE_ATTRIBUTE_READONLY != 0 {
                SetFileAttributesW(w.as_ptr(), a & !FILE_ATTRIBUTE_READONLY);
                return outcome(RemoveDirectoryW(w.as_ptr()));
            }
        }
        r
    }
}

/// Nazwy działających programów, małymi literami i bez ".exe".
pub fn processes() -> HashSet<String> { process_list().into_iter().map(|p| p.0).collect() }
/// Pełna ścieżka działającego programu.
pub fn process_path(id: u32) -> Option<String> {
    unsafe {
        let h = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, id);
        if h.is_null() { return None; }
        let (mut b, mut n) = ([0u16; 1024], 1024u32);
        let ok = QueryFullProcessImageNameW(h, PROCESS_NAME_WIN32, b.as_mut_ptr(), &mut n);
        CloseHandle(h);
        (ok != 0).then(|| String::from_utf16_lossy(&b[..n as usize]))
    }
}
pub fn process_list() -> Vec<(String, u32)> {
    let mut set = vec![];
    unsafe {
        let h = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
        if h == INVALID_HANDLE_VALUE { return set; }
        let mut e: PROCESSENTRY32W = mem::zeroed();
        e.dwSize = mem::size_of::<PROCESSENTRY32W>() as u32;
        let mut ok = Process32FirstW(h, &mut e);
        while ok != 0 {
            let n = e.szExeFile.iter().position(|c| *c == 0).unwrap_or(e.szExeFile.len());
            let s = String::from_utf16_lossy(&e.szExeFile[..n]).to_lowercase();
            set.push((s.strip_suffix(".exe").unwrap_or(&s).to_owned(), e.th32ProcessID));
            ok = Process32NextW(h, &mut e);
        }
        CloseHandle(h);
    }
    set
}

pub fn bin_size(drive: &str) -> (u64, u64) {
    unsafe {
        let mut i: SHQUERYRBINFO = mem::zeroed();
        i.cbSize = mem::size_of::<SHQUERYRBINFO>() as u32;
        if SHQueryRecycleBinW(wide(drive).as_ptr(), &mut i) == 0 { (i.i64Size as u64, i.i64NumItems as u64) } else { (0, 0) }
    }
}
pub fn bin_empty(drive: &str) -> bool {
    unsafe { SHEmptyRecycleBinW(ptr::null_mut(), wide(drive).as_ptr(), SHERB_NOCONFIRMATION | SHERB_NOPROGRESSUI | SHERB_NOSOUND) == 0 }
}

/// (całość, wolne) w bajtach.
pub fn disk(drive: &str) -> (u64, u64) {
    let (mut total, mut free) = (0u64, 0u64);
    unsafe { GetDiskFreeSpaceExW(wide(drive).as_ptr(), ptr::null_mut(), &mut total, &mut free); }
    (total, free)
}
pub fn is_admin() -> bool { unsafe { IsUserAnAdmin() != 0 } }
/// Uruchamia ten program ponownie z uprawnieniami administratora (Windows zapyta o zgodę).
pub fn relaunch_admin(arg: &str) -> bool {
    let Ok(exe) = std::env::current_exe() else { return false };
    unsafe { ShellExecuteW(ptr::null_mut(), wide("runas").as_ptr(), wide(&exe.to_string_lossy()).as_ptr(), wide(arg).as_ptr(), ptr::null(), 1) as isize > 32 }
}

/// Dyski lokalne: (np. "D:\\", nazwa).
pub fn drives() -> Vec<(String, String)> {
    let mask = unsafe { GetLogicalDrives() };
    (0..26u8).filter(|i| mask >> i & 1 == 1).filter_map(|i| unsafe {
        let d = format!("{}:\\", (b'A' + i) as char);
        if GetDriveTypeW(wide(&d).as_ptr()) != 3 || disk(&d).0 == 0 { return None; }
        let mut n = [0u16; 64];
        GetVolumeInformationW(wide(&d).as_ptr(), n.as_mut_ptr(), 64, ptr::null_mut(), ptr::null_mut(), ptr::null_mut(), ptr::null_mut(), 0);
        let l = n.iter().position(|c| *c == 0).unwrap_or(0);
        Some((d, String::from_utf16_lossy(&n[..l])))
    }).collect()
}

/// Czy to dysk talerzowy. Gdy nie wiadomo, zakładamy, że nie.
pub fn spinning(root: &str) -> bool {
    if root.len() < 2 { return false; }
    unsafe {
        let h = CreateFileW(wide(&format!(r"\\.\{}", &root[..2])).as_ptr(), 0, 3, ptr::null(), OPEN_EXISTING, 0, ptr::null_mut());
        if h == INVALID_HANDLE_VALUE { return false; }
        let q = STORAGE_PROPERTY_QUERY { PropertyId: StorageDeviceSeekPenaltyProperty, QueryType: PropertyStandardQuery, AdditionalParameters: [0] };
        let mut r: DEVICE_SEEK_PENALTY_DESCRIPTOR = mem::zeroed();
        let mut n = 0;
        let ok = DeviceIoControl(h, IOCTL_STORAGE_QUERY_PROPERTY, &q as *const _ as _, mem::size_of_val(&q) as u32, &mut r as *mut _ as _, mem::size_of_val(&r) as u32, &mut n, ptr::null_mut());
        CloseHandle(h);
        ok != 0 && r.IncursSeekPenalty as u8 != 0
    }
}

/// Otwiera plik do odczytu bez zmieniania jego daty ostatniego użycia.
pub fn open_quiet(p: &[u16]) -> Option<std::fs::File> {
    use std::os::windows::io::FromRawHandle;
    unsafe {
        let w = z(p);
        let open = |a| CreateFileW(w.as_ptr(), a, 7, ptr::null(), OPEN_EXISTING, FILE_FLAG_OPEN_REPARSE_POINT, ptr::null_mut());
        let mut h = open(GENERIC_READ | FILE_WRITE_ATTRIBUTES);
        if h != INVALID_HANDLE_VALUE {
            let keep = FILETIME { dwLowDateTime: u32::MAX, dwHighDateTime: u32::MAX };
            SetFileTime(h, ptr::null(), &keep, ptr::null());
        } else { h = open(GENERIC_READ); }
        if h == INVALID_HANDLE_VALUE { None } else { Some(std::fs::File::from_raw_handle(h as _)) }
    }
}
/// Numer pliku na dysku; taki sam mają twarde linki.
pub fn file_id(f: &std::fs::File) -> Option<u64> {
    use std::os::windows::io::AsRawHandle;
    unsafe {
        let mut i: BY_HANDLE_FILE_INFORMATION = mem::zeroed();
        if GetFileInformationByHandle(f.as_raw_handle() as _, &mut i) == 0 { return None; }
        Some((((i.nFileIndexHigh as u64) << 32) | i.nFileIndexLow as u64) ^ ((i.dwVolumeSerialNumber as u64) << 40))
    }
}

/// Przenosi do Kosza. Gdy coś się w nim nie mieści, Windows sam pyta, czy usunąć na stałe.
pub fn recycle(p: &str, hwnd: isize) -> Result<(), String> {
    if p.encode_utf16().count() >= 260 { return Err(tr!("ścieżka jest za długa dla Kosza").into()); }
    let mut from = wide(p); from.push(0);
    let code = unsafe {
        let com = CoInitializeEx(ptr::null(), COINIT_APARTMENTTHREADED as u32);
        let mut o: SHFILEOPSTRUCTW = mem::zeroed();
        o.hwnd = hwnd as _; o.wFunc = FO_DELETE; o.pFrom = from.as_ptr();
        o.fFlags = (FOF_ALLOWUNDO | FOF_NOCONFIRMATION | FOF_WANTNUKEWARNING | FOF_SILENT | FOF_NOERRORUI) as u16;
        let r = SHFileOperationW(&mut o);
        if com >= 0 { CoUninitialize(); }
        if r == 0 && o.fAnyOperationsAborted != 0 { -1 } else { r }
    };
    if stat(&long(Path::new(p))).is_none() { return Ok(()); }
    Err(if code == -1 { tr!("anulowano").into() } else { tr!("Windows odmówił usunięcia (kod {1})", code) })
}

/// Wpisy bieżącego użytkownika (HKEY_CURRENT_USER).
pub fn user_set(key: &str, name: &str, val: &str) -> bool {
    let v = wide(val);
    unsafe { RegSetKeyValueW(HKEY_CURRENT_USER, wide(key).as_ptr(), wide(name).as_ptr(), REG_SZ, v.as_ptr() as _, (v.len() * 2) as u32) == 0 }
}
pub fn user_set_num(key: &str, name: &str, val: u32) -> bool {
    unsafe { RegSetKeyValueW(HKEY_CURRENT_USER, wide(key).as_ptr(), wide(name).as_ptr(), REG_DWORD, &val as *const u32 as _, 4) == 0 }
}
pub fn user_has(key: &str) -> bool { unsafe { let mut h = ptr::null_mut(); let ok = RegOpenKeyExW(HKEY_CURRENT_USER, wide(key).as_ptr(), 0, KEY_READ, &mut h) == 0; if ok { RegCloseKey(h); } ok } }
pub fn now_unix() -> i64 { std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs() as i64) }
pub fn user_get(key: &str, name: &str) -> Option<String> {
    let mut b = [0u16; 1024]; let mut n = 2048u32;
    unsafe { if RegGetValueW(HKEY_CURRENT_USER, wide(key).as_ptr(), wide(name).as_ptr(), RRF_RT_REG_SZ, ptr::null_mut(), b.as_mut_ptr() as _, &mut n) != 0 { return None; } }
    Some(String::from_utf16_lossy(&b[..b.iter().position(|c| *c == 0).unwrap_or(0)]))
}
/// Wszystkie wartości klucza użytkownika: nazwa i surowe dane.
pub fn user_values(key: &str) -> Vec<(String, Vec<u8>)> {
    let mut o = vec![];
    unsafe {
        let mut h = ptr::null_mut();
        if RegOpenKeyExW(HKEY_CURRENT_USER, wide(key).as_ptr(), 0, KEY_READ, &mut h) != 0 { return o; }
        let (mut n, mut d) = (vec![0u16; 16_384], vec![0u8; 4096]);
        for i in 0.. {
            let (mut l, mut m) = (n.len() as u32, d.len() as u32);
            match RegEnumValueW(h, i, n.as_mut_ptr(), &mut l, ptr::null(), ptr::null_mut(), d.as_mut_ptr(), &mut m) { 0 => o.push((String::from_utf16_lossy(&n[..l as usize]), d[..m as usize].to_vec())), 234 => {} _ => break }
        }
        RegCloseKey(h);
    }
    o
}
pub fn user_del_key(key: &str) { unsafe { RegDeleteKeyW(HKEY_CURRENT_USER, wide(key).as_ptr()); } }

/// Wartości tekstowe w HKEY_LOCAL_MACHINE.
pub fn reg_set(key: &str, name: &str, val: &str) -> bool {
    let v = wide(val);
    unsafe { RegSetKeyValueW(HKEY_LOCAL_MACHINE, wide(key).as_ptr(), wide(name).as_ptr(), REG_SZ, v.as_ptr() as _, (v.len() * 2) as u32) == 0 }
}
pub fn reg_get(key: &str, name: &str) -> Option<String> {
    let mut b = [0u16; 512]; let mut n = 1024u32;
    unsafe { if RegGetValueW(HKEY_LOCAL_MACHINE, wide(key).as_ptr(), wide(name).as_ptr(), RRF_RT_REG_SZ, ptr::null_mut(), b.as_mut_ptr() as _, &mut n) != 0 { return None; } }
    Some(String::from_utf16_lossy(&b[..b.iter().position(|c| *c == 0).unwrap_or(0)]))
}
pub fn reg_del(key: &str, name: &str) { unsafe { RegDeleteKeyValueW(HKEY_LOCAL_MACHINE, wide(key).as_ptr(), wide(name).as_ptr()); } }

/// Czy Windows działa teraz w trybie awaryjnym.
pub fn safe_mode() -> bool { unsafe { GetSystemMetrics(SM_CLEANBOOT) != 0 } }
/// Proste okienko systemowe. Zwraca true po wybraniu Tak lub OK.
pub fn message(text: &str, question: bool) -> bool {
    let f = if question { MB_YESNO | MB_ICONQUESTION | MB_DEFBUTTON2 } else { MB_OK | MB_ICONINFORMATION };
    let r = unsafe { MessageBoxW(ptr::null_mut(), wide(text).as_ptr(), wide(crate::NAME).as_ptr(), f | MB_SETFOREGROUND) };
    r == IDYES || r == IDOK
}

/// Języki wyświetlania Windows, od najważniejszego.
pub fn ui_languages() -> Vec<String> {
    use windows_sys::Win32::Globalization::{GetUserPreferredUILanguages, MUI_LANGUAGE_NAME};
    let (mut n, mut b, mut len) = (0u32, [0u16; 512], 512u32);
    if unsafe { GetUserPreferredUILanguages(MUI_LANGUAGE_NAME, &mut n, b.as_mut_ptr(), &mut len) } == 0 { return vec![]; }
    b[..len.min(512) as usize].split(|c| *c == 0).filter(|s| !s.is_empty()).map(String::from_utf16_lossy).collect()
}

/// Lokalna data i godzina do nazwy pliku, np. 2026-12-28 18-45-10.
pub fn stamp() -> String {
    unsafe {
        let mut t = mem::zeroed();
        GetLocalTime(&mut t);
        format!("{:04}-{:02}-{:02} {:02}-{:02}-{:02}", t.wYear, t.wMonth, t.wDay, t.wHour, t.wMinute, t.wSecond)
    }
}

/// Gry zapamiętane przez Windows (pasek gry), małymi literami. Tylko odczyt.
pub fn games() -> HashSet<String> {
    let base = r"System\GameConfigStore\Children"; let mut o = HashSet::new();
    unsafe {
        let mut h = ptr::null_mut();
        if RegOpenKeyExW(HKEY_CURRENT_USER, wide(base).as_ptr(), 0, KEY_READ, &mut h) != 0 { return o; }
        for i in 0.. {
            let mut n = [0u16; 256]; let mut l = 256u32;
            if RegEnumKeyExW(h, i, n.as_mut_ptr(), &mut l, ptr::null(), ptr::null_mut(), ptr::null_mut(), ptr::null_mut()) != 0 { break; }
            let k = format!("{base}\\{}", String::from_utf16_lossy(&n[..l as usize])); let mut b = [0u16; 1024]; let mut c = 2048u32;
            if RegGetValueW(HKEY_CURRENT_USER, wide(&k).as_ptr(), wide("MatchedExeFullPath").as_ptr(), RRF_RT_REG_SZ, ptr::null_mut(), b.as_mut_ptr() as _, &mut c) == 0 {
                o.insert(String::from_utf16_lossy(&b[..b.iter().position(|c| *c == 0).unwrap_or(0)]).to_lowercase());
            }
        }
        RegCloseKey(h);
    }
    o
}

/// Pasek tytułu w kolorze okna (0xRRGGBB). Windows 10 tego nie zna i zostawia swój ciemny.
pub fn title_color(hwnd: isize, rgb: u32) {
    let c = (rgb & 0xff) << 16 | rgb & 0xff00 | rgb >> 16;
    unsafe { windows_sys::Win32::Graphics::Dwm::DwmSetWindowAttribute(hwnd as _, 35, &c as *const u32 as _, 4); }
}
