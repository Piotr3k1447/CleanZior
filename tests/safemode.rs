//! Tryb awaryjny sprawdzamy na atrapie systemu. Test nie dotyka rozruchu ani rejestru.
use cleaner_core::safemode::*;
use std::collections::HashMap;
const ID: &str = "{1b2c3d4e-0000-11ee-9abc-0123456789ab}";
#[derive(Default)]
struct Fake { log: Vec<String>, reg: HashMap<String, String>, entry: bool, once: bool, fail: &'static str, bitlocker: bool }
impl System for Fake {
    fn bcd(&mut self, a: &[&str]) -> Result<String, String> {
        let c = a.join(" "); self.log.push(c.clone());
        if !self.fail.is_empty() && c.starts_with(self.fail) { return Err("błąd".into()); }
        match a[0] {
            "/copy" => { self.entry = true; return Ok(format!("Pomyślnie skopiowano wpis do {ID}.")); }
            "/delete" => { if !self.entry { return Err("brak".into()); } self.entry = false; }
            "/enum" if !self.entry => return Err("brak".into()),
            "/bootsequence" => self.once = true,
            "/deletevalue" => self.once = false,
            _ => {}
        }
        Ok(String::new())
    }
    fn put(&mut self, k: &str, n: &str, v: &str) -> Result<(), String> { if self.fail == "put" { return Err("błąd".into()); } self.reg.insert(format!("{k}\\{n}"), v.into()); Ok(()) }
    fn del(&mut self, k: &str, n: &str) { self.reg.remove(&format!("{k}\\{n}")); }
    fn get(&mut self, k: &str, n: &str) -> Option<String> { self.reg.get(&format!("{k}\\{n}")).cloned() }
    fn encrypted(&mut self) -> bool { self.bitlocker }
    fn restart(&mut self) -> Result<(), String> { self.log.push("RESTART".into()); if self.fail == "RESTART" { Err("błąd".into()) } else { Ok(()) } }
}
#[test]
fn tylko_najblizszy_start_jest_awaryjny() {
    let mut f = Fake::default(); enter(&mut f, r"C:\CleanZior.exe").unwrap();
    assert_eq!(f.log, [r"/copy {current} /d CleanZior (tryb awaryjny)".to_string(), format!("/set {ID} safeboot minimal"), format!("/displayorder {ID} /remove"), format!("/bootsequence {ID}"), "RESTART".into()]);
    assert!(!f.log.iter().any(|l| l.contains("/set {current}") || l.contains("/default")), "zwykły wpis startowy bez zmian");
    assert!(f.reg.iter().any(|(k, v)| k.ends_with(r"RunOnce\*Cleaner") && v.contains(r#""C:\CleanZior.exe" --tryb-awaryjny"#)));
    assert!(cleanup(&mut f) && !f.entry && !f.once && f.reg.is_empty());
}
#[test]
fn kazdy_blad_wycofuje_zmiany() {
    for fail in ["/copy", "put", "/set", "/displayorder", "/bootsequence", "RESTART"] {
        let mut f = Fake { fail, ..Default::default() };
        assert!(enter(&mut f, "x").is_err() && !f.entry && !f.once && f.reg.is_empty(), "{fail}: {:?}", f.log);
        assert_eq!(f.log.contains(&"RESTART".to_string()), fail == "RESTART");
    }
}
#[test]
fn bitlocker_blokuje_i_niczego_nie_zmienia() {
    let mut f = Fake { bitlocker: true, ..Default::default() };
    assert!(enter(&mut f, "x").is_err() && f.log.is_empty() && f.reg.is_empty());
    assert_eq!(guid("nic {current} {zz}"), None); assert_eq!(guid(&format!("a {ID}.")).as_deref(), Some(ID));
}
