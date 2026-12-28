use cleaner_core::startup::*;

#[test]
fn kodowanie_flag_startupapproved() {
    assert!(approval_state(None));
    assert!(approval_state(Some(&[])));
    for (byte, enabled) in [(0x02u8, true), (0x03, false), (0x06, true), (0x07, false), (0x01, false), (0x04, true)] {
        let mut b = vec![0u8; 12];
        b[0] = byte;
        assert_eq!(approval_state(Some(&b)), enabled, "bajt {byte:02x}");
    }
    let mut on = vec![0u8; 12];
    on[0] = 0x06;
    let off = approval_set(Some(&on), false, 12345).unwrap();
    assert_eq!(off.len(), 12);
    assert_eq!(off[0], 0x07);
    assert_eq!(u64::from_le_bytes(off[4..12].try_into().unwrap()), 12345);
    let back = approval_set(Some(&off), true, 999).unwrap();
    assert_eq!(back[0], 0x06);
    assert_eq!(&back[4..12], &[0u8; 8]);

    let off2 = approval_set(None, false, 77).unwrap();
    assert_eq!(off2[0], 0x03);
    assert_eq!(u64::from_le_bytes(off2[4..12].try_into().unwrap()), 77);
    assert_eq!(approval_set(None, true, 77), None);

    let mut old_sz = [0x03, 0, 0, 0, 1, 2, 3, 4, 0, 0, 0, 0];
    let fixed = approval_set(Some(&old_sz), true, 0).unwrap();
    assert_eq!(fixed[0], 0x02);
    assert_eq!(&fixed[4..12], &[0u8; 8]);
    let mut odd_one = vec![0u8; 12];
    odd_one[0] = 0x01;
    assert_eq!(approval_set(Some(&odd_one), true, 0).unwrap()[0], 0x02, "styl 01 wraca jako standardowe 02");
    old_sz[0] = 0x02;
    assert!(approval_state(Some(&old_sz)));

    assert_eq!(approval_set(Some(&[0x03, 0x01]), true, 0), Some(vec![0x02, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0]));
}

use std::collections::HashMap;

#[derive(Default)]
struct Fake {
    runs: HashMap<(Hive, String), Vec<(String, String)>>,
    approvals: HashMap<(Hive, String, String), Vec<u8>>,
    keys: HashMap<(Hive, String), Vec<String>>,
    dwords: HashMap<(Hive, String, String), u32>,
    qwords: HashMap<(Hive, String, String), u64>,
    folders: [Vec<String>; 2],
    tasks: Vec<TaskInfo>,
    filetime: i64,
    unix: u64,
}

impl Backend for Fake {
    fn run_values(&mut self, hive: Hive, key: &str) -> Vec<(String, String)> {
        self.runs.get(&(hive, key.into())).cloned().unwrap_or_default()
    }
    fn approval(&mut self, hive: Hive, key: &str, name: &str) -> Option<Vec<u8>> {
        self.approvals.get(&(hive, key.into(), name.into())).cloned()
    }
    fn write_approval(&mut self, hive: Hive, key: &str, name: &str, data: Option<&[u8]>) -> Result<(), String> {
        let k = (hive, key.into(), name.into());
        match data {
            Some(d) => { self.approvals.insert(k, d.to_vec()); }
            None => { self.approvals.remove(&k); }
        }
        Ok(())
    }
    fn subkeys(&mut self, hive: Hive, key: &str) -> Vec<String> {
        self.keys.get(&(hive, key.into())).cloned().unwrap_or_default()
    }
    fn dword(&mut self, hive: Hive, key: &str, name: &str) -> Option<u32> {
        self.dwords.get(&(hive, key.into(), name.into())).copied()
    }
    fn write_dword(&mut self, hive: Hive, key: &str, name: &str, value: u32) -> Result<(), String> {
        self.dwords.insert((hive, key.into(), name.into()), value);
        Ok(())
    }
    fn write_qword(&mut self, hive: Hive, key: &str, name: &str, value: u64) -> Result<(), String> {
        self.qwords.insert((hive, key.into(), name.into()), value);
        Ok(())
    }
    fn folder_files(&mut self, common: bool) -> Vec<String> {
        self.folders[usize::from(common)].clone()
    }
    fn tasks(&mut self) -> Vec<TaskInfo> {
        self.tasks.clone()
    }
    fn set_task(&mut self, path: &str, enabled: bool) -> Result<(), String> {
        let t = self.tasks.iter_mut().find(|t| t.path == path).ok_or("brak zadania")?;
        t.enabled = enabled;
        Ok(())
    }
    fn now_filetime(&mut self) -> i64 { self.filetime }
    fn now_unix(&mut self) -> u64 { self.unix }
}

fn run_fake() -> Fake {
    let mut f = Fake { filetime: 777, unix: 1_700_000_000, ..Default::default() };
    f.runs.insert((Hive::User, RUN_USER.into()), vec![("Discord".into(), r#""C:\Discord.exe" --start"#.into())]);
    f.runs.insert((Hive::Machine, RUN_MACHINE.into()), vec![("SecurityHealth".into(), r"%windir%\system32\SecurityHealthSystray.exe".into())]);
    f.runs.insert((Hive::Machine, RUN32_MACHINE.into()), vec![("Java".into(), r#""C:\Java\jusched.exe""#.into())]);
    f.folders[0] = vec!["OneDrive.lnk".into()];
    f.folders[1] = vec!["Wspólny.lnk".into()];
    f
}

#[test]
fn wylaczenie_i_wlaczenie_rejestru_zachowuje_wpis() {
    let mut f = run_fake();
    let e = list(&mut f).into_iter().find(|e| e.id == "run-hkcu:Discord").unwrap();
    assert!(e.enabled && !e.admin && e.name == "Discord");
    set_enabled(&mut f, "run-hkcu:Discord", false).unwrap();
    assert!(!list(&mut f).into_iter().find(|e| e.id == "run-hkcu:Discord").unwrap().enabled);
    assert_eq!(f.runs[&(Hive::User, RUN_USER.into())].len(), 1, "wpis Run zostaje w rejestrze");
    let data = f.approvals[&(Hive::User, format!("{STARTUP_APPROVED}\\Run"), "Discord".into())].clone();
    assert_eq!(data[0], 0x03);
    assert_eq!(u64::from_le_bytes(data[4..12].try_into().unwrap()), 777);
    set_enabled(&mut f, "run-hkcu:Discord", true).unwrap();
    assert!(list(&mut f).into_iter().find(|e| e.id == "run-hkcu:Discord").unwrap().enabled);
    assert_eq!(f.runs[&(Hive::User, RUN_USER.into())].len(), 1);
    for _ in 0..3 {
        set_enabled(&mut f, "run-hkcu:Discord", false).unwrap();
        assert!(!list(&mut f).into_iter().find(|e| e.id == "run-hkcu:Discord").unwrap().enabled);
        set_enabled(&mut f, "run-hkcu:Discord", true).unwrap();
        assert!(list(&mut f).into_iter().find(|e| e.id == "run-hkcu:Discord").unwrap().enabled);
    }
}

#[test]
fn systemowe_wpisy_i_foldery_wymagaja_admina_i_daja_sie_wlaczyc() {
    let mut f = run_fake();
    let e = list(&mut f).into_iter().find(|e| e.id == "run-hklm:SecurityHealth").unwrap();
    assert!(e.admin && e.enabled);
    let e = list(&mut f).into_iter().find(|e| e.id == "folder-user:OneDrive.lnk").unwrap();
    assert!(!e.admin && e.enabled);
    let e = list(&mut f).into_iter().find(|e| e.id == "folder-common:Wspólny.lnk").unwrap();
    assert!(e.admin && e.enabled);

    for id in ["run-hklm:SecurityHealth", "folder-common:Wspólny.lnk", "run32-hklm:Java"] {
        set_enabled(&mut f, id, false).unwrap();
        assert!(!list(&mut f).into_iter().find(|e| e.id == id).unwrap().enabled, "{id}");
        set_enabled(&mut f, id, true).unwrap();
        assert!(list(&mut f).into_iter().find(|e| e.id == id).unwrap().enabled, "{id}");
    }
    assert_eq!(f.folders[1], vec!["Wspólny.lnk".to_string()], "skrót zostaje na dysku");
    assert_eq!(f.runs[&(Hive::Machine, RUN_MACHINE.into())].len(), 1);
}

#[test]
fn nieznana_pozycja_daje_blad() {
    let mut f = run_fake();
    assert!(set_enabled(&mut f, "run-hkcu:NieMa", false).is_err());
}

#[test]
fn json_ma_pola_dla_ui() {
    let mut f = run_fake();
    let v = json(&mut f);
    assert_eq!(v["type"], "startup");
    let items = v["items"].as_array().unwrap();
    let e = items.iter().find(|i| i["id"] == "run-hkcu:Discord").unwrap();
    assert_eq!(e["name"], "Discord");
    assert_eq!(e["enabled"], true);
    assert_eq!(e["admin"], false);
}

const UWP_TEST_BASE: &str = r"Software\Classes\Local Settings\Software\Microsoft\Windows\CurrentVersion\AppModel\SystemAppData";

fn uwp_fake() -> Fake {
    let mut f = Fake { unix: 1_700_000_000, ..Default::default() };
    f.keys.insert((Hive::User, UWP_TEST_BASE.into()), vec!["SpotifyAB.SpotifyMusic_zpd".into(), "Policy.App_pol".into()]);
    let sf = format!("{UWP_TEST_BASE}\\SpotifyAB.SpotifyMusic_zpd");
    f.keys.insert((Hive::User, sf.clone()), vec!["Spotify".into(), "Schemat".into()]);
    f.dwords.insert((Hive::User, format!("{sf}\\Spotify"), "State".into()), 2);
    f.dwords.insert((Hive::User, format!("{sf}\\Schemat"), "Inne".into()), 1);
    let pf = format!("{UWP_TEST_BASE}\\Policy.App_pol");
    f.keys.insert((Hive::User, pf.clone()), vec!["T".into()]);
    f.dwords.insert((Hive::User, format!("{pf}\\T"), "State".into()), 3);
    f
}

#[test]
fn uwp_da_sie_wylaczyc_i_wlaczyc() {
    let mut f = uwp_fake();
    let l = list(&mut f);
    assert_eq!(l.len(), 2);
    let id = "uwp:SpotifyAB.SpotifyMusic_zpd|Spotify";
    let e = l.iter().find(|e| e.id == id).unwrap();
    assert!(e.enabled && !e.admin && !e.readonly);
    assert!(l.iter().all(|e| !e.id.contains("Schemat")));

    set_enabled(&mut f, id, false).unwrap();
    let key = format!("{UWP_TEST_BASE}\\SpotifyAB.SpotifyMusic_zpd\\Spotify");
    assert_eq!(f.dwords[&(Hive::User, key.clone(), "State".into())], 1);
    assert_eq!(f.qwords[&(Hive::User, key.clone(), "LastDisabledTime".into())], 1_700_000_000);
    assert!(!list(&mut f).into_iter().find(|e| e.id == id).unwrap().enabled);

    set_enabled(&mut f, id, true).unwrap();
    assert_eq!(f.dwords[&(Hive::User, key, "State".into())], 2);
    assert!(list(&mut f).into_iter().find(|e| e.id == id).unwrap().enabled);
}

#[test]
fn uwp_ustawione_przez_polityke_jest_tylko_do_odczytu() {
    let mut f = uwp_fake();
    let id = "uwp:Policy.App_pol|T";
    let e = list(&mut f).into_iter().find(|e| e.id == id).unwrap();
    assert!(e.readonly && !e.enabled && e.note.as_deref().unwrap().contains("zasady"));
    assert!(set_enabled(&mut f, id, true).is_err());
    assert_eq!(f.dwords[&(Hive::User, format!("{UWP_TEST_BASE}\\Policy.App_pol\\T"), "State".into())], 3);
}

#[test]
fn zadania_harmonogramu_daja_sie_wlaczac_i_filtruja_microsoft() {
    let mut f = Fake {
        tasks: vec![
            TaskInfo { name: "Steam".into(), path: r"\Steam".into(), action: r"C:\Steam\steam.exe -silent".into(), enabled: true },
            TaskInfo { name: "Foo".into(), path: r"\Microsoft\Windows\Foo".into(), action: "x".into(), enabled: true },
        ],
        ..Default::default()
    };
    let l = list(&mut f);
    assert_eq!(l.len(), 1);
    let e = &l[0];
    assert_eq!(e.id, r"task:\Steam");
    assert!(e.admin && e.enabled && e.name == "Steam");
    set_enabled(&mut f, r"task:\Steam", false).unwrap();
    assert!(!list(&mut f)[0].enabled);
    set_enabled(&mut f, r"task:\Steam", true).unwrap();
    assert!(list(&mut f)[0].enabled);
    assert!(candidate_task(r"\Steam"));
    assert!(candidate_task(r"\Folder\Zadanie"));
    assert!(!candidate_task(r"\Microsoft\Windows\Foo"));
    assert!(!candidate_task(r"\MICROSOFT\Windows\Foo"));
    assert!(!candidate_task(r"Steam"));
    assert!(!candidate_task(r"\"));
}

use std::process::Command;
use std::sync::atomic::{AtomicU32, Ordering};

static REG_N: AtomicU32 = AtomicU32::new(0);

struct RegTest { base: String }

fn reg_ok(a: &[&str]) -> bool {
    Command::new("reg.exe").args(a).output().map(|o| o.status.success()).unwrap_or(false)
}

fn reg_setup() -> RegTest {
    let id = format!("CleanerTest-Startup-{}-{}", std::process::id(), REG_N.fetch_add(1, Ordering::Relaxed));
    let base = format!(r"Software\{id}");
    assert!(reg_ok(&["add", &format!(r"HKCU\{base}"), "/f"]));
    RegTest { base }
}

impl Drop for RegTest {
    fn drop(&mut self) {
        reg_ok(&["delete", &format!(r"HKCU\{}", self.base), "/f"]);
    }
}

#[test]
fn prawdziwy_rejestr_roundtrip_bez_dotykania_autostartu() {
    let t = reg_setup();
    let mut r = Real::new();

    let run_key = format!(r"{}\Run", t.base);
    assert!(reg_ok(&["add", &format!(r"HKCU\{run_key}"), "/v", "Discord", "/t", "REG_SZ", "/d", "\"C:\\Discord.exe\"", "/f"]));
    let vals = r.run_values(Hive::User, &run_key);
    assert_eq!(vals, vec![("Discord".to_string(), "\"C:\\Discord.exe\"".to_string())]);

    let appr = format!(r"{}\StartupApproved\Run", t.base);
    assert_eq!(r.approval(Hive::User, &appr, "Discord"), None, "brak flagi = włączone");
    let off = approval_set(None, false, r.now_filetime()).unwrap();
    r.write_approval(Hive::User, &appr, "Discord", Some(&off)).unwrap();
    let got = r.approval(Hive::User, &appr, "Discord").unwrap();
    assert!(!approval_state(Some(&got)));
    let on = approval_set(Some(&got), true, r.now_filetime()).unwrap();
    r.write_approval(Hive::User, &appr, "Discord", Some(&on)).unwrap();
    let got = r.approval(Hive::User, &appr, "Discord").unwrap();
    assert!(approval_state(Some(&got)), "po włączeniu flaga znów oznacza włączone");
    r.write_approval(Hive::User, &appr, "Discord", None).unwrap();
    assert_eq!(r.approval(Hive::User, &appr, "Discord"), None);

    let key = format!(r"{}\Uwp", t.base);
    assert!(reg_ok(&["add", &format!(r"HKCU\{key}"), "/f"]));
    r.write_dword(Hive::User, &key, "State", 1).unwrap();
    assert_eq!(r.dword(Hive::User, &key, "State"), Some(1));
    r.write_qword(Hive::User, &key, "LastDisabledTime", 123).unwrap();
    r.write_dword(Hive::User, &key, "State", 2).unwrap();
    assert_eq!(r.dword(Hive::User, &key, "State"), Some(2));
    assert!(r.write_dword(Hive::User, &format!(r"{}\Brak", t.base), "State", 1).is_err(), "nie tworzymy nieistniejących kluczy");
}

/// Ikona bierze się z pliku programu, a ścieżki sieciowej w ogóle nie dotykamy.
#[test]
fn program_z_polecenia() {
    let p = cleaner_core::startup::program;
    assert_eq!(p(r#""C:\A b\x.exe" --cicho"#).as_deref(), Some(r"C:\A b\x.exe"));
    assert_eq!(p(r"C:\Program Files\X\x.EXE /s").as_deref(), Some(r"C:\Program Files\X\x.EXE"));
    assert_eq!(p(r"%SystemRoot%\y.exe"), Some(format!(r"{}\y.exe", std::env::var("SystemRoot").unwrap())));
    for zle in [r"\\serwer\x\y.exe", r#""\\serwer\x.exe""#, "y.exe", "", "%BRAK_TAKIEJ%\\y.exe"] { assert_eq!(p(zle), None, "{zle}"); }
}
