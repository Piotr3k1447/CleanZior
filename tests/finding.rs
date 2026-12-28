//! Wyszukiwanie dużych i zduplikowanych pozycji, wyłącznie na sztucznych plikach.
use cleaner_core::{engine::Counters, finder::*, paths::AppPaths};
use std::{fs::{self, FileTimes, OpenOptions}, os::windows::fs::FileTimesExt, path::PathBuf, sync::atomic::{AtomicU32, Ordering::Relaxed}, time::{Duration, SystemTime}};
static N: AtomicU32 = AtomicU32::new(0);
struct T(PathBuf, AppPaths);
impl Drop for T { fn drop(&mut self) { let _ = fs::remove_dir_all(&self.0); } }
fn setup() -> T {
    let r = std::env::temp_dir().join(format!("cleaner-find-{}-{}", std::process::id(), N.fetch_add(1, Relaxed)));
    fs::create_dir_all(&r).unwrap(); let u = r.join("u");
    let p = AppPaths::new(u.clone(), u.join("L"), u.join("R"), r.join("w"), r.join("pd"), r.join("sys"), false); T(r, p)
}
impl T {
    fn mk(&self, rel: &str, kb: usize, seed: u8, days: u64) -> String {
        let f = self.0.join(rel); fs::create_dir_all(f.parent().unwrap()).unwrap();
        fs::write(&f, (0..kb * 1024).map(|i| (i / 7) as u8 ^ seed).collect::<Vec<_>>()).unwrap();
        let t = SystemTime::now() - Duration::from_secs(days * 86400);
        OpenOptions::new().write(true).open(&f).unwrap().set_times(FileTimes::new().set_created(t).set_modified(t).set_accessed(t)).unwrap();
        f.to_string_lossy().into_owned()
    }
    fn finder(&self) -> Finder<'_> { Finder { paths: &self.1, limits: Limits { big_file: 500 << 10, big_dir: 500 << 10, dup_file: 100 << 10, dup_dir: 100 << 10 }, own_dir: String::new() } }
    fn find(&self) -> Found { self.finder().find(&[self.0.to_string_lossy().into_owned()], &Progress::default()) }
}
fn days(e: &Entry) -> i64 { (cleaner_core::win::now() - e.used) / 864_000_000_000 }

#[test]
fn duze_pliki_foldery_i_data_uzycia() {
    let t = setup();
    let old = t.mk(r"nagrania\stary.mkv", 600, 1, 400); t.mk(r"nagrania\nowy.mkv", 700, 2, 3);
    t.mk(r"zapisy\a\1.bin", 300, 3, 200); t.mk(r"zapisy\a\2.bin", 310, 4, 300);
    t.mk(r"u\L\x\ukryty.bin", 900, 5, 400); t.mk(r"gra\.git\obj.bin", 900, 6, 400);
    let f = t.find(); let g = |s: &str| f.entries.iter().find(|e| e.path.ends_with(s));
    assert_eq!(g("stary.mkv").map(days), Some(400)); assert_eq!(g(r"\nagrania").map(days), Some(3)); assert_eq!(g(r"\zapisy").map(days), Some(200));
    assert!(g(r"\u").is_none() && g("ukryty.bin").is_none() && g("obj.bin").is_none(), "dane programów i wnętrze repozytorium pominięte");
    assert_eq!(t.find().entries.iter().find(|e| e.path == old).map(days), Some(400), "analiza nie zmienia daty użycia");
}

#[test]
fn duplikaty_plikow_i_folderow() {
    let t = setup();
    let a = t.mk(r"a\film.avi", 200, 1, 10); let b = t.mk(r"b\kopia filmu.avi", 200, 1, 10);
    t.mk(r"c\inny.avi", 200, 9, 10); // ten sam rozmiar, inna treść
    for d in ["zdjecia", r"backup\zdjecia"] { t.mk(&format!(r"{d}\1.jpg"), 150, 20, 10); t.mk(&format!(r"{d}\sub\2.jpg"), 160, 21, 10); t.mk(&format!(r"{d}\opis.txt"), 1, 22, 10); }
    t.mk(r"p\x.dll", 200, 30, 10); t.mk(r"q\x.dll", 200, 30, 10); t.mk(r"q\inny.txt", 1, 31, 10);
    fs::hard_link(&a, t.0.join(r"a\twardy.avi")).unwrap();
    let f = t.find();
    assert_eq!(f.groups.len(), 2, "{:?}", f.groups.iter().map(|g| g.copies.iter().map(|c| c.path.clone()).collect::<Vec<_>>()).collect::<Vec<_>>());
    let file = f.groups.iter().find(|g| !g.dir).unwrap(); let dir = f.groups.iter().find(|g| g.dir).unwrap();
    assert_eq!(file.copies.len(), 2); assert!(file.copies.iter().any(|c| c.path == b));
    assert!(dir.copies.iter().all(|c| c.path.ends_with("zdjecia")));
}

fn go(t: &T, f: &Found, p: &[(String, bool)]) -> Vec<Result<(), String>> {
    let cs: Vec<_> = p.iter().map(|_| Counters::default()).collect(); t.finder().recycle(f, p, &cs, 0, |_| {})
}
#[test]
fn duplikat_nie_znika_bez_drugiej_kopii() {
    let t = setup();
    let a = t.mk(r"a\f.bin", 2000, 1, 10); let b = t.mk(r"b\g.bin", 2000, 1, 10); let f = t.find();
    let ex = |p: &str| fs::metadata(p).is_ok();
    assert!(go(&t, &f, &[(a.clone(), true), (b.clone(), true)]).iter().all(|r| r.is_err()) && ex(&a) && ex(&b), "obie kopie naraz");
    let dir_b = t.0.join("b").to_string_lossy().into_owned();
    let cs = [Counters::default(), Counters::default()]; cs[1].stop.store(true, Relaxed); // sam folder zostaje, sprawdzamy tylko odmowę
    assert!(t.finder().recycle(&f, &[(a.clone(), true), (dir_b, false)], &cs, 0, |_| {})[0].is_err() && ex(&a), "druga kopia w zaznaczonym folderze");
    // różnica w miejscu, którego próbki nie widzą
    let mut d = fs::read(&b).unwrap(); d[300_000] ^= 1;
    let (m, c, ac) = { let m = fs::metadata(&b).unwrap(); (m.modified().unwrap(), m.created().unwrap(), m.accessed().unwrap()) };
    fs::write(&b, d).unwrap(); OpenOptions::new().write(true).open(&b).unwrap().set_times(FileTimes::new().set_modified(m).set_created(c).set_accessed(ac)).unwrap();
    let f2 = t.find(); assert_eq!(f2.groups.iter().filter(|g| !g.dir).count() + f2.groups.iter().filter(|g| g.dir).count(), 1);
    let r = go(&t, &f2, &[(a.clone(), true)]); assert!(r[0].is_err() && ex(&a), "pełne porównanie wykrywa różnicę: {r:?}");
    assert!(go(&t, &f2, &[(t.0.join("obcy").to_string_lossy().into_owned(), false)])[0].is_err());
}
#[test]
fn zmienione_od_analizy_zostaje_a_kopia_trafia_do_kosza() {
    let t = setup();
    let a = t.mk(r"a\cleaner-test.bin", 120, 1, 10); let b = t.mk(r"b\cleaner-test-kopia.bin", 120, 1, 10); let big = t.mk("duzy.bin", 600, 3, 100);
    let f = t.find();
    fs::write(&big, vec![1u8; 600 * 1024]).unwrap();
    let r = go(&t, &f, &[(big.clone(), false), (b.clone(), true)]);
    assert!(r[0].is_err() && fs::metadata(&big).is_ok()); assert!(r[1].is_ok(), "{r:?}");
    assert!(fs::metadata(&b).is_err() && fs::metadata(&a).is_ok());
}

#[test]
fn gra_jest_jedna_pozycja() {
    let t = setup();
    // jak Diablo IV: duże dane nieruszane, mały plik programu ruszony niedawno
    t.mk(r"Gry\Diablo\Data\a.bin", 700, 1, 300); t.mk(r"Gry\Diablo\Diablo.exe", 5, 2, 2);
    // jak Far Cry 6: program dopiero w podfolderze bin, folder leży w ogólnym katalogu
    t.mk(r"Obrazy\FarCry\data_final\x.dat", 800, 3, 140); t.mk(r"Obrazy\FarCry\_hd\y.dat", 600, 4, 140); t.mk(r"Obrazy\FarCry\bin\fc.exe", 5, 5, 1);
    // nieznany z nazwy zbiór dwóch programów, plik luzem i gra, w którą ktoś właśnie gra
    t.mk(r"zbior\A\a.exe", 600, 6, 200); t.mk(r"zbior\B\b.exe", 610, 7, 200); let iso = t.mk(r"Gry\luzem.iso", 900, 8, 200);
    t.mk(r"Gry\Nowa\Data\n.bin", 700, 9, 1); t.mk(r"Gry\Nowa\n.exe", 5, 10, 400);
    // opakowanie z jedną grą w środku oraz muzyka z przypadkowym programem
    t.mk(r"Gry\Pack\Gra\g.exe", 700, 11, 200); t.mk(r"utwory\album\1.flac", 700, 12, 200); t.mk(r"utwory\odtwarzacz\p.exe", 5, 13, 200);
    // te same pliki w dwóch grach nie są duplikatami do usunięcia
    t.mk(r"Gry\G1\s.vdf", 300, 14, 200); t.mk(r"Gry\G1\g.exe", 5, 15, 200); t.mk(r"Gry\G2\s.vdf", 300, 14, 200); t.mk(r"Gry\G2\g.exe", 5, 16, 200);
    let f = t.find();
    let root = format!("{}\\", t.0.display());
    let mut got: Vec<(String, bool)> = f.entries.iter().map(|e| (e.path.replace(&root, ""), e.unit)).collect(); got.sort();
    let want = [(r"Gry\Diablo", true), (r"Gry\Nowa", true), (r"Gry\Pack", true), (r"Gry\luzem.iso", false), (r"Obrazy\FarCry", true), (r"utwory\album", false), (r"utwory\album\1.flac", false), (r"zbior\A", true), (r"zbior\B", true)];
    assert_eq!(got, want.map(|(a, b)| (a.to_string(), b)));
    let g = |s: &str| f.entries.iter().find(|e| e.path.ends_with(s)).unwrap();
    let ago = |n: i64| (cleaner_core::win::now() - n) / 864_000_000_000;
    assert_eq!((g("Diablo").size, ago(g("Diablo").used), ago(g("Diablo").bulk)), (705 << 10, 2, 300));
    assert!(ago(g("FarCry").bulk) == 120 && ago(g("Nowa").bulk) <= 1 && ago(g("luzem.iso").used) == 200);
    assert!(f.groups.is_empty());
    assert!(go(&t, &f, &[(t.0.join(r"Gry\Diablo\Data").to_string_lossy().into_owned(), false)])[0].is_err(), "części gry nie da się usunąć osobno");
    assert!(std::path::Path::new(&iso).exists());
}
