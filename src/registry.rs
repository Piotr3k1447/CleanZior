//! Wpisy rejestru, które zostały po usuniętych plikach i folderach.
//!
//! To nie jest ogólny czyściciel rejestru. Szukamy tylko w znanych miejscach i tylko wpisów, które wskazują
//! na usuniętą ścieżkę. Przed usunięciem powstaje plik .reg, którym można wszystko przywrócić.
use crate::tr;
use crate::win::{stat, long, wide};
use std::{fs, path::{Path, PathBuf}, ptr};
use windows_sys::Win32::{Foundation::ERROR_SUCCESS, System::Registry::*};

/// Gałąź rejestru. W testach obie prowadzą do sztucznych kluczy.
#[derive(Clone)]
pub struct Hive { pub root: HKEY, pub prefix: String, pub name: &'static str, pub admin: bool }
unsafe impl Send for Hive {}
unsafe impl Sync for Hive {}
pub struct Registry { pub user: Hive, pub machine: Hive }

#[derive(Clone, Debug, PartialEq)]
pub struct Leftover {
    /// Pełna nazwa klucza, np. HKEY_CURRENT_USER\Software\...
    pub key: String,
    /// None: cały klucz. Some: tylko ta wartość.
    pub value: Option<String>,
    pub what: String, pub label: String, pub size: u64, pub admin: bool,
}

struct Key(HKEY);
impl Drop for Key { fn drop(&mut self) { unsafe { RegCloseKey(self.0); } } }
struct Val { name: String, kind: u32, data: Vec<u8> }
impl Val {
    fn text(&self) -> Option<String> {
        if self.kind != REG_SZ && self.kind != REG_EXPAND_SZ { return None; }
        let w: Vec<u16> = self.data.chunks_exact(2).map(|b| u16::from_le_bytes([b[0], b[1]])).collect();
        Some(String::from_utf16_lossy(&w).trim_end_matches('\0').to_string())
    }
    fn size(&self) -> u64 { (self.name.encode_utf16().count() * 2 + self.data.len()) as u64 }
}

fn join(a: &str, b: &str) -> String { if a.is_empty() { b.into() } else if b.is_empty() { a.into() } else { format!("{a}\\{b}") } }

impl Hive {
    fn open(&self, sub: &str) -> Option<Key> {
        let mut h = ptr::null_mut();
        let p = wide(&join(&self.prefix, sub));
        (unsafe { RegOpenKeyExW(self.root, p.as_ptr(), 0, KEY_READ, &mut h) } == ERROR_SUCCESS).then_some(Key(h))
    }
    fn keys(&self, sub: &str) -> Vec<String> {
        let (Some(k), mut out) = (self.open(sub), vec![]) else { return vec![] };
        let mut b = [0u16; 256];
        for i in 0.. {
            let mut n = 256;
            if unsafe { RegEnumKeyExW(k.0, i, b.as_mut_ptr(), &mut n, ptr::null(), ptr::null_mut(), ptr::null_mut(), ptr::null_mut()) } != ERROR_SUCCESS { break; }
            out.push(String::from_utf16_lossy(&b[..n as usize]));
        }
        out
    }
    /// None, gdy klucza nie da się odczytać w całości.
    fn values(&self, sub: &str) -> Option<Vec<Val>> {
        let k = self.open(sub)?;
        let (mut name, mut data, mut out) = (vec![0u16; 16384], vec![0u8; 65536], vec![]);
        let mut i = 0;
        loop {
            let (mut n, mut d, mut kind) = (name.len() as u32, data.len() as u32, 0);
            match unsafe { RegEnumValueW(k.0, i, name.as_mut_ptr(), &mut n, ptr::null(), &mut kind, data.as_mut_ptr(), &mut d) } {
                ERROR_SUCCESS => { out.push(Val { name: String::from_utf16_lossy(&name[..n as usize]), kind, data: data[..d as usize].to_vec() }); i += 1; }
                259 => return Some(out), // koniec listy
                234 => data.resize(data.len() * 4, 0), // za mały bufor
                _ => return None,
            }
        }
    }
    fn full(&self, sub: &str) -> String { join(self.name, &join(&self.prefix, sub)) }
    fn tree_size(&self, sub: &str) -> u64 {
        let own = sub.rsplit('\\').next().unwrap_or("").encode_utf16().count() as u64 * 2;
        own + self.values(sub).unwrap_or_default().iter().map(Val::size).sum::<u64>() + self.keys(sub).iter().map(|k| self.tree_size(&join(sub, k))).sum::<u64>()
    }
}

/// Czy tekst z rejestru wskazuje na którąś z usuniętych ścieżek (sam folder lub coś w środku).
pub fn points_to(text: &str, dead: &[String]) -> bool {
    let t = text.replace('/', "\\").to_lowercase();
    dead.iter().any(|d| {
        let d = d.trim_end_matches('\\').to_lowercase();
        d.len() > 3 && t.match_indices(&d).any(|(i, _)| {
            (i == 0 || matches!(t.as_bytes()[i - 1], b'"' | b'=')) && matches!(t.as_bytes().get(i + d.len()), None | Some(b'\\' | b'"' | b'|' | b','))
        })
    })
}
fn is_path(t: &str) -> bool { let b = t.trim_start_matches('"').as_bytes(); b.len() > 2 && b[0].is_ascii_alphabetic() && b[1] == b':' && matches!(b[2], b'\\' | b'/') }

/// Gałęzie Windows, sterowników i wspólnych komponentów, w których nie szukamy.
const SKIP: &[&str] = &["microsoft", "classes", "policies", "wow6432node", "clients", "registeredapplications", "windows", "odbc", "intel", "amd", "ati", "ati technologies", "nvidia corporation", "khronos", "partner", "setup", "openssh", "dotnet", "cleaner"];
const CV: &str = r"SOFTWARE\Microsoft\Windows\CurrentVersion";
const CV32: &str = r"SOFTWARE\WOW6432Node\Microsoft\Windows\CurrentVersion";

impl Registry {
    pub fn real() -> Self {
        Self { user: Hive { root: HKEY_CURRENT_USER, prefix: String::new(), name: "HKEY_CURRENT_USER", admin: false },
            machine: Hive { root: HKEY_LOCAL_MACHINE, prefix: String::new(), name: "HKEY_LOCAL_MACHINE", admin: true } }
    }
    /// Sztuczne gałęzie dla testów.
    pub fn fake(base: &str) -> Self {
        let h = |s: &str| Hive { root: HKEY_CURRENT_USER, prefix: format!("{base}\\{s}"), name: "HKEY_CURRENT_USER", admin: false };
        Self { user: h("user"), machine: h("machine") }
    }

    /// Tylko odczyt. Ścieżki, które znów istnieją (np. przywrócone z Kosza), są pomijane.
    pub fn find(&self, gone: &[String]) -> Vec<Leftover> {
        let dead: Vec<String> = gone.iter().filter(|p| is_path(p) && stat(&long(Path::new(p))).is_none()).cloned().collect();
        let mut out: Vec<Leftover> = vec![];
        if dead.is_empty() { return out; }
        let hit = |t: &str| points_to(t, &dead);
        let (u, m) = (&self.user, &self.machine);
        let key = |out: &mut Vec<Leftover>, h: &Hive, sub: &str, what: String, label: String| out.push(Leftover { key: h.full(sub), value: None, what, label, size: h.tree_size(sub), admin: h.admin });
        let val = |out: &mut Vec<Leftover>, h: &Hive, sub: &str, what: String, v: &Val, label: String| out.push(Leftover { key: h.full(sub), value: Some(v.name.clone()), what, label, size: v.size(), admin: h.admin });

        for h in [u, m] { for cv in [CV, CV32] {
            let base = join(cv, "Uninstall");
            for k in h.keys(&base) {
                let sub = join(&base, &k);
                let vs = h.values(&sub).unwrap_or_default();
                let get = |n: &str| vs.iter().find(|v| v.name.eq_ignore_ascii_case(n)).and_then(Val::text).unwrap_or_default();
                // Pakiety MSI mają powiązane wpisy w bazie Instalatora Windows, więc ich nie ruszamy.
                if vs.iter().any(|v| v.name.eq_ignore_ascii_case("WindowsInstaller") && v.data.first() == Some(&1)) { continue; }
                let place = get("InstallLocation");
                if if place.trim().is_empty() { hit(&get("UninstallString")) || hit(&get("DisplayIcon")) } else { hit(&place) } {
                    let n = get("DisplayName"); key(&mut out, h, &sub, tr!("Lista zainstalowanych programów"), if n.is_empty() { k } else { n });
                }
            }
            let base = join(cv, "App Paths");
            for k in h.keys(&base) {
                let sub = join(&base, &k);
                if h.values(&sub).unwrap_or_default().iter().any(|v| v.name.is_empty() && v.text().is_some_and(|t| hit(&t))) { key(&mut out, h, &sub, tr!("Skrót uruchamiania programu"), k); }
            }
            let sub = join(cv, "Run");
            for v in h.values(&sub).unwrap_or_default() { if v.text().is_some_and(|t| hit(&t)) { val(&mut out, h, &sub, tr!("Uruchamianie razem z Windows"), &v, v.name.clone()); } }
        } }
        // Wpisy, których nazwą jest ścieżka programu.
        for (h, sub, what) in [
            (u, r"Software\Classes\Local Settings\Software\Microsoft\Windows\Shell\MuiCache", tr!("Zapamiętana nazwa programu")),
            (u, r"Software\Microsoft\Windows NT\CurrentVersion\AppCompatFlags\Layers", tr!("Ustawienia zgodności")),
            (m, r"SOFTWARE\Microsoft\Windows NT\CurrentVersion\AppCompatFlags\Layers", tr!("Ustawienia zgodności")),
            (u, r"Software\Microsoft\Windows NT\CurrentVersion\AppCompatFlags\Compatibility Assistant\Store", tr!("Historia zgodności")),
            (u, r"Software\Microsoft\DirectX\UserGpuPreferences", tr!("Wybór karty graficznej")),
        ] { for v in h.values(sub).unwrap_or_default() { if hit(&v.name) { val(&mut out, h, sub, what.clone(), &v, v.name.clone()); } } }
        let sub = r"SYSTEM\CurrentControlSet\Services\SharedAccess\Parameters\FirewallPolicy\FirewallRules";
        for v in m.values(sub).unwrap_or_default() {
            let Some(t) = v.text() else { continue };
            if t.split('|').any(|p| p.to_lowercase().starts_with("app=") && hit(p)) {
                let n = t.split('|').find_map(|p| p.strip_prefix("Name=")).unwrap_or(&v.name).to_string();
                val(&mut out, m, sub, tr!("Reguła zapory"), &v, n);
            }
        }
        let base = r"System\GameConfigStore\Children";
        for k in u.keys(base) {
            let sub = join(base, &k);
            if let Some(t) = u.values(&sub).unwrap_or_default().iter().find(|v| v.name == "MatchedExeFullPath").and_then(Val::text) { if hit(&t) { key(&mut out, u, &sub, tr!("Pasek gier Windows"), t); } }
        }
        for h in [u, m] {
            let base = r"SOFTWARE\Classes\Applications";
            for k in h.keys(base) {
                let sub = join(base, &k);
                if h.values(&join(&sub, r"shell\open\command")).unwrap_or_default().iter().any(|v| v.name.is_empty() && v.text().is_some_and(|t| hit(&t))) { key(&mut out, h, &sub, tr!("Otwieranie plików w programie"), k); }
            }
        }
        // Klucze producentów: producent\program, w których każda ścieżka prowadzi do usuniętego miejsca.
        for (h, base) in [(u, "SOFTWARE"), (m, "SOFTWARE"), (m, r"SOFTWARE\WOW6432Node")] {
            for v in h.keys(base) {
                if SKIP.contains(&v.to_lowercase().as_str()) { continue; }
                for p in h.keys(&join(base, &v)) { vendor(h, &join(&join(base, &v), &p), 0, &dead, &mut out); }
            }
        }
        let mut seen = std::collections::HashSet::new();
        out.retain(|l| seen.insert((l.key.to_lowercase(), l.value.clone())));
        out
    }

    fn hive(&self, full: &str) -> Option<(&Hive, String)> {
        [&self.user, &self.machine].into_iter().find_map(|h| full.strip_prefix(&format!("{}\\", h.full(""))).map(|s| (h, s.to_string())))
    }

    /// Zapisuje kopię .reg, sprawdza ją i dopiero wtedy usuwa. Zwraca plik kopii i nieusunięte wpisy.
    pub fn remove(&self, gone: &[String], picked: &[(String, Option<String>)], backups: &Path, stamp: &str) -> Result<(PathBuf, Vec<Leftover>, Vec<Leftover>), String> {
        // Szukamy jeszcze raz: usuwamy tylko to, co nadal pasuje.
        let list: Vec<Leftover> = self.find(gone).into_iter().filter(|l| picked.iter().any(|(k, v)| *k == l.key && *v == l.value)).collect();
        if list.is_empty() { return Err(tr!("Te wpisy już nie istnieją albo pliki wróciły na miejsce.").into()); }
        let mut text = String::from("Windows Registry Editor Version 5.00\r\n");
        for l in &list {
            let (h, sub) = self.hive(&l.key).ok_or(tr!("Nieznana gałąź rejestru."))?;
            export(h, &sub, l.value.as_deref(), &mut text).ok_or(tr!("Nie udało się odczytać wszystkich wpisów do kopii, więc niczego nie usunąłem."))?;
        }
        let bytes: Vec<u8> = [0xFEFFu16].into_iter().chain(text.encode_utf16()).flat_map(u16::to_le_bytes).collect();
        let file = (0..100).map(|i| backups.join(if i == 0 { format!("Rejestr {stamp}.reg") } else { format!("Rejestr {stamp} ({i}).reg") })).find(|f| !f.exists()).ok_or(tr!("Nie udało się utworzyć kopii."))?;
        let saved = fs::create_dir_all(backups).and_then(|_| fs::write(&file, &bytes)).and_then(|_| fs::read(&file));
        if saved.ok().as_deref() != Some(&bytes[..]) { return Err(tr!("Nie udało się zapisać kopii rejestru, więc niczego nie usunąłem.").into()); }
        let (mut ok, mut bad) = (vec![], vec![]);
        for l in list {
            let (h, sub) = self.hive(&l.key).unwrap();
            let k = wide(&join(&h.prefix, &sub));
            let r = unsafe { match &l.value { None => RegDeleteTreeW(h.root, k.as_ptr()), Some(v) => RegDeleteKeyValueW(h.root, k.as_ptr(), wide(v).as_ptr()) } };
            if r == ERROR_SUCCESS { ok.push(l) } else { bad.push(l) }
        }
        Ok((file, ok, bad))
    }
}

fn vendor(h: &Hive, sub: &str, depth: u32, dead: &[String], out: &mut Vec<Leftover>) {
    let vs = h.values(sub).unwrap_or_default();
    if vs.iter().filter_map(Val::text).any(|t| is_path(&t) && points_to(&t, dead)) {
        if only_dead(h, sub, dead) { out.push(Leftover { key: h.full(sub), value: None, what: tr!("Ustawienia gry lub programu"), label: sub.rsplit('\\').take(2).collect::<Vec<_>>().into_iter().rev().collect::<Vec<_>>().join("\\"), size: h.tree_size(sub), admin: h.admin }); }
        return;
    }
    if depth < 3 { for k in h.keys(sub) { vendor(h, &join(sub, &k), depth + 1, dead, out); } }
}
/// Żadna ścieżka w kluczu nie prowadzi gdzie indziej, a cały klucz dał się odczytać.
fn only_dead(h: &Hive, sub: &str, dead: &[String]) -> bool {
    h.values(sub).is_some_and(|vs| vs.iter().filter_map(Val::text).all(|t| !is_path(&t) || points_to(&t, dead)))
        && h.keys(sub).iter().all(|k| only_dead(h, &join(sub, k), dead))
}

fn export(h: &Hive, sub: &str, only: Option<&str>, out: &mut String) -> Option<()> {
    let vs = h.values(sub)?;
    out.push_str(&format!("\r\n[{}]\r\n", h.full(sub)));
    let mut n = 0;
    for v in vs.iter().filter(|v| only.is_none_or(|o| o == v.name)) {
        if v.name.contains(['\r', '\n']) { return None; }
        let name = if v.name.is_empty() { "@".into() } else { format!("\"{}\"", v.name.replace('\\', "\\\\").replace('"', "\\\"")) };
        let hex: Vec<String> = v.data.iter().map(|b| format!("{b:02x}")).collect();
        out.push_str(&format!("{name}=hex({:x}):{}\r\n", v.kind, hex.join(",")));
        n += 1;
    }
    if only.is_some() { return (n == 1).then_some(()); }
    for k in h.keys(sub) { export(h, &join(sub, &k), None, out)?; }
    Some(())
}
