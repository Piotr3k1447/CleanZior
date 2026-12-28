//! Instalacja do sztucznych folderów i sztucznego klucza pod HKCU\Software\CleanerTest-*.
use cleaner_core::install::*;
use std::{fs, process::Command};
struct T { p: Place, base: std::path::PathBuf }
impl Drop for T { fn drop(&mut self) { let _ = Command::new("reg").args(["delete", &format!(r"HKCU\{}", self.p.key), "/f"]).output(); let _ = fs::remove_dir_all(&self.base); } }
fn setup(n: &str) -> T {
    let id = format!("CleanerTest-inst-{}-{n}", std::process::id()); let base = std::env::temp_dir().join(&id);
    for d in ["menu", "pulpit", r"dane\WebView2", r"dane\Kopie rejestru"] { fs::create_dir_all(base.join(d)).unwrap(); }
    T { p: Place { dir: base.join("Program i ąę").join("CleanZior"), programs: base.join("menu"), desktop: base.join("pulpit"), key: format!(r"Software\{id}"), data: base.join("dane") }, base }
}
fn key(t: &T) -> String { String::from_utf8_lossy(&Command::new("reg").args(["query", &format!(r"HKCU\{}", t.p.key)]).output().unwrap().stdout).into_owned() }

#[test]
fn instaluje_aktualizuje_i_odinstalowuje_bez_sladow() {
    let t = setup("a"); let (menu, desk) = (t.p.programs.join("CleanZior.lnk"), t.p.desktop.join("CleanZior.lnk"));
    t.p.install(b"stary", false).unwrap();
    assert!(menu.exists() && !desk.exists() && shortcut_target(&menu).unwrap() == t.p.exe());
    t.p.install(b"nowy", true).unwrap();
    assert!(fs::read(t.p.exe()).unwrap() == b"nowy" && desk.exists() && fs::read_dir(&t.p.dir).unwrap().count() == 1);
    let k = key(&t); assert!(k.contains("DisplayName") && k.contains("--odinstaluj --cicho") && k.contains("EstimatedSize"), "{k}");
    fs::write(t.p.data.join(r"Kopie rejestru\a.reg"), "x").unwrap();
    t.p.uninstall(true); t.p.remove_exe();
    for _ in 0..80 { if !t.p.dir.exists() { break; } std::thread::sleep(std::time::Duration::from_millis(100)); }
    assert!(!menu.exists() && !desk.exists() && key(&t).is_empty() && !t.p.dir.exists() && !t.p.data.join("WebView2").exists());
    assert!(t.p.data.join(r"Kopie rejestru\a.reg").exists(), "kopie rejestru zostają");
}

#[test]
fn zostawia_cudzy_skrot_i_nie_psuje_dzialajacego_programu() {
    let t = setup("b"); let o = setup("c");
    t.p.install(b"a", true).unwrap(); o.p.install(b"b", false).unwrap();
    fs::copy(o.p.programs.join("CleanZior.lnk"), t.p.desktop.join("CleanZior.lnk")).unwrap(); // skrót do innej kopii programu
    let ping = std::path::PathBuf::from(std::env::var_os("SystemRoot").unwrap()).join(r"System32\PING.EXE");
    fs::copy(ping, t.p.exe()).unwrap();
    let mut run = Command::new(t.p.exe()).args(["-n", "30", "127.0.0.1"]).stdout(std::process::Stdio::null()).spawn().unwrap();
    let r = t.p.install(b"nowy", false); run.kill().unwrap(); run.wait().unwrap();
    assert!(r.unwrap_err().contains("Zamknij") && fs::metadata(t.p.exe()).unwrap().len() > 100 && fs::read_dir(&t.p.dir).unwrap().count() == 1);
    t.p.uninstall(true);
    assert!(!t.p.programs.join("CleanZior.lnk").exists() && t.p.desktop.join("CleanZior.lnk").exists());
}
