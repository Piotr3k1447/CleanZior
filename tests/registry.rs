//! Rejestr sprawdzamy tylko na sztucznych kluczach pod HKCU\Software\CleanerTest-*.
use cleaner_core::registry::*;
use std::{path::PathBuf, process::Command, sync::atomic::{AtomicU32, Ordering::Relaxed}};
static N: AtomicU32 = AtomicU32::new(0);
struct T { base: String, dir: PathBuf, reg: Registry }
impl Drop for T { fn drop(&mut self) { reg(&["delete", &format!(r"HKCU\{}", self.base), "/f"]); let _ = std::fs::remove_dir_all(&self.dir); } }
fn reg(a: &[&str]) -> (bool, String) { let o = Command::new("reg.exe").args(a).output().unwrap(); (o.status.success(), String::from_utf8_lossy(&o.stdout).into_owned()) }
fn setup() -> T {
    let id = format!("CleanerTest-{}-{}", std::process::id(), N.fetch_add(1, Relaxed));
    let dir = std::env::temp_dir().join(&id); std::fs::create_dir_all(&dir).unwrap();
    let base = format!(r"Software\{id}"); T { reg: Registry::fake(&base), base, dir }
}
impl T {
    fn put(&self, key: &str, name: &str, val: &str) { self.typed(key, name, "REG_SZ", val) }
    fn typed(&self, key: &str, name: &str, ty: &str, val: &str) {
        let k = format!(r"HKCU\{}\{key}", self.base);
        let mut a = vec!["add", &k, "/t", ty, "/d", val, "/f"]; if name.is_empty() { a.push("/ve") } else { a.extend(["/v", name]) }
        assert!(reg(&a).0, "{k}");
    }
    fn dump(&self) -> String { reg(&["query", &format!(r"HKCU\{}", self.base), "/s"]).1 }
    fn has(&self, key: &str) -> bool { reg(&["query", &format!(r"HKCU\{}\{key}", self.base)]).0 }
}
const UN: &str = r"machine\SOFTWARE\WOW6432Node\Microsoft\Windows\CurrentVersion\Uninstall";

#[test]
fn znajduje_tylko_wpisy_usunietej_gry_i_da_sie_je_przywrocic() {
    let t = setup();
    let gra = t.dir.join("Gry").join("Diablo IV").to_string_lossy().into_owned(); // nie istnieje, czyli usunięta
    let inna = format!("{gra} Test"); // podobna nazwa, inny folder
    t.put(&format!(r"{UN}\Diablo"), "DisplayName", "Diablo IV"); t.put(&format!(r"{UN}\Diablo"), "InstallLocation", &gra); t.typed(&format!(r"{UN}\Diablo"), "EstimatedSize", "REG_DWORD", "1234");
    t.put(&format!(r"{UN}\Inna"), "InstallLocation", &inna);
    t.put(&format!(r"{UN}\Msi"), "InstallLocation", &gra); t.typed(&format!(r"{UN}\Msi"), "WindowsInstaller", "REG_DWORD", "1");
    let run = r"user\SOFTWARE\Microsoft\Windows\CurrentVersion\Run";
    t.put(run, "Diablo", &format!("\"{gra}\\d.exe\" /start")); t.put(run, "Inna", &format!("{inna}\\d.exe"));
    let mui = r"user\Software\Classes\Local Settings\Software\Microsoft\Windows\Shell\MuiCache";
    t.put(mui, &format!("{gra}\\d.exe.FriendlyAppName"), "Diablo"); t.put(mui, r"C:\Windows\explorer.exe.FriendlyAppName", "Eksplorator");
    let fw = r"machine\SYSTEM\CurrentControlSet\Services\SharedAccess\Parameters\FirewallPolicy\FirewallRules";
    t.put(fw, "{1}", &format!(r"v2.33|Action=Allow|App={gra}\d.exe|Name=Diablo|")); t.put(fw, "{2}", &format!(r"v2.33|App={inna}\d.exe|Name=Inna|"));
    t.put(r"machine\SOFTWARE\WOW6432Node\Blizzard\Diablo IV", "InstallPath", &gra); t.put(r"machine\SOFTWARE\WOW6432Node\Blizzard\Diablo IV\Opcje", "Jezyk", "pl");
    t.put(r"user\SOFTWARE\Launcher\Ustawienia", "Ostatnia", &gra); t.put(r"user\SOFTWARE\Launcher\Ustawienia", "Folder", r"C:\Program Files\Launcher"); // wspólny klucz: zostaje
    let gone = [gra.clone()];
    let before = t.dump();
    let f = t.reg.find(&gone);
    let mut got: Vec<&str> = f.iter().map(|l| l.label.as_str()).collect(); got.sort();
    assert_eq!(got, ["Blizzard\\Diablo IV", &format!("{gra}\\d.exe.FriendlyAppName"), "Diablo", "Diablo", "Diablo IV"]);
    assert!(f.iter().all(|l| l.size > 0) && t.dump() == before, "szukanie niczego nie zmienia");

    let pick: Vec<_> = f.iter().map(|l| (l.key.clone(), l.value.clone())).collect();
    let (file, ok, bad) = t.reg.remove(&gone, &pick, &t.dir.join("kopie"), "test").unwrap();
    assert!(ok.len() == 5 && bad.is_empty() && t.reg.find(&gone).is_empty());
    let after = t.dump();
    assert!(!t.has(&format!(r"{UN}\Diablo")) && t.has(&format!(r"{UN}\Inna")) && t.has(&format!(r"{UN}\Msi")) && t.has(r"user\SOFTWARE\Launcher\Ustawienia"));
    assert!(after.contains("explorer.exe.FriendlyAppName") && after.contains("Name=Inna") && !after.contains("Name=Diablo"));
    assert!(reg(&["import", &file.to_string_lossy()]).0);
    let sort = |s: &str| { let mut v: Vec<String> = s.lines().map(str::to_owned).collect(); v.sort(); v };
    assert_eq!(sort(&t.dump()), sort(&before), "kopia przywraca dokładnie to samo");
}

#[test]
fn przywrocone_pliki_i_brak_kopii_blokuja_usuwanie() {
    let t = setup();
    let gra = t.dir.join("Gra"); let g = [gra.to_string_lossy().into_owned()];
    t.put(&format!(r"{UN}\G"), "InstallLocation", &g[0]);
    let f = t.reg.find(&g); assert_eq!(f.len(), 1); let pick = [(f[0].key.clone(), None)];
    std::fs::write(t.dir.join("plik"), "x").unwrap();
    assert!(t.reg.remove(&g, &pick, &t.dir.join("plik"), "t").is_err() && t.has(&format!(r"{UN}\G")), "bez kopii nic nie znika");
    std::fs::create_dir(&gra).unwrap(); // jak po przywróceniu z Kosza
    assert!(t.reg.find(&g).is_empty() && t.reg.remove(&g, &pick, &t.dir, "t").is_err() && t.has(&format!(r"{UN}\G")));
    assert!(t.reg.find(&["C:\\".into(), "".into(), "Gra".into()]).is_empty());
}

#[test]
fn dopasowanie_sciezek() {
    let d = [r"D:\Gry\Gra".to_string()]; let p = |s: &str| points_to(s, &d);
    assert!(p(r"d:\gry\gra") && p(r#""D:\Gry\Gra\a.exe" -x"#) && p(r"D:/Gry/Gra/a.exe") && p(r"App=D:\Gry\Gra\a.exe") && p(r"D:\Gry\Gra\a.exe,0"));
    assert!(!p(r"D:\Gry\Gra 2\a.exe") && !p(r"D:\Gry") && !p(r"E:\x\D:\Gry\Gra") && !p(r"D:\Gry\Granica"));
}
