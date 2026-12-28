//! ai_brain i daty użycia na sztucznych danych.
use cleaner_core::{ai_brain::*, desktop::*, usage::*};
use std::{collections::{HashMap, HashSet}, path::Path};
const NOW: i64 = 1_800_000_000;
fn ic(name: &str, cat: &str, x: i32, days: Option<i64>, uses: u32) -> Icon {
    let dir = cat == "Foldery"; let last = days.map(|d| NOW - d * DAY);
    Icon { path: format!(r"C:\D\{name}"), name: name.into(), x, y: 302, cat: cat.into(), own: true, public: false, link: (!dir).then(|| Link { target: format!(r"C:\P\{name}.exe"), ..Default::default() }), broken: false, dup: None, dir, hold: None, stay: None, last, uses, rare: last.is_some_and(|t| NOW - t > RARE_DAYS * DAY) }
}
fn desk() -> Vec<Icon> {
    let mut v = vec![ic("Discord", "Komunikatory", 26, Some(0), 90), ic("Code", "Programowanie", 26, Some(1), 60), ic("OBS", "Grafika i wideo", 926, Some(2), 10), ic("Dawny", "Narzędzia", 26, Some(200), 500), ic("Nieznany", "Narzędzia", 26, None, 0), ic("Steam", "Launchery gier", 1726, Some(9), 5)];
    for i in 0..15 { v.push(ic(&format!("Gra {i:02}"), "Gry", 1726, Some(3 + i * 10), 2)); }
    for i in 0..5 { v.push(ic(&format!("Folder {i}"), "Foldery", 526, Some(10), 0)); } v
}
fn modes() -> HashMap<String, bool> { CATS.iter().map(|c| (c.0.to_string(), c.1)).collect() }
fn go(v: &[Icon], m: &Memory) -> Vec<Idea> { on(v, m, &Fake::screen()) }
fn on(v: &[Icon], m: &Memory, s: &Screen) -> Vec<Idea> { propose(v, &modes(), &HashSet::new(), s, &Folders::at(Path::new(r"C:\D"), &Default::default()), m, NOW) }

#[test]
fn proponuje_rozne_poprawne_uklady() {
    let v = desk(); let i = go(&v, &Memory::default()); let ids: Vec<_> = i.iter().map(|x| x.id).collect(); assert_eq!(ids, ["teraz", "pod-reka", "gaming", "strefy", "minimalny"]);
    for x in &i {
        let u: HashSet<_> = x.cells.iter().map(|c| (c.col, c.row)).collect(); assert!(u.len() == x.cells.len() && !x.why.is_empty() && x.cells.iter().all(|c| c.x + 48 <= 1920 && c.y + 48 <= 1040), "{}", x.id);
        // Nic nie ginie: każda ikona jest na pulpicie albo w folderze.
        let w: Vec<Icon> = v.iter().cloned().map(|mut i| { if let Some(s) = x.stay.get(&i.path) { i.stay = Some(*s); } i }).collect(); let p = plan(&w, &x.modes, &HashSet::new(), &x.layout, &Fake::screen(), &Folders::at(Path::new(r"C:\D"), &Default::default()));
        assert!(p.remove.is_empty() && v.iter().all(|i| p.cells.iter().any(|c| c.path == i.path) != p.moves.iter().any(|m| m.0 == i.path)) && p.cells == x.cells);
    }
    let first: Vec<_> = { let mut c: Vec<_> = i[1].cells.iter().filter(|c| c.col == 0).collect(); c.sort_by_key(|c| c.row); c.iter().map(|c| c.name.as_str()).collect() };
    assert!(first[..3] == ["Discord", "Code", "OBS"] && !first.contains(&"Dawny"), "{first:?}");
    assert!(i[0].cells.iter().filter(|c| c.cat == "Gry").all(|c| c.col >= 15), "gry zostają po prawej"); assert!(i[4].cells.len() < i[0].cells.len());
    // Bez historii użycia nie udaje, że wie, co jest ulubione.
    let blank: Vec<Icon> = v.into_iter().map(|mut i| { i.last = None; i.rare = false; i }).collect(); assert!(go(&blank, &Memory::default()).iter().all(|x| x.id != "pod-reka"));
}

/// Pulpit o podanej wielkości, ikony poustawiane bez ładu.
fn big(games: usize, work: usize, other: usize, files: usize, dirs: usize) -> Vec<Icon> {
    let mut v = vec![ic("Kosz", "System", 26, None, 0)]; v[0].own = false; v[0].link = None;
    let mut add = |n: usize, cats: &[&str], days: i64| for i in 0..n { let c = cats[i % cats.len()]; let k = v.len() as i32; let mut x = ic(&format!("{c} {i:03}"), c, 26 + (k * 7 % 19) * 100, (c != "Foldery").then_some(days + (i as i64 * 3) % 50), (i % 9) as u32); x.y = 2 + (k * 5 % 10) * 100; v.push(x); };
    add(games, &["Gry", "Gry", "Gry", "Launchery gier"], 2); add(work, &["Programowanie", "Biuro", "Internet", "Grafika i wideo", "AI"], 1); add(other, &["Narzędzia", "Inne programy", "Komunikatory", "Muzyka"], 4); add(files, &["Dokumenty", "Zdjęcia i filmy", "Archiwa"], 5); add(dirs, &["Foldery"], 0);
    v.iter_mut().filter(|i| i.dir).for_each(|i| i.hold = Some("x".into())); v
}
fn scr(w: i32, h: i32, sx: i32) -> Screen { Screen { w, h, ww: w, wh: h - 40, sx, sy: 100, icon: 48, screens: 1, ..Default::default() } }

/// Każdy układ ma być wygodny na różnych ekranach, a gdy się nie da, nie pokazuje się wcale.
#[test]
fn uklady_sa_wygodne_na_roznych_ekranach() {
    let show = std::env::var_os("CLEANER_SHOW").is_some();
    for (sn, s) in [("1366x768", scr(1366, 768, 76)), ("1920x1080", scr(1920, 1080, 76)), ("3440x1440", scr(3440, 1440, 76)), ("1080x1920", scr(1080, 1920, 76)), ("800x600", scr(800, 600, 100))] {
        for (dn, v) in [("maly", big(3, 4, 2, 2, 1)), ("sredni", big(20, 14, 12, 12, 8)), ("duzy", big(60, 25, 25, 40, 20)), ("bez gier", big(0, 14, 10, 10, 6))] {
            let (cols, rows) = (s.ww / s.sx, s.wh / s.sy);
            for i in on(&v, &Memory::default(), &s) {
                let at = |c: &str| i.cells.iter().filter(|x| x.cat == c).map(|x| (x.col, x.row)).collect::<Vec<_>>(); let who = format!("{sn} {dn} {}", i.id);
                if show { println!("== {who}: {}", i.why); for r in 0..rows { println!("{}", (0..cols).map(|c| i.cells.iter().find(|x| (x.col, x.row) == (c, r)).map_or('.', |x| x.cat.chars().next().unwrap())).collect::<String>()); } }
                assert_eq!(i.cells.iter().map(|c| (c.col, c.row)).collect::<HashSet<_>>().len(), i.cells.len(), "{who}");
                assert!(i.id != "gaming" || dn != "bez gier", "{who}");
                // Środek ekranu widać tam, gdzie układ to obiecuje.
                let mid = i.cells.iter().filter(|c| c.col >= cols / 3 && c.col < cols - cols / 3 && c.row >= rows / 3 && c.row < rows - rows / 3).count();
                if i.id == "strefy" { assert_eq!(mid, 0, "{who}"); }
                if i.id == "minimalny" { assert!(i.cells.iter().all(|c| c.col < cols / 2), "{who}"); }
                if i.id == "gaming" {
                    // Wszystkie gry i launchery są razem, w dolnej połowie i niedaleko środka.
                    let g = [at("Gry"), at("Launchery gier")].concat(); assert_eq!(g.len(), v.iter().filter(|i| i.cat == "Gry" || i.cat == "Launchery gier").count(), "{who}");
                    assert!(g.iter().all(|p| p.1 >= rows / 2) || g.iter().any(|p| p.0 == 0), "{who}"); let (a, b) = (g.iter().map(|p| p.0).min().unwrap(), g.iter().map(|p| p.0).max().unwrap());
                    assert!(i.cells.iter().all(|c| ["Gry", "Launchery gier"].contains(&c.cat.as_str()) || c.col < a || c.col > b), "{who}");
                }
                if i.id == "praca" { assert!(at("Gry").is_empty() && at("Launchery gier").is_empty() && at("Programowanie").iter().all(|p| p.0 < cols / 2), "{who}"); }
            }
        }
    }
    let ids = |v: &[Icon], s: &Screen| on(v, &Memory::default(), s).iter().map(|i| i.id).collect::<Vec<_>>();
    assert_eq!(ids(&big(20, 14, 12, 12, 8), &scr(1920, 1080, 76)), ["teraz", "pod-reka", "gaming", "praca", "strefy", "minimalny"]);
    assert!(ids(&big(1, 14, 10, 10, 6), &scr(1920, 1080, 76)).contains(&"gaming"));
    // Układ taki sam jak ostatnio zastosowany nie jest pokazywany drugi raz.
    let v = big(20, 14, 12, 12, 8); let s = scr(1920, 1080, 76); let i = on(&v, &Memory::default(), &s); let own = i[2].cells.clone(); assert!(distinct(i, &own).iter().all(|i| i.id != "gaming"));
}

#[test]
fn uczy_sie_z_wyborow() {
    let v = desk(); let d = std::env::temp_dir().join(format!("cleaner-brain-{}", std::process::id())); let mut m = Memory::load(&d); assert_eq!(m, Memory::default());
    let i = go(&v, &m); let mut cells = i.iter().find(|x| x.id == "pod-reka").unwrap().cells.clone(); for c in cells.iter_mut().filter(|c| c.cat == "Gry") { c.col = 9; } // użytkownik postawił gry na środku
    m.learn(Some("pod-reka"), &HashSet::from(["Gry".to_string()]), &cells, &Fake::screen()); m.save(&d); assert_eq!(Memory::load(&d), m);
    let i = go(&v, &m); assert_eq!(i[0].id, "pod-reka"); let g: Vec<_> = i[0].cells.iter().filter(|c| c.cat == "Gry" && c.col > 0).map(|c| c.col).collect(); assert!(!g.is_empty() && g.iter().all(|c| (8..=11).contains(c)), "{g:?}");
    for _ in 0..3 { m.learn(Some("minimalny"), &HashSet::new(), &cells, &Fake::screen()); } assert_eq!(go(&v, &m)[0].id, "minimalny");
    std::fs::write(d.join("ai_brain.json"), "zepsute").unwrap(); assert_eq!(Memory::load(&d), Memory::default()); std::fs::remove_dir_all(&d).unwrap();
}

#[test]
fn rzadkie_skroty_trafiaja_do_folderu() {
    let mut v = desk(); let p = |v: &[Icon]| { let mut m: Vec<String> = plan(v, &modes(), &HashSet::new(), &Layout::default(), &Fake::screen(), &Folders::at(Path::new(r"C:\D"), &Default::default())).moves.into_iter().filter(|m| m.1.ends_with(RARE)).map(|m| m.0[5..].to_string()).collect(); m.sort(); m };
    let r = p(&v); assert!(r.contains(&"Dawny".to_string()) && !r.contains(&"Nieznany".to_string()) && !r.contains(&"Discord".to_string()) && r.iter().filter(|n| n.starts_with("Gra")).count() == 9, "{r:?}");
    v[3].stay = Some(true); v[4].stay = Some(false); let r = p(&v); assert!(!r.contains(&"Dawny".to_string()) && r.contains(&"Nieznany".to_string()));
}

#[test]
fn czyta_daty_uzycia() {
    let vdf = r#""UserLocalConfigStore" { "Software" { "Valve" { "Steam" { "apps" { "30" { "LastPlayed" "1790000000" "Playtime" "5" } "300" { "cloud" { "x" "y" } "LastPlayed" "0" } "70" { "Nazwa" "a \" {" "LastPlayed" "1700000000" } } } } } }"#;
    assert_eq!(steam(vdf), HashMap::from([("30".to_string(), 1_790_000_000), ("70".to_string(), 1_700_000_000)]));
    let rec = |t: i64, n: u32| { let mut d = vec![0u8; 72]; d[4..8].copy_from_slice(&n.to_le_bytes()); d[60..68].copy_from_slice(&((t + 11_644_473_600) * 10_000_000).to_le_bytes()); d };
    let known = [("{x}", r"C:\Program Files".to_string())]; let mut u = Usage::default();
    u.add(r"{K}\Cebtenz\n.rkr", &rec(NOW - 5 * DAY, 7), &known, NOW); u.add(r"P:\Hfref\Qrfxgbc\Zbwn.yax", &rec(NOW - 80 * DAY, 3), &known, NOW); u.add("zepsuty", &rec(-11_000_000_000, 1), &known, NOW); u.add("x", &[0; 8], &known, NOW);
    assert!(u.seen.len() == 2 && u.since == Some(NOW - 80 * DAY), "{:?}", u.seen);
    let mut i = ic("Moja.lnk", "Gry", 0, None, 0); i.link = Some(Link { target: r"C:\Program Files\Program\A.exe".into(), ..Default::default() });
    assert_eq!(u.of(&i, &[], NOW), (Some(NOW - 5 * DAY), 7), "liczy się najnowsze użycie skrótu lub programu"); assert_eq!(u.of(&i, &[r"C:\program files\program\a.EXE".into()], NOW).0, Some(NOW));
    i.link = Some(Link { target: r"C:\inny.exe".into(), ..Default::default() }); assert_eq!(u.of(&i, &[], NOW).0, Some(NOW - 80 * DAY)); i.path = r"C:\D\brak.lnk".into(); assert_eq!(u.of(&i, &[], NOW), (None, 0));
}
