//! Pulpit sprawdzamy tylko na sztucznych folderach w %TEMP%.
use cleaner_core::desktop::*;
use std::{collections::{HashMap, HashSet}, fs, path::PathBuf, sync::atomic::{AtomicU32, Ordering::*}};
static N: AtomicU32 = AtomicU32::new(0);
struct T { base: PathBuf, d: Dirs, v: Fake }
impl Drop for T { fn drop(&mut self) { let _ = fs::remove_dir_all(&self.base); } }
fn setup() -> T {
    let base = std::env::temp_dir().join(format!("cleaner-pulpit-{}-{}", std::process::id(), N.fetch_add(1, Relaxed)));
    let d = Dirs { user: base.join("Desktop"), public: base.join("Wspolny"), store: base.join("Kopie") };
    for x in [&d.user, &d.public] { fs::create_dir_all(x).unwrap(); }
    let v = Fake::new(&d.user, &d.public); T { base, d, v }
}
impl T {
    fn put(&self, n: &str, text: &str) -> String { let p = self.d.user.join(n); fs::create_dir_all(p.parent().unwrap()).unwrap(); fs::write(&p, text).unwrap(); p.to_string_lossy().into_owned() }
    fn icons(&self) -> Vec<Icon> {
        // Treść sztucznego skrótu to jego cel.
        self.d.icons(self.v.list().unwrap(), |p| Some(Link { target: fs::read_to_string(p).unwrap(), ..Default::default() }), &HashSet::new(), &self.d.prefs())
    }
    fn plan(&self, rm: &[&String]) -> Plan { plan(&self.icons(), &self.d.prefs().modes, &rm.iter().map(|s| s.to_string()).collect(), &self.d.prefs().layout, &Fake::screen(), &self.d.folders()) }
    fn tree(&self) -> Vec<(String, String)> {
        fn go(p: &std::path::Path, o: &mut Vec<(String, String)>) { for e in fs::read_dir(p).unwrap().flatten() { let p = e.path(); if p.is_dir() { o.push((p.to_string_lossy().into(), "<dir>".into())); go(&p, o) } else { o.push((p.to_string_lossy().into(), fs::read_to_string(&p).unwrap())) } } }
        let mut o = vec![]; go(&self.d.user, &mut o); go(&self.d.public, &mut o); o.sort(); o
    }
    fn pos(&self) -> HashMap<String, (i32, i32)> { self.v.list().unwrap().into_iter().map(|r| (r.path, (r.x, r.y))).collect() }
}
fn mix(t: &T) {
    let exe = std::env::current_exe().unwrap();
    t.put("Steam.lnk", &exe.to_string_lossy()); t.put("Gothic.url", "steam://rungameid/1"); t.put("Zepsuty.lnk", r"C:\nie ma takiego folderu\x.exe");
    t.put("a.pdf", "a"); t.put("b.PDF", "b"); t.put("foto.png", "p"); t.put("x.zip", "z"); t.put("Discord Setup.exe", "i"); t.put("dziwny.xyz", "?");
    t.put(r"Projekt\kod.txt", "kod"); t.put(r"Dokumenty\a.pdf", "inny"); // folder już istnieje i ma plik o tej samej nazwie
    fs::write(t.d.public.join("Wspolny.lnk"), exe.to_string_lossy().as_bytes()).unwrap();
}

#[test]
fn rozpoznaje_kategorie() {
    let g = HashSet::from([r"e:\inne\gra.exe".to_string()]);
    let l = |t: &str, a: &str, about: &str| Link { target: t.into(), args: a.into(), about: about.into() };
    let c = |n: &str, x: Link| classify(&format!(r"C:\P\{n}.lnk"), n, false, Some(&x), &g);
    assert_eq!(c("Steam", l(r"D:\Gry\Steam\steam.exe", "", "")), "Launchery gier");
    assert_eq!(c("Coś", l(r"D:\Gry\Steam\steamapps\common\Cos\cos.exe", "", "")), "Gry");
    assert_eq!(c("Skrypt", l(r"C:\Windows\powershell.exe", r#"-File "G:\Gry\GTA\x.ps1""#, "")), "Gry");
    assert_eq!(c("Nieznana", l(r"E:\Inne\Gra.exe", "", "")), "Gry");
    assert_eq!(c("Discord", l(r"C:\U\Discord\Discord.exe", "", "")), "Komunikatory");
    assert_eq!(c("Password Safe", l(r"C:\P\pws.exe", "", "")), "Inne programy", "„word” tylko jako początek słowa");
    assert_eq!(c("Edytor", l(r"C:\P\e.exe", "", "Photo editor")), "Grafika i wideo");
    let f = |n: &str| classify(&format!(r"C:\P\{n}"), n, false, None, &g);
    assert_eq!([f("7z2605-x64.exe"), f("datagrip-2026.3.2.exe"), f("Tacho_3_42.exe"), f("Program.exe"), f("a.PDF"), f("a.rar"), f("a.mov"), f("a.so")], ["Instalatory", "Instalatory", "Instalatory", "Inne programy", "Dokumenty", "Archiwa", "Zdjęcia i filmy", "Inne pliki"]);
}

#[test]
fn porzadkuje_i_cofa_dokladnie() {
    let t = setup(); mix(&t); t.v.auto.store(true, SeqCst);
    let tree = t.tree(); t.pos();
    let ic = t.icons(); let bad: Vec<_> = ic.iter().filter(|i| i.broken).collect();
    assert!(bad.len() == 1 && bad[0].name == "Zepsuty"); let zep = bad[0].path.clone();
    assert!(ic.iter().any(|i| i.dup.as_deref() == Some("Wspolny") && i.name == "Steam") && ic.iter().find(|i| i.name == "Wspolny").unwrap().dup.is_none());
    let p = t.plan(&[&zep]);
    assert!(t.tree() == tree && !t.d.store.exists(), "podgląd niczego nie zmienia");
    let r = t.d.apply(&t.v, &p, "k1").unwrap();
    assert!(r.failed.is_empty() && r.moved == 7 && r.removed == 1 && r.placed == p.cells.len(), "{r:?}");
    let u = &t.d.user;
    assert!(!u.join("Zepsuty.lnk").exists() && t.d.store.join(r"k1\Usunięte z pulpitu\Zepsuty.lnk").exists());
    assert_eq!(fs::read_to_string(u.join(r"Dokumenty\a.pdf")).unwrap(), "inny", "nie nadpisuje"); assert_eq!(fs::read_to_string(u.join(r"Dokumenty\a (2).pdf")).unwrap(), "a");
    assert!(u.join(r"Archiwa\x.zip").exists() && u.join(r"Instalatory\Discord Setup.exe").exists() && u.join(r"Foldery do uporządkowania\Projekt\kod.txt").exists() && !u.join("Projekt").exists() && u.join("Gothic.url").exists());
    let now = t.pos(); assert!(p.cells.iter().all(|c| now[&c.path] == (c.x, c.y)) && now.len() == p.cells.len(), "pulpit jest taki jak podgląd");
    assert!(!t.v.auto.load(SeqCst));
    let r = t.d.undo(&t.v, "k1").unwrap(); assert!(r.failed.is_empty(), "{r:?}");
    assert!(t.tree() == tree && t.v.auto.load(SeqCst) && t.d.backups().is_empty() && !t.d.store.join("k1").exists());
    t.v.auto.store(false, SeqCst); let pos = t.pos(); t.d.apply(&t.v, &t.plan(&[]), "k2").unwrap(); t.d.undo(&t.v, "k2").unwrap();
    assert_eq!(t.pos(), pos, "ikony wracają na swoje miejsca");
}

#[test]
fn bez_kopii_nic_nie_rusza_i_radzi_sobie_z_przeszkodami() {
    let t = setup(); mix(&t); let (tree, p) = (t.tree(), t.plan(&[]));
    fs::write(&t.d.store, "plik w miejscu folderu kopii").unwrap();
    assert!(t.d.apply(&t.v, &p, "k").is_err() && t.tree() == tree, "bez kopii nic nie znika"); fs::remove_file(&t.d.store).unwrap();
    // Otwarty plik zostaje na pulpicie, reszta jest uporządkowana.
    use std::os::windows::fs::OpenOptionsExt;
    let open = fs::OpenOptions::new().read(true).share_mode(1).open(t.d.user.join("x.zip")).unwrap();
    let r = t.d.apply(&t.v, &p, "k").unwrap(); drop(open);
    assert!(r.failed.len() == 1 && r.failed[0].0 == "x.zip" && t.d.user.join("x.zip").exists() && !t.d.user.join("Archiwa").exists(), "{r:?}");
    // Na miejscu przeniesionego pliku pojawił się nowy: cofanie go nie nadpisze.
    t.put("b.PDF", "nowy");
    let r = t.d.undo(&t.v, "k").unwrap(); assert!(r.failed.len() == 1 && t.d.backups().len() == 1);
    assert!(fs::read_to_string(t.d.user.join("b.PDF")).unwrap() == "nowy" && fs::read_to_string(t.d.user.join(r"Dokumenty\b.PDF")).unwrap() == "b");
    // Program przerwany przed przenoszeniem: opis jest, a pliki stoją na miejscu.
    let t = setup(); let a = t.put("a.pdf", "a");
    t.d.apply(&t.v, &t.plan(&[]), "k").unwrap(); fs::rename(t.d.user.join(r"Dokumenty\a.pdf"), &a).unwrap();
    assert!(t.d.undo(&t.v, "k").unwrap().failed.is_empty() && fs::read_to_string(&a).unwrap() == "a" && t.d.backups().is_empty());
}

#[test]
fn przywraca_pojedyncza_rzecz_i_pamieta_poprawki() {
    let t = setup(); mix(&t); let zip = t.put("x.zip", "z"); let kat = t.put(r"Stary folder\w srodku.txt", "w"); let kat = PathBuf::from(kat).parent().unwrap().to_string_lossy().into_owned();
    t.d.apply(&t.v, &t.plan(&[&zip, &kat]), "k").unwrap(); assert!(!PathBuf::from(&kat).exists());
    t.d.restore(&t.v, "k", &kat).unwrap(); assert!(fs::read_to_string(PathBuf::from(&kat).join("w srodku.txt")).unwrap() == "w" && !PathBuf::from(&zip).exists());
    assert!(t.d.restore(&t.v, "k", &kat).is_err() && t.d.backups()[0].removed.len() == 1);
    let mut p = t.d.prefs(); p.cats.insert(kat.to_lowercase(), "Gry".into()); p.modes.insert("Archiwa".into(), false); t.d.save_prefs(&p);
    assert!(t.icons().iter().any(|i| i.path == kat && i.cat == "Gry") && !t.d.prefs().modes["Archiwa"]);
}

#[test]
fn uklad_nie_naklada_ikon() {
    let mk = |n: usize, cat: &str| -> Vec<Icon> { (0..n).map(|i| Icon { path: format!(r"C:\D\{cat}{i}"), name: format!("{i}"), x: 31, y: 2, cat: cat.into(), own: true, public: false, link: None, broken: false, dup: None, dir: false, hold: None, stay: None, last: None, uses: 0, rare: false }).collect() };
    let s = Fake::screen(); let desk = PathBuf::from(r"C:\D"); let modes = HashMap::new();
    for (a, b, c, over) in [(26, 7, 61, 0), (90, 90, 10, 0), (150, 50, 1, 11), (3, 1, 0, 0)] {
        let v = [mk(a, "Gry"), mk(b, "AI"), mk(c, "Foldery")].concat(); let p = plan(&v, &modes, &HashSet::new(), &Layout::default(), &s, &Folders::at(&desk, &Default::default()));
        assert_eq!(p.over, over);
        let u: HashSet<_> = p.cells.iter().map(|c| (c.x, c.y)).collect(); assert_eq!(u.len(), p.cells.len());
        assert!(p.cells.iter().all(|c| c.x >= 0 && c.x + s.icon <= s.ww && c.y >= 0 && c.y + s.icon <= s.wh && (c.x - 31) % 100 == 0));
    }
}

fn many(spec: &[(usize, &str, i32)]) -> Vec<Icon> {
    spec.iter().flat_map(|(n, cat, x)| (0..*n).map(move |i| Icon { path: format!(r"C:\D\{cat}{i}"), name: format!("{i:02}"), x: *x, y: 2, cat: cat.to_string(), own: true, public: false, link: None, broken: false, dup: None, dir: false, hold: None, stay: None, last: None, uses: 0, rare: false })).collect()
}
fn lay(v: &[Icon], l: &Layout) -> Plan {
    let s = Fake::screen(); let p = plan(v, &HashMap::new(), &HashSet::new(), l, &s, &Folders::at(std::path::Path::new(r"C:\D"), &Default::default()));
    let u: HashSet<_> = p.cells.iter().map(|c| (c.x, c.y)).collect();
    assert!(p.over == 0 && u.len() == v.len() && p.cells.iter().all(|c| c.x + 48 <= s.ww && c.y + 48 <= s.wh && c.col >= 0 && c.row >= 0), "nic się nie nakłada i nic nie znika"); p
}
fn cells(p: &Plan, cat: &str) -> Vec<(i32, i32)> { p.cells.iter().filter(|c| c.cat == cat).map(|c| (c.col, c.row)).collect() }

#[test]
fn szanuje_strone_i_wlasne_miejsca() {
    let v = many(&[(24, "Gry", 1726), (4, "AI", 26), (30, "Foldery", 26)]); let l = Layout::default(); let p = lay(&v, &l);
    assert!(cells(&p, "Gry").iter().all(|c| c.0 >= 16) && cells(&p, "AI").iter().all(|c| c.0 == 0), "gry zostają po prawej");
    // Przeciągnięta kategoria trafia dokładnie w wybrane miejsce i zachowuje kształt, a poza ekranem jest dosuwana do krawędzi.
    let mut l = Layout { first: Some("Gry".into()), ..Default::default() }; l.cats.insert("Gry".into(), Anchor { c: 5, r: 2, h: 6 });
    let g = cells(&lay(&v, &l), "Gry"); assert!(g[0] == (5, 2) && g[23] == (8, 7));
    l.cats.insert("Gry".into(), Anchor { c: 99, r: -4, h: 6 }); let g = cells(&lay(&v, &l), "Gry"); assert!(g[0] == (15, 0) && g[23] == (18, 5));
    // Dwie kategorie w jednym miejscu: ostatnio przesunięta wygrywa, druga stoi obok w całości.
    l.cats.insert("Gry".into(), Anchor { c: 5, r: 2, h: 6 }); l.cats.insert("AI".into(), Anchor { c: 5, r: 2, h: 4 }); l.first = Some("AI".into());
    let p = lay(&v, &l); let (g, a) = (cells(&p, "Gry"), cells(&p, "AI")); assert!(a[0] == (5, 2) && a[3] == (5, 5) && g[23].0 - g[0].0 == 3 && g[23].1 - g[0].1 == 5);
    // Pojedyncza ikona.
    l.icons.insert(r"c:\d\ai1".into(), (12, 9)); let p = lay(&v, &l); assert!(p.cells.iter().any(|c| c.path == r"C:\D\AI1" && (c.col, c.row) == (12, 9)));
    assert_eq!(Layout::read(&l.json()), Layout { first: None, ..l });
}

#[test]
fn losuje_rozne_uklady() {
    let v = many(&[(26, "Gry", 26), (7, "AI", 26), (3, "Biuro", 26), (61, "Foldery", 26)]); let base = lay(&v, &Layout::default()); let mut seen = HashSet::new();
    for seed in 1..60 {
        let l = random(&base.cells, &Fake::screen(), false, seed); let p = lay(&v, &l); seen.insert(format!("{:?}", cells(&p, "Gry")));
        // Kategorie są razem: każda ikona ma sąsiada ze swojej kategorii.
        for c in ["Gry", "AI", "Biuro", "Foldery"] { let k = cells(&p, c); assert!(k.iter().all(|a| k.iter().any(|b| (a.0 - b.0).abs() + (a.1 - b.1).abs() == 1)), "{seed} {c} {k:?}"); }
        let p = lay(&v, &random(&base.cells, &Fake::screen(), true, seed)); seen.insert(format!("{:?}", cells(&p, "AI")));
    }
    assert!(seen.len() > 100, "{}", seen.len());
    let full = many(&[(120, "Gry", 26), (70, "Foldery", 26)]); let b = lay(&full, &Layout::default()); for s in [false, true] { lay(&full, &random(&b.cells, &Fake::screen(), s, 7)); }
}

#[test]
fn serie_i_launchery_obok_siebie() {
    let names = ["Day of Defeat Source", "Gothic III", "Steam", "Worms Blast", "Gothic2.exe — skrót ", "Day of Defeat", "Battle.net", "Gothic 1 Remake", "Gothic", "Gothic 1 Classic", "Gothic 10"];
    let v: Vec<Icon> = names.iter().map(|n| Icon { path: format!(r"C:\D\{n}.lnk"), name: n.to_string(), x: 1726, y: 2, cat: if ["Steam", "Battle.net"].contains(n) { "Launchery gier" } else { "Gry" }.into(), own: true, public: false, link: None, broken: false, dup: None, dir: false, hold: None, stay: None, last: None, uses: 0, rare: false }).collect();
    let p = lay(&v, &Layout::default()); let g: Vec<&str> = p.cells.iter().map(|c| c.name.as_str()).collect();
    assert_eq!(g, ["Day of Defeat", "Day of Defeat Source", "Gothic", "Gothic 1 Classic", "Gothic 1 Remake", "Gothic2.exe — skrót ", "Gothic III", "Gothic 10", "Worms Blast", "Steam", "Battle.net"]);
    assert!(cells(&p, "Gry").iter().all(|c| c.0 == 18) && cells(&p, "Launchery gier") == [(17, 0), (17, 1)], "launchery stoją przy grach");
}

#[test]
fn foldery_trafiaja_do_jednego_a_uzywane_zostaja() {
    let t = setup();
    for f in [r"Zwykły\a.txt", r"Wersja-1.0.9\a.txt", r"Foldery do uporządkowania\Wersja-1.0.9\stary.txt", r"Gra\gra.exe", r"Gra 2\x.txt", r"Bot\bin\bot.exe", r"Repo\.git\HEAD", r"Dokumenty\d.txt"] { t.put(f, f); }
    let u = |n: &str| t.d.user.join(n).to_string_lossy().into_owned();
    let run = [u(r"Bot\bin\BOT.exe")]; let links = [("Moja gra".to_string(), Link { target: u(r"gra\gra.exe"), ..Default::default() })];
    assert_eq!(hold(&u("Bot"), &run, &links).unwrap(), "Działa z niego BOT.exe"); assert_eq!(hold(&u("Gra"), &run, &links).unwrap(), "Prowadzi do niego skrót „Moja gra”");
    assert!(hold(&u("Gra 2"), &run, &links).is_none() && hold(&u("Zwykły"), &run, &links).is_none() && hold(&u("Repo"), &run, &links).unwrap().contains("projekt"));
    let arg = [("Skrypt".to_string(), Link { target: "x.exe".into(), args: format!("-dir \"{}\"", u("Gra 2")), ..Default::default() })]; assert!(hold(&u("Gra 2"), &[], &arg).is_some() && hold(&u("Gra"), &[], &arg).is_none());
    let go = |t: &T| { let mut v = t.icons(); for i in v.iter_mut().filter(|i| i.dir) { i.hold = hold(&i.path, &run, &links); } plan(&v, &t.d.prefs().modes, &HashSet::new(), &Layout::default(), &Fake::screen(), &t.d.folders()) };
    let names = |p: &Plan| { let mut v: Vec<String> = p.moves.iter().map(|m| m.0.rsplit('\\').next().unwrap().to_string()).collect(); v.sort(); v };
    let p = go(&t); assert_eq!(names(&p), ["Gra 2", "Wersja-1.0.9", "Zwykły"]);
    let (tree, pos) = (t.tree(), t.pos()); let r = t.d.apply(&t.v, &p, "k").unwrap(); assert!(r.failed.is_empty() && r.moved == 3 && r.placed == p.cells.len());
    let d = t.d.user.join("Foldery do uporządkowania"); assert!(d.join(r"Wersja-1.0.9\stary.txt").exists() && d.join(r"Wersja-1.0.9 (2)\a.txt").exists() && d.join(r"Zwykły\a.txt").exists());
    assert!(t.d.undo(&t.v, "k").unwrap().failed.is_empty() && t.tree() == tree && t.pos() == pos, "foldery wracają na swoje miejsca");
    // Własny wybór jest ważniejszy i zostaje zapamiętany.
    let mut pr = t.d.prefs(); pr.stay.insert(u("Zwykły").to_lowercase(), true); pr.stay.insert(u("Repo").to_lowercase(), false); t.d.save_prefs(&pr); assert_eq!(names(&go(&t)), ["Gra 2", "Repo", "Wersja-1.0.9"]);
    // Zapis z 1.2.0 miał „Foldery” wyłączone bez pytania, a nowy zapis to wybór użytkownika.
    fs::write(t.d.store.join("kategorie.json"), r#"{"modes":{"Foldery":false,"Archiwa":false}}"#).unwrap(); let mut pr = t.d.prefs(); assert!(pr.modes["Foldery"] && !pr.modes["Archiwa"]);
    pr.modes.insert("Foldery".into(), false); t.d.save_prefs(&pr); assert!(!t.d.prefs().modes["Foldery"] && go(&t).moves.is_empty());
    // Folder z otwartym plikiem zostaje, a reszta jest przeniesiona.
    pr.modes.insert("Foldery".into(), true); t.d.save_prefs(&pr); use std::os::windows::fs::OpenOptionsExt; let open = fs::OpenOptions::new().read(true).share_mode(1).open(t.d.user.join(r"Zwykły\a.txt")).unwrap();
    let r = t.d.apply(&t.v, &go(&t), "k2").unwrap(); drop(open); assert!(r.failed.len() == 1 && r.failed[0].0 == "Zwykły" && r.moved == 2 && t.d.user.join(r"Zwykły\a.txt").exists(), "{r:?}");
}
