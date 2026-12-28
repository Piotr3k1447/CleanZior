//! Usuwanie sprawdzamy wyłącznie w sztucznym profilu, nigdy na prawdziwych danych.
use cleaner_core::{engine::*, paths::AppPaths, win};
use std::{fs::{self, File, FileTimes, OpenOptions}, os::windows::fs::{FileTimesExt, OpenOptionsExt}, path::{Path, PathBuf}, sync::atomic::{AtomicU32, Ordering::Relaxed}, time::{Duration, SystemTime}};

struct T { root: PathBuf, eng: Engine }
impl Drop for T { fn drop(&mut self) { let _ = fs::remove_dir_all(&self.root); } }
static N: AtomicU32 = AtomicU32::new(0);

fn setup() -> T {
    let root = std::env::temp_dir().join(format!("cleaner-test-{}-{}", std::process::id(), N.fetch_add(1, Relaxed)));
    let u = root.join("u");
    fs::create_dir_all(&u).unwrap();
    let eng = Engine { paths: AppPaths::new(u.clone(), u.join("L"), u.join("R"), root.join("w"), root.join("pd"), root.join("sys"), false) };
    T { root, eng }
}
fn age(p: &Path) {
    let t = SystemTime::now() - Duration::from_secs(10 * 86400);
    let f = OpenOptions::new().write(true).custom_flags(0x0200_0000).open(p).unwrap(); // także foldery
    f.set_times(FileTimes::new().set_created(t).set_modified(t)).unwrap();
}
fn age_dirs(d: &Path) { for e in fs::read_dir(d).unwrap().flatten() { if e.path().is_dir() { age_dirs(&e.path()); } } age(d); }
impl T {
    fn mk(&self, rel: &str, old: bool) -> PathBuf {
        let f = self.root.join("u").join(rel);
        fs::create_dir_all(f.parent().unwrap()).unwrap();
        fs::write(&f, [0u8; 1000]).unwrap();
        if old { age(&f); }
        f
    }
    /// Bez blokady działających programów (Claude i Trae mogą być włączone); blokadę sprawdza osobny test.
    fn get(&self, prefix: &str) -> Item {
        let mut i = self.eng.analyze().into_iter().find(|i| i.name.starts_with(prefix)).unwrap_or_else(|| panic!("brak {prefix}"));
        i.procs.clear(); i
    }
    fn clean(&self, i: &Item) -> Counters { let c = Counters::default(); self.eng.clean(i, &c).unwrap(); c }
}
const TEMP: &str = "Pliki tymczasowe użytkownika";

#[test]
fn temp_usuwa_stare_zostawia_swieze_i_zajete() {
    let t = setup();
    let mut gone = vec![t.mk(r"L\Temp\old.tmp", true), t.mk(r"L\Temp\olddir\sub\a.bin", true)];
    let ro = t.mk(r"L\Temp\olddir\ro.bin", true);
    let mut perm = fs::metadata(&ro).unwrap().permissions(); perm.set_readonly(true); fs::set_permissions(&ro, perm).unwrap();
    gone.push(ro);
    for i in 0..300 { gone.push(t.mk(&format!(r"L\Temp\many\f{i}.tmp"), true)); }
    let long = format!(r"L\Temp\olddir\{}\{}\x.bin", "a".repeat(120), "b".repeat(120));
    let lp = PathBuf::from(format!(r"\\?\{}", t.root.join("u").join(&long).display()));
    fs::create_dir_all(lp.parent().unwrap()).unwrap(); fs::write(&lp, [0u8; 1000]).unwrap(); age(&lp); gone.push(lp);
    let stay = [t.mk(r"L\Temp\fresh.tmp", false), t.mk(r"L\Temp\mixed\old.bin", true), t.mk(r"L\Temp\mixed\deep\new.bin", false),
        t.mk(r"L\Temp\claude\s\1\plik.txt", true), t.mk(r"Documents\praca.docx", true)];
    let locked = t.mk(r"L\Temp\lockdir\locked.bin", true);
    for d in ["olddir", "many", "lockdir"] { age_dirs(&PathBuf::from(format!(r"\\?\{}", t.root.join(r"u\L\Temp").join(d).display()))); }

    let hold = OpenOptions::new().read(true).share_mode(0).open(&locked).unwrap();
    let it = t.get(TEMP);
    assert_eq!(it.size, 305_000);
    assert!(gone.iter().chain(&stay).all(|f| f.exists()), "analiza niczego nie usuwa");
    let c = t.clean(&it);
    drop(hold);
    assert_eq!((c.deleted.load(Relaxed), c.failed.load(Relaxed), c.freed.load(Relaxed)), (304, 1, 304_000));
    assert!(gone.iter().all(|f| !f.exists()));
    assert!(stay.iter().all(|f| f.exists()) && locked.exists());
}

#[test]
fn link_znika_ale_jego_cel_zostaje() {
    let t = setup();
    let doc = t.mk(r"Documents\praca.docx", true);
    let link = t.root.join(r"u\R\Trae\Cache\link");
    fs::create_dir_all(link.parent().unwrap()).unwrap();
    t.mk(r"R\Trae\Cache\c1", true);
    assert!(std::process::Command::new("cmd").args(["/c", "mklink", "/J"]).arg(&link).arg(t.root.join(r"u\Documents")).output().unwrap().status.success());
    assert!(link.join("praca.docx").exists());
    t.clean(&t.get("Trae"));
    assert!(fs::symlink_metadata(&link).is_err() && doc.exists());
    // cały folder celu jest linkiem: nie wchodzimy
    let d = t.root.join(r"u\R\Trae\Cache"); fs::remove_dir(&d).ok();
    assert!(std::process::Command::new("cmd").args(["/c", "mklink", "/J"]).arg(&d).arg(t.root.join(r"u\Documents")).output().unwrap().status.success());
    assert!(!t.eng.analyze().iter().any(|i| i.name.starts_with("Trae")) && doc.exists());
}

#[test]
fn dane_uzytkownika_w_narzedziach_ai_zostaja() {
    let t = setup();
    let gone = [t.mk(r"R\Trae\Cache\c1", true), t.mk(r"R\Trae\logs\l.log", true)];
    let vm = t.mk(r"L\Claude-Data\x\vm_bundles\a.bundle\rootfs.vhdx", true);
    let stay = [t.mk(r"R\Trae\User\settings.json", true), t.mk(r"R\Trae\ModularData\hist.db", true), t.mk(r".claude\projects\chat.jsonl", true),
        t.mk(r"L\Claude-Data\x\vm_bundles\a.bundle\sessiondata.vhdx", true), t.mk(r"L\Claude-Data\x\claude-code-sessions\s.json", true)];
    assert!(!t.get("Claude: maszyna").safe);
    t.clean(&t.get("Trae")); t.clean(&t.get("Claude: maszyna"));
    assert!(gone.iter().all(|f| !f.exists()) && !vm.exists() && stay.iter().all(|f| f.exists()));
}

#[test]
fn ollama_zostawia_wspolne_pliki() {
    let t = setup();
    let blob = |b: &str| t.root.join(r"u\.ollama\models\blobs").join(format!("sha256-{b}"));
    for b in ["a", "b", "s"] { t.mk(&format!(r".ollama\models\blobs\sha256-{b}"), true); }
    for b in ["a", "b"] {
        let m = t.mk(&format!(r".ollama\models\manifests\reg\library\m{b}\1"), true);
        fs::write(m, format!(r#"{{"config":{{"digest":"sha256:s"}},"layers":[{{"digest":"sha256:{b}"}}]}}"#)).unwrap();
    }
    let i = t.get("Model Ollama: ma"); assert!(!i.safe);
    t.clean(&i);
    assert!(!blob("a").exists() && blob("b").exists() && blob("s").exists());
}

#[test]
fn blokady_i_zatrzymanie() {
    let t = setup();
    let c1 = t.mk(r"R\Trae\Cache\c1", true);
    let keep = [t.mk(r"Documents\praca.docx", true), t.mk(r".claude\projects\chat.jsonl", true), t.mk(r"R\Trae\User\s.json", true)];
    let mut i = t.get("Trae");
    let me = std::env::current_exe().unwrap().file_stem().unwrap().to_string_lossy().to_lowercase();
    i.procs = vec![Box::leak(me.into_boxed_str())];
    assert!(t.eng.clean(&i, &Counters::default()).is_err() && c1.exists(), "działający program blokuje");
    i.procs.clear();
    let c = Counters::default(); c.stop.store(true, Relaxed); t.eng.clean(&i, &c).unwrap();
    assert!(c1.exists(), "zatrzymanie działa");
    // Celowo błędne cele: druga blokada musi je zatrzymać.
    let tg = |r: &str, contents| Target { path: t.root.join(r), contents, min_age: 0, exclude: vec![] };
    i.targets = vec![tg("u", false), tg(r"u\Documents", false), tg(r"u\.claude", true), tg(r"u\R\Trae", false), tg(r"u\R\Trae", true), tg("", false)];
    t.clean(&i);
    assert!(keep.iter().all(|f| f.exists()));
    let _ = (win::now(), File::open(&keep[0]).unwrap());
}
