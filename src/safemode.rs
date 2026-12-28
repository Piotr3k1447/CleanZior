//! Jednorazowy start Windows w trybie awaryjnym.
//!
//! Nie zmieniamy zwykłego wpisu startowego. Powstaje jego kopia z trybem awaryjnym, a `bootsequence` wskazuje ją
//! tylko na najbliższy start. Każdy następny wraca do normalnego Windows, nawet gdy Cleaner się nie otworzy.
use crate::tr;
use crate::win;
use std::{os::windows::process::CommandExt, path::PathBuf, process::Command};

pub const ARG: &str = "--tryb-awaryjny";
const KEY: &str = r"SOFTWARE\Cleaner";
const ENTRY: &str = "SafeBootEntry";
const RUNONCE: &str = r"SOFTWARE\Microsoft\Windows\CurrentVersion\RunOnce";
/// Gwiazdka: Windows wykonuje taki wpis RunOnce także w trybie awaryjnym.
const RUNNAME: &str = "*Cleaner";

/// Wszystko, co zmienia system. Osobno, żeby testy mogły sprawdzić kolejność i wycofywanie bez ruszania rozruchu.
pub trait System {
    fn bcd(&mut self, args: &[&str]) -> Result<String, String>;
    fn put(&mut self, key: &str, name: &str, value: &str) -> Result<(), String>;
    fn del(&mut self, key: &str, name: &str);
    fn get(&mut self, key: &str, name: &str) -> Option<String>;
    fn encrypted(&mut self) -> bool;
    fn restart(&mut self) -> Result<(), String>;
}

pub fn guid(s: &str) -> Option<String> {
    let b = s.as_bytes();
    (0..b.len().saturating_sub(37)).filter(|i| b[*i] == b'{' && b[i + 37] == b'}').map(|i| &b[i..i + 38])
        .find(|g| g[1..37].iter().enumerate().all(|(i, c)| if matches!(i, 8 | 13 | 18 | 23) { *c == b'-' } else { c.is_ascii_hexdigit() }))
        .map(|g| String::from_utf8_lossy(g).into_owned())
}

/// Przygotowuje jednorazowy start i uruchamia komputer ponownie. Przy każdym błędzie wycofuje zmiany.
pub fn enter(s: &mut dyn System, exe: &str) -> Result<(), String> {
    if s.encrypted() { return Err(tr!("Dysk C jest zaszyfrowany BitLockerem. Po takim restarcie Windows mógłby zażądać klucza odzyskiwania, więc niczego nie zmieniłem.").into()); }
    if !cleanup(s) { return Err(tr!("Nie udało się usunąć wcześniejszego wpisu trybu awaryjnego, więc niczego nowego nie dodałem.").into()); }
    let r = prepare(s, exe).and_then(|_| s.restart());
    if r.is_err() { cleanup(s); }
    r
}
fn prepare(s: &mut dyn System, exe: &str) -> Result<(), String> {
    let out = s.bcd(&["/copy", "{current}", "/d", &tr!("{1} (tryb awaryjny)", crate::NAME)])?;
    let id = guid(&out).ok_or(tr!("Nie rozpoznałem nowego wpisu startowego."))?;
    if let Err(e) = s.put(KEY, ENTRY, &id) { let _ = s.bcd(&["/delete", &id]); return Err(e); }
    s.bcd(&["/set", &id, "safeboot", "minimal"])?;
    s.bcd(&["/displayorder", &id, "/remove"])?; // bez dodatkowego menu przy starcie
    s.put(RUNONCE, RUNNAME, &format!(r#"cmd.exe /c start "" "{exe}" {ARG}"#))?;
    s.bcd(&["/bootsequence", &id])?; // tylko najbliższy start
    Ok(())
}
/// Usuwa nasz wpis startowy, jeśli jakiś został. False, gdy się nie udało.
pub fn cleanup(s: &mut dyn System) -> bool {
    let Some(id) = s.get(KEY, ENTRY) else { return true };
    s.del(RUNONCE, RUNNAME);
    if guid(&id).as_deref() != Some(id.as_str()) { s.del(KEY, ENTRY); return true; }
    let _ = s.bcd(&["/deletevalue", "{bootmgr}", "bootsequence"]);
    let ok = s.bcd(&["/delete", &id]).is_ok() || s.bcd(&["/enum", &id]).is_err();
    if ok { s.del(KEY, ENTRY); }
    ok
}

pub struct Real;
fn system32(exe: &str) -> PathBuf { PathBuf::from(std::env::var_os("SystemRoot").unwrap_or_else(|| r"C:\Windows".into())).join("System32").join(exe) }
fn run(exe: &str, args: &[&str]) -> Result<String, String> {
    let o = Command::new(system32(exe)).args(args).creation_flags(0x0800_0000).output().map_err(|e| format!("{exe}: {e}"))?;
    if o.status.success() { Ok(String::from_utf8_lossy(&o.stdout).into_owned()) } else { Err(tr!("Windows odrzucił polecenie {1} {2} (kod {3}).", exe, args.join(" "), o.status.code().unwrap_or(-1))) }
}
impl System for Real {
    fn bcd(&mut self, a: &[&str]) -> Result<String, String> { run("bcdedit.exe", a) }
    fn put(&mut self, k: &str, n: &str, v: &str) -> Result<(), String> { if win::reg_set(k, n, v) { Ok(()) } else { Err(tr!("Nie udało się zapisać ustawień w rejestrze.").into()) } }
    fn del(&mut self, k: &str, n: &str) { win::reg_del(k, n) }
    fn get(&mut self, k: &str, n: &str) -> Option<String> { win::reg_get(k, n) }
    fn encrypted(&mut self) -> bool {
        // 1 włączony, 3 i 4 w trakcie zmiany, 6 zablokowany; 2 wyłączony, 5 wstrzymany
        let q = "(New-Object -ComObject Shell.Application).NameSpace($env:SystemDrive).Self.ExtendedProperty('System.Volume.BitLockerProtection')";
        matches!(run(r"WindowsPowerShell\v1.0\powershell.exe", &["-NoProfile", "-NonInteractive", "-Command", q]).as_deref().map(str::trim), Err(_) | Ok("1" | "3" | "4" | "6"))
    }
    // Bez wymuszania: programy z niezapisaną pracą mogą zatrzymać restart.
    fn restart(&mut self) -> Result<(), String> { run("shutdown.exe", &["/r", "/t", "0"]).map(|_| ()) }
}
