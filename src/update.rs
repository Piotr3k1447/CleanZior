//! Aktualizacje z wydań na GitHubie: sprawdzenie, pobranie, suma SHA-256 i podmiana pliku z możliwością powrotu.
use crate::tr;
use crate::win::wide;
use serde_json::Value;
use std::{fs, path::{Path, PathBuf}, ptr, sync::atomic::{AtomicBool, AtomicU64, Ordering::Relaxed}};
use windows_sys::Win32::{Networking::WinHttp::*, Security::Cryptography::{BCryptHash, BCRYPT_SHA256_ALG_HANDLE}};

pub const API: &str = "https://api.github.com/repos/Piotr3k1447/CleanZior/releases/latest";
const FILES: &str = "https://github.com/Piotr3k1447/CleanZior/releases/download/";
const ASSET: &str = "CleanZior-portable.exe";
const MAX: usize = 100 << 20;
/// Uruchomienie nowej wersji zaraz po podmianie. Po znaku „=” nazwa zdarzenia, którym zgłasza, że działa.
pub const AFTER: &str = "--po-aktualizacji=";

#[derive(Clone, Debug, PartialEq)]
pub struct Release { pub version: String, pub notes: String, pub url: String, pub size: u64, pub sha: String }

fn nums(v: &str) -> Option<[u32; 3]> { let mut i = v.trim().trim_start_matches('v').split('.').map(|x| x.parse().ok()); let r = [i.next()??, i.next()??, i.next()??]; i.next().is_none().then_some(r) }
pub fn newer(new: &str, old: &str) -> bool { matches!((nums(new), nums(old)), (Some(a), Some(b)) if a > b) }

/// Nowsze wydanie z odpowiedzi GitHuba. Bez sumy kontrolnej albo z obcym adresem pliku nie ma aktualizacji.
pub fn parse(json: &[u8], current: &str, files: &str) -> Option<Release> {
    let v: Value = serde_json::from_slice(json).ok()?;
    if v["draft"] == true || v["prerelease"] == true { return None; }
    let version = v["tag_name"].as_str()?.trim_start_matches('v').to_owned();
    if !newer(&version, current) { return None; }
    let a = v["assets"].as_array()?.iter().find(|a| a["name"] == ASSET)?;
    let url = a["browser_download_url"].as_str()?.to_owned();
    let sha = a["digest"].as_str()?.strip_prefix("sha256:")?.to_lowercase();
    let size = a["size"].as_u64()?;
    if !url.starts_with(files) || sha.len() != 64 || !sha.bytes().all(|b| b.is_ascii_hexdigit()) || size == 0 || size > MAX as u64 { return None; }
    Some(Release { version, notes: v["body"].as_str().unwrap_or("").to_owned(), url, size, sha })
}
pub fn check(current: &str) -> Option<Release> {
    // Tylko w wersji deweloperskiej: próba całej aktualizacji na lokalnym serwerze.
    #[cfg(debug_assertions)]
    if let Ok(u) = std::env::var("CLEANER_TEST_API") { return parse(&get(&u, 2 << 20, &AtomicU64::new(0), &AtomicBool::new(false)).ok()?, current, "http://127.0.0.1"); }
    parse(&get(API, 2 << 20, &AtomicU64::new(0), &AtomicBool::new(false)).ok()?, current, FILES) }

struct H(*mut core::ffi::c_void);
impl Drop for H { fn drop(&mut self) { if !self.0.is_null() { unsafe { WinHttpCloseHandle(self.0); } } } }

/// Pobiera do pamięci. Tylko HTTPS; zwykłe HTTP działa wyłącznie w wersji deweloperskiej z tego komputera.
pub fn get(url: &str, max: usize, done: &AtomicU64, stop: &AtomicBool) -> Result<Vec<u8>, String> {
    let bad = || tr!("Nie udało się połączyć z GitHubem.").to_string();
    let (tls, rest) = if let Some(r) = url.strip_prefix("https://") { (true, r) } else if let Some(r) = url.strip_prefix("http://127.0.0.1").filter(|_| cfg!(debug_assertions)) { (false, &url[url.len() - r.len() - 9..]) } else { return Err(tr!("Nieobsługiwany adres.").into()) };
    let (host, path) = rest.split_once('/').ok_or_else(bad)?;
    let (host, port) = host.split_once(':').map_or((host, if tls { 443 } else { 80 }), |(h, p)| (h, p.parse().unwrap_or(0)));
    unsafe {
        let s = H(WinHttpOpen(wide("CleanZior").as_ptr(), WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY, ptr::null(), ptr::null(), 0));
        if s.0.is_null() { return Err(bad()); }
        WinHttpSetTimeouts(s.0, 10_000, 10_000, 15_000, 20_000);
        let c = H(WinHttpConnect(s.0, wide(host).as_ptr(), port, 0));
        if c.0.is_null() { return Err(bad()); }
        let r = H(WinHttpOpenRequest(c.0, wide("GET").as_ptr(), wide(&format!("/{path}")).as_ptr(), ptr::null(), ptr::null(), ptr::null(), if tls { WINHTTP_FLAG_SECURE } else { 0 }));
        if r.0.is_null() || WinHttpSendRequest(r.0, ptr::null(), 0, ptr::null(), 0, 0, 0) == 0 || WinHttpReceiveResponse(r.0, ptr::null_mut()) == 0 { return Err(bad()); }
        let (mut code, mut n) = (0u32, 4u32);
        WinHttpQueryHeaders(r.0, WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER, ptr::null(), &mut code as *mut _ as _, &mut n, ptr::null_mut());
        if code != 200 { return Err(tr!("GitHub odpowiedział błędem {1}.", code)); }
        let (mut out, mut buf) = (vec![], vec![0u8; 1 << 16]);
        loop {
            if stop.load(Relaxed) { return Err("Zatrzymano.".into()); }
            let mut got = 0;
            if WinHttpReadData(r.0, buf.as_mut_ptr() as _, buf.len() as u32, &mut got) == 0 { return Err(tr!("Połączenie zostało przerwane.").into()); }
            if got == 0 { return Ok(out); }
            out.extend_from_slice(&buf[..got as usize]);
            if out.len() > max { return Err(tr!("Plik jest większy, niż powinien.").into()); }
            done.store(out.len() as u64, Relaxed);
        }
    }
}
pub fn sha256(b: &[u8]) -> String {
    let mut h = [0u8; 32];
    let r = unsafe { BCryptHash(BCRYPT_SHA256_ALG_HANDLE, ptr::null(), 0, b.as_ptr(), b.len() as u32, h.as_mut_ptr(), 32) };
    if r != 0 { return String::new(); }
    h.iter().map(|x| format!("{x:02x}")).collect()
}
/// Pobiera nową wersję i sprawdza, czy to dokładnie ten plik, który opisuje GitHub.
pub fn download(r: &Release, done: &AtomicU64, stop: &AtomicBool) -> Result<Vec<u8>, String> {
    let b = get(&r.url, r.size as usize, done, stop)?;
    if b.len() as u64 != r.size || sha256(&b) != r.sha || !b.starts_with(b"MZ") { return Err(tr!("Pobrany plik jest uszkodzony, więc go nie użyłem.").into()); }
    Ok(b)
}

fn beside(exe: &Path, end: &str) -> PathBuf { let mut n = exe.file_name().unwrap_or_default().to_owned(); n.push(end); exe.with_file_name(n) }
pub fn old_file(exe: &Path) -> PathBuf { beside(exe, ".stara") }
/// Podmienia plik programu. Działający plik można przemianować, więc stara wersja czeka obok, aż nowa się uruchomi.
pub fn swap(exe: &Path, bytes: &[u8]) -> Result<(), String> {
    let (new, old) = (beside(exe, ".nowa"), old_file(exe));
    let say = |e: std::io::Error| if e.kind() == std::io::ErrorKind::PermissionDenied { tr!("Brak prawa zapisu w folderze programu.").to_string() } else { tr!("Nie udało się zapisać nowej wersji: {1}", e) };
    let r = fs::write(&new, bytes).and_then(|_| fs::read(&new)).map_err(say).and_then(|b| if b == bytes { Ok(()) } else { Err(tr!("Nowa wersja zapisała się z błędem.").into()) })
        .and_then(|_| { if old.exists() { fs::remove_file(&old).map_err(|_| tr!("Poprzednia aktualizacja jeszcze się kończy. Zamknij inne okna programu.").to_string())?; } fs::rename(exe, &old).map_err(say) })
        .and_then(|_| fs::rename(&new, exe).map_err(|e| { let _ = fs::rename(&old, exe); say(e) }));
    if r.is_err() { let _ = fs::remove_file(&new); }
    r
}
/// Powrót do starej wersji, gdy nowa się nie uruchomiła.
pub fn rollback(exe: &Path) -> Result<(), String> {
    let (bad, old) = (beside(exe, ".zla"), old_file(exe));
    if !old.exists() { return Err(tr!("Nie ma starej wersji.").into()); }
    fs::rename(exe, &bad).map_err(|e| e.to_string())?;
    if let Err(e) = fs::rename(&old, exe) { let _ = fs::rename(&bad, exe); return Err(e.to_string()); }
    let _ = fs::remove_file(&bad); Ok(())
}

/// Uruchamia nową wersję i czeka, aż jej okno zacznie działać.
pub fn start(exe: &Path, wait_ms: u32) -> Result<(), String> {
    use std::os::windows::io::AsRawHandle;
    use windows_sys::Win32::{Foundation::*, System::Threading::*};
    let name = format!("CleanZior-{}-{}", std::process::id(), crate::win::now());
    unsafe {
        let ev = CreateEventW(ptr::null(), 1, 0, wide(&name).as_ptr());
        if ev.is_null() { return Err(tr!("Nie udało się przygotować restartu.").into()); }
        let r = std::process::Command::new(exe).arg(format!("{AFTER}{name}")).spawn();
        let ok = match r {
            Ok(mut c) => {
                let w = WaitForMultipleObjects(2, [ev, c.as_raw_handle() as _].as_ptr(), 0, wait_ms);
                if w != WAIT_OBJECT_0 { let _ = c.kill(); let _ = c.wait(); }
                w == WAIT_OBJECT_0
            }
            Err(_) => false,
        };
        CloseHandle(ev);
        if ok { Ok(()) } else { Err(tr!("Nowa wersja się nie uruchomiła.").into()) }
    }
}
/// Nowa wersja zgłasza starej, że działa.
pub fn started(name: &str) {
    use windows_sys::Win32::{Foundation::*, System::Threading::*};
    unsafe { let e = OpenEventW(EVENT_MODIFY_STATE, 0, wide(name).as_ptr()); if !e.is_null() { SetEvent(e); CloseHandle(e); } }
}
/// Całość: podmiana, start nowej wersji, a w razie kłopotu powrót do starej.
pub fn install(exe: &Path, bytes: &[u8], wait_ms: u32) -> Result<(), String> {
    swap(exe, bytes)?;
    start(exe, wait_ms).map_err(|e| match rollback(exe) { Ok(()) => e, Err(r) => tr!("{1} Dotychczasowa wersja jest w pliku {2}: {3}", e, old_file(exe).display(), r) })
}
