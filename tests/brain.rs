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
fn go(v: &[Icon], m: &Memory) -> Vec<Idea> { propose(v, &modes(), &HashSet::new(), &Fake::screen(), &Folders::at(Path::new(r"C:\D"), &Default::default()), m, NOW) }

#[test]
fn proponuje_rozne_poprawne_uklady() {
    let v = desk(); let i = go(&v, &Memory::default()); let ids: Vec<_> = i.iter().map(|x| x.id).collect(); assert_eq!(ids, ["teraz", "pod-reka", "strefy", "minimalny"]);
    for x in &i {
        let u: HashSet<_> = x.cells.iter().map(|c| (c.col, c.row)).collect(); assert!(u.len() == x.cells.len() && !x.why.is_empty() && x.cells.iter().all(|c| c.x + 48 <= 1920 && c.y + 48 <= 1040), "{}", x.id);
        // Nic nie ginie: każda ikona jest na pulpicie albo w folderze.
        let w: Vec<Icon> = v.iter().cloned().map(|mut i| { if let Some(s) = x.stay.get(&i.path) { i.stay = Some(*s); } i }).collect(); let p = plan(&w, &x.modes, &HashSet::new(), &x.layout, &Fake::screen(), &Folders::at(Path::new(r"C:\D"), &Default::default()));
        assert!(p.remove.is_empty() && v.iter().all(|i| p.cells.iter().any(|c| c.path == i.path) != p.moves.iter().any(|m| m.0 == i.path)) && p.cells == x.cells);
    }
    let first: Vec<_> = { let mut c: Vec<_> = i[1].cells.iter().filter(|c| c.col == 0).collect(); c.sort_by_key(|c| c.row); c.iter().map(|c| c.name.as_str()).collect() };
    assert!(first[..3] == ["Discord", "Code", "OBS"] && !first.contains(&"Dawny"), "{first:?}");
    assert!(i[0].cells.iter().filter(|c| c.cat == "Gry").all(|c| c.col >= 15), "gry zostają po prawej"); assert!(i[3].cells.len() < i[0].cells.len());
    // Bez historii użycia nie udaje, że wie, co jest ulubione.
    let blank: Vec<Icon> = v.into_iter().map(|mut i| { i.last = None; i.rare = false; i }).collect(); assert!(go(&blank, &Memory::default()).iter().all(|x| x.id != "pod-reka"));
}

#[test]
fn uczy_sie_z_wyborow() {
    let v = desk(); let d = std::env::temp_dir().join(format!("cleaner-brain-{}", std::process::id())); let mut m = Memory::load(&d); assert_eq!(m, Memory::default());
    let i = go(&v, &m); let mut cells = i[2].cells.clone(); for c in cells.iter_mut().filter(|c| c.cat == "Gry") { c.col = 9; } // użytkownik postawił gry na środku
    m.learn(Some("strefy"), &HashSet::from(["Gry".to_string()]), &cells, &Fake::screen()); m.save(&d); assert_eq!(Memory::load(&d), m);
    let i = go(&v, &m); assert_eq!(i[0].id, "strefy"); let g: Vec<_> = i[0].cells.iter().filter(|c| c.cat == "Gry").map(|c| c.col).collect(); assert!(g.iter().all(|c| (8..=11).contains(c)), "{g:?}");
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
