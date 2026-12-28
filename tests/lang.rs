//! Pilnuje, żeby każdy tekst programu był w każdym języku i miał te same wstawki.
use cleaner_core::{ai_brain, desktop::*, lang};
use std::{collections::{BTreeSet, HashMap, HashSet}, fs, sync::Mutex};
static ONE: Mutex<()> = Mutex::new(()); // język jest jeden na cały program

fn quoted(s: &str) -> Option<(String, &str)> {
    let mut o = String::new(); let mut c = s.strip_prefix('"')?.char_indices();
    while let Some((i, x)) = c.next() { match x { '"' => return Some((o, &s[i + 2..])), '\\' => match c.next()?.1 { 'n' => o.push('\n'), x => o.push(x) }, x => o.push(x) } }
    None
}
/// Wszystkie teksty: `tr!("…")` i `T("…")`, liczby mnogie, napisy stałe w HTML oraz nazwy kategorii i grup.
fn keys() -> BTreeSet<String> {
    let mut k = BTreeSet::new(); let mut src = String::new();
    for f in fs::read_dir("src").unwrap().flatten() { src += &fs::read_to_string(f.path()).unwrap(); }
    let (ui, setup) = (fs::read_to_string("ui/index.html").unwrap(), fs::read_to_string("ui/setup.html").unwrap());
    for (text, call) in [(&src, "tr!("), (&ui, "T("), (&setup, "T(")] { for (i, _) in text.match_indices(call) { if text[..i].ends_with("_s") { continue; } if let Some((s, _)) = quoted(&text[i + call.len()..]) { k.insert(s); } } }
    for text in [&src, &ui] { for (i, _) in text.match_indices("plural(") {
        let (mut d, mut e, mut j) = (1, vec![], i + 7); let b = text.as_bytes(); // pierwszy argument może zawierać nawiasy
        while d > 0 && !(d == 1 && b[j] == b',') { match b[j] { b'(' => d += 1, b')' => d -= 1, _ => {} } j += 1; }
        if d == 0 { continue; } let mut r = &text[j + 1..];
        while let Some((s, x)) = quoted(r.trim_start()) { e.push(s); r = x.trim_start_matches(','); }
        if e.len() == 3 { k.insert(e.join("|")); }
    } }
    for text in [&ui, &setup] {
        let body = &text[text.find("<body").unwrap()..text.find("<script>").unwrap()];
        for p in body.split('<').skip(1) { let (tag, t) = p.split_once('>').unwrap(); let t = t.trim();
            if t.chars().filter(|c| c.is_alphabetic()).count() > 1 && !["Clean", "Zior", "by Nubzior"].contains(&t) { k.insert(t.into()); }
            if let Some(i) = tag.find("aria-label=\"") { k.insert(quoted(&tag[i + 11..]).unwrap().0); } }
    }
    for c in CATS { k.insert(c.0.into()); }
    for c in ["Foldery do uporządkowania", RARE, "Usunięte z pulpitu", "Narzędzia AI", "Windows i pliki tymczasowe", "Gry i grafika", "Przeglądarki i komunikatory", "Język programu"] { k.insert(c.into()); }
    k
}
fn files() -> Vec<(String, lang::Lang, serde_json::Value)> {
    fs::read_dir("lang").unwrap().flatten().filter(|f| f.path().extension().is_some_and(|e| e == "json")).map(|f| { let t = fs::read_to_string(f.path()).unwrap(); (f.file_name().to_string_lossy().into_owned(), lang::parse(&t).unwrap_or_else(|| panic!("{:?}", f.path())), serde_json::from_str(&t).unwrap()) }).collect()
}

#[test]
fn every_text_in_every_language() {
    let k = keys(); assert!(k.len() > 250, "{}", k.len());
    if let Ok(f) = std::env::var("CLEANER_KEYS") { fs::write(f, serde_json::to_string_pretty(&k).unwrap()).unwrap(); return; }
    let mut bad = vec![];
    for (f, l, raw) in files() {
        assert_eq!(f, format!("{}.json", l.code)); if l.code == "pl" { continue; }
        for x in &k {
            let Some(t) = raw["texts"][x].as_str() else { bad.push(format!("{f}: brak {x:?}")); continue };
            if !l.texts.contains_key(x) { bad.push(format!("{f}: inne wstawki lub pusto {x:?}")); }
            if x.contains('|') && t.split('|').count() != l.plural.len() { bad.push(format!("{f}: zła liczba form {x:?}")); }
            if x.starts_with(' ') && !l.code.starts_with("zh") && l.code != "ja" && !t.starts_with(' ') { bad.push(format!("{f}: brak odstępu na początku {x:?}")); }
        }
        for x in raw["texts"].as_object().unwrap().keys() { if !k.contains(x) { bad.push(format!("{f}: niepotrzebny {x:?}")); } }
        let mut seen = HashSet::new(); // dwie kategorie nie mogą trafić do jednego folderu
        for c in CATS.iter().map(|c| c.0).filter(|c| *c != "Foldery").chain(["Foldery do uporządkowania", RARE]) { let n = l.texts[c].to_lowercase(); if n.contains(['\\', '/', ':', '*', '?', '"', '<', '>', '|']) || !seen.insert(n) { bad.push(format!("{f}: nazwa folderu {c:?}")); } }
    }
    assert!(bad.is_empty(), "{}\n{}", bad.len(), bad.join("\n"));
}

#[test]
fn windows_language_and_choice() {
    let _g = ONE.lock().unwrap_or_else(|e| e.into_inner());
    for (t, w) in [("pl-PL", "pl"), ("en-GB", "en"), ("de-AT", "de"), ("es-MX", "es"), ("pt-PT", "pt-BR"), ("zh-CN", "zh-CN"), ("zh-Hans-CN", "zh-CN"), ("uk-UA", "uk"), ("ja-JP", "ja"), ("ko-KR", "ko")] { assert_eq!(lang::best(t).unwrap().code, w); }
    assert!(lang::best("sv-SE").is_none() && lang::best("zh-TW").is_none());
    let d = std::env::temp_dir().join(format!("cz-lang-{}", std::process::id()));
    lang::save(&d, "de"); lang::init(&d); assert_eq!(lang::js()["code"], "de");
    assert!(!lang::set("xx")); assert_eq!(lang::js()["code"], "de"); // nieznany kod niczego nie zmienia
    lang::set("ru"); let p = |n| lang::plural(n, "ikona", "ikony", "ikon"); assert!(p(1) != p(2).replace('2', "1") && p(2) != p(5).replace('5', "2") && p(21).replace("21", "1") == p(1));
    lang::set("ja"); assert_eq!(p(1).replace('1', "5"), p(5));
    lang::set("en"); assert_eq!(p(1), "1 icon"); assert_eq!(p(0), "0 icons"); assert!(cleaner_core::tr!("Zainstalować {1}?", "{2}X").contains("{2}X"));
    lang::set("pl"); assert_eq!(p(22), "22 ikony"); assert_eq!(cleaner_core::tr!("Zainstalować {1}?", "X"), "Zainstalować X?");
    fs::remove_dir_all(d).unwrap();
}

/// Folder utworzony po polsku służy dalej po zmianie języka, a własny folder użytkownika o podobnej nazwie zostaje jego.
#[test]
fn folders_survive_language_change() {
    let _g = ONE.lock().unwrap_or_else(|e| e.into_inner());
    let root = std::env::temp_dir().join(format!("cz-folders-{}", std::process::id())); let _ = fs::remove_dir_all(&root);
    let d = Dirs { user: root.join("Desktop"), public: root.join("Public"), store: root.join("Pulpit") };
    for x in [&d.user, &d.public, &d.store] { fs::create_dir_all(x).unwrap(); }
    let v = Fake::new(&d.user, &d.public); let put = |n: &str| fs::write(d.user.join(n), n).unwrap();
    let plan = || plan(&d.icons(v.list().unwrap(), |_| None, &HashSet::new(), &d.prefs()), &d.prefs().modes, &HashSet::new(), &Layout::default(), &Fake::screen(), &d.folders());
    let names = || { let mut n: Vec<String> = fs::read_dir(&d.user).unwrap().flatten().map(|e| e.file_name().to_string_lossy().into_owned()).collect(); n.sort(); n };
    lang::set("pl"); put("a.pdf"); let start = names();
    d.apply(&v, &plan(), "1").unwrap(); assert_eq!(names(), ["Dokumenty"]);
    lang::set("en"); put("b.pdf"); d.apply(&v, &plan(), "2").unwrap();
    assert_eq!(names(), ["Dokumenty"]); assert!(d.user.join(r"Dokumenty\b.pdf").exists());
    let ic = d.icons(v.list().unwrap(), |_| None, &HashSet::new(), &d.prefs()); assert!(!ic[0].dir, "folder programu to nie folder do uporządkowania");
    lang::set("ko"); d.undo(&v, "2").unwrap(); d.undo(&v, "1").unwrap();
    assert_eq!(names(), { let mut s = start.clone(); s.push("b.pdf".into()); s });
    // Nowe foldery dostają nazwy w obecnym języku.
    lang::set("en"); d.apply(&v, &plan(), "3").unwrap(); assert_eq!(names(), ["Documents"]); d.undo(&v, "3").unwrap();
    // Wersja 1.3.0 nie zapisywała folderów, ale nazywała je zawsze po polsku.
    fs::create_dir(d.user.join("Dokumenty")).unwrap(); fs::write(d.store.join("kategorie.json"), r#"{"v":2}"#).unwrap();
    d.apply(&v, &plan(), "4").unwrap(); assert_eq!(names(), ["Dokumenty"]); d.undo(&v, "4").unwrap();
    // Folder o nazwie z innego języka, którego program nie utworzył, jest zwykłym folderem użytkownika.
    let _ = fs::remove_dir(d.user.join("Dokumenty")); fs::remove_file(d.store.join("kategorie.json")).unwrap(); fs::create_dir(d.user.join("Dokumente")).unwrap();
    let ic = d.icons(v.list().unwrap(), |_| None, &HashSet::new(), &d.prefs()); assert!(ic.iter().any(|i| i.name == "Dokumente" && i.dir));
    let i = ai_brain::propose(&ic, &d.prefs().modes, &HashSet::new(), &Fake::screen(), &Folders::at(&d.user, &HashMap::new()), &Default::default(), 0);
    assert!(i.iter().all(|i| !i.name.contains("teraz") && !i.why.contains("Każda")));
    lang::set("pl"); fs::remove_dir_all(root).unwrap();
}
