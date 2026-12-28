//! ai_brain: proponuje kilka układów pulpitu i uczy się z tego, co użytkownik zatwierdza.
//! To reguły i pamięć wyborów na tym komputerze. Nie jest to model językowy i niczego nigdzie nie wysyła.
use crate::tr;
use crate::{lang::plural, desktop::{plan, Anchor, Cell, Folders, Icon, Layout, Screen, CATS}, usage::DAY};
use serde_json::{json, Value};
use std::{collections::{HashMap, HashSet}, fs, path::Path};

pub struct Idea { pub id: &'static str, pub name: String, pub why: String, pub modes: HashMap<String, bool>, /** ścieżka ikony: czy zostaje na pulpicie */ pub stay: HashMap<String, bool>, pub layout: Layout, pub cells: Vec<Cell> }

/// Czego program nauczył się z zatwierdzonych układów.
#[derive(Default, Clone, Debug, PartialEq)]
pub struct Memory { /** jak chętnie wybierany jest dany układ */ pub liked: HashMap<String, f64>, /** gdzie użytkownik stawia kategorię, jako część ekranu */ pub place: HashMap<String, (f64, f64)> }
impl Memory {
    pub fn load(store: &Path) -> Self {
        let v: Value = fs::read(store.join("ai_brain.json")).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
        let f = |x: &Value| x.as_f64().filter(|x| x.is_finite());
        Self { liked: v["liked"].as_object().into_iter().flatten().filter_map(|(k, x)| Some((k.clone(), f(x)?))).collect(),
            place: v["place"].as_object().into_iter().flatten().filter_map(|(k, x)| Some((k.clone(), (f(&x[0])?.clamp(0., 1.), f(&x[1])?.clamp(0., 1.))))).collect() }
    }
    pub fn save(&self, store: &Path) { let _ = fs::create_dir_all(store); let _ = fs::write(store.join("ai_brain.json"), json!({"liked": self.liked, "place": self.place}).to_string()); }
    /// Po zatwierdzeniu: wybrany układ zyskuje, a miejsca przeciągniętych kategorii są zapamiętane.
    pub fn learn(&mut self, idea: Option<&str>, moved: &HashSet<String>, cells: &[Cell], s: &Screen) {
        if let Some(id) = idea { for v in self.liked.values_mut() { *v *= 0.7; } *self.liked.entry(id.into()).or_default() += 1.; }
        let (cols, rows) = size(s);
        for cat in moved {
            let v: Vec<&Cell> = cells.iter().filter(|c| c.cat == *cat).collect(); if v.is_empty() { continue; }
            let n = v.len() as f64; let (x, y) = (v.iter().map(|c| c.col as f64 + 0.5).sum::<f64>() / n / cols as f64, v.iter().map(|c| c.row as f64 + 0.5).sum::<f64>() / n / rows as f64);
            // Nowy wybór waży więcej niż stary.
            let p = self.place.entry(cat.clone()).or_insert((x, y)); *p = (p.0 * 0.3 + x * 0.7, p.1 * 0.3 + y * 0.7);
        }
    }
}
fn size(s: &Screen) -> (i32, i32) { ((s.ww / s.sx).max(1), (s.wh / s.sy).max(1)) }

/// Im częściej i im niedawno używane, tym wyżej.
fn score(i: &Icon, now: i64) -> f64 { i.last.map_or(0., |t| (1. + i.uses as f64) * (-((now - t).max(0) as f64) / (14 * DAY) as f64).exp()) }
fn favourites(icons: &[Icon], now: i64, n: usize) -> Vec<&Icon> {
    let mut v: Vec<&Icon> = icons.iter().filter(|i| i.link.is_some() && !i.broken && i.dup.is_none() && i.last.is_some_and(|t| now - t < 30 * DAY)).collect();
    v.sort_by(|a, b| score(b, now).total_cmp(&score(a, now)).then_with(|| a.name.cmp(&b.name))); v.truncate(n); v
}

/// Układa kategorie jedna pod drugą od krawędzi, z wolnym polem między grupami. Zwraca liczbę zajętych kolumn albo None, gdy się nie mieszczą.
fn pack(l: &mut Layout, cats: &[(&str, i32)], from: i32, left: bool, (cols, rows): (i32, i32), max: i32) -> Option<i32> {
    let (mut used, mut r) = (0, rows); // `used` to zajęte kolumny, `r` pierwszy wolny wiersz w ostatniej
    for (cat, n) in cats.iter().filter(|c| c.1 > 0) {
        let w = (n + rows - 1) / rows;
        if w > 1 || r + n > rows { used += w; r = 0; }
        l.cats.insert((*cat).into(), Anchor { c: if left { from + used - w } else { cols - from - used }, r, h: (*n).min(rows) });
        r = if w > 1 { rows } else { r + n + 1 };
    }
    (used <= max).then_some(used)
}

/// Kilka wyraźnie różnych układów, od najbardziej w stylu użytkownika. Niczego nie zmienia.
/// Każdy pojawia się tylko wtedy, gdy ma sens na tym pulpicie, np. „Gaming” wymaga gier.
pub fn propose(icons: &[Icon], modes: &HashMap<String, bool>, remove: &HashSet<String>, s: &Screen, desk: &Folders, mem: &Memory, now: i64) -> Vec<Idea> {
    let grid = size(s); let (cols, rows) = grid; let mut out: Vec<Idea> = vec![];
    let run = |modes: &HashMap<String, bool>, stay: &HashMap<String, bool>, layout: &Layout| {
        let v: Vec<Icon> = icons.iter().cloned().map(|mut i| { if let Some(x) = stay.get(&i.path) { i.stay = Some(*x); } i }).collect();
        plan(&v, modes, remove, layout, s, desk)
    };
    let build = |id, name, modes: HashMap<String, bool>, stay: HashMap<String, bool>, layout: Layout| {
        let p = run(&modes, &stay, &layout);
        (p.over == 0).then_some(Idea { id, name, why: String::new(), modes, stay, layout, cells: p.cells })
    };
    // Ile ikon zostaje w kategorii po zebraniu w foldery, bez tych, które mają własne miejsce.
    let tally = |modes: &HashMap<String, bool>, stay: &HashMap<String, bool>, l: &Layout| {
        let mut n: HashMap<String, i32> = HashMap::new();
        for c in run(modes, stay, l).cells { if !l.icons.contains_key(&c.path.to_lowercase()) { *n.entry(c.cat).or_default() += 1; } } n
    };
    let none = HashMap::new();
    let base = run(modes, &none, &Layout::default()); if base.over > 0 { return out; }
    let count = |c: &str| base.cells.iter().filter(|x| x.cat == c).count() as i32;
    let at = |n: i32, h: i32, x: f64, y: f64| { let h = h.clamp(1, rows); let w = (n + h - 1) / h; Anchor { c: ((x * cols as f64 - w as f64 / 2.).round() as i32).clamp(0, (cols - w).max(0)), r: ((y * rows as f64 - h.min(n) as f64 / 2.).round() as i32).clamp(0, (rows - h.min(n)).max(0)), h } };
    // Miejsca, w które użytkownik sam przeciągnął kategorie. Tylko tam, gdzie opis układu ich nie wyklucza.
    let habit = |l: &mut Layout, n: &HashMap<String, i32>| for (c, (x, y)) in &mem.place { if let Some(n) = n.get(c) { l.cats.insert(c.clone(), at(*n, (*n).min(rows), *x, *y)); } };
    let pins = |l: &mut Layout, v: &[&Icon], c: i32, r: i32| for (n, i) in v.iter().enumerate() { l.icons.insert(i.path.to_lowercase(), (c, r + n as i32)); };
    let left = |x: &str| ["Gry", "Launchery gier"].contains(&x);

    // 1. Każda kategoria tam, gdzie leży dziś większość jej ikon. Rząd zostaje rzędem, a kolumna kolumną.
    let mut l = Layout::default();
    for c in CATS {
        let v: Vec<&Icon> = icons.iter().filter(|i| i.cat == c.0 && !i.leaves(modes)).collect(); let n = count(c.0); if v.is_empty() || n == 0 { continue; }
        let mid = |f: fn(&Icon) -> i32| { let mut x: Vec<i32> = v.iter().map(|i| f(i)).collect(); x.sort(); x[x.len() / 2] };
        let lines = |f: &dyn Fn(&Icon) -> i32| v.iter().map(|i| f(i)).collect::<HashSet<_>>().len() as i32;
        let (w, h) = (lines(&|i| (i.x - s.wx) / s.sx), lines(&|i| (i.y - s.wy) / s.sy));
        let h = if w > h { (n + w - 1) / w } else { n.min(rows) };
        l.cats.insert(c.0.into(), at(n, h, ((mid(|i| i.x) - s.wx) as f64 + s.sx as f64 / 2.) / s.ww as f64, ((mid(|i| i.y) - s.wy) as f64 + s.sy as f64 / 2.) / s.wh as f64));
    }
    if let Some(mut i) = build("teraz", tr!("Jak teraz, tylko równo"), modes.clone(), HashMap::new(), l) { i.why = tr!("Gdy nie chcesz się uczyć nowego układu: wszystko zostaje mniej więcej tam, gdzie jest, tylko w równych grupach.").into(); out.push(i); }

    // 2. Ulubione w pierwszej kolumnie, reszta kategoriami przy przeciwnej krawędzi.
    let top = favourites(icons, now, rows as usize);
    if top.len() >= 3 {
        let mut l = Layout::default(); pins(&mut l, &top, 0, 0);
        let stay: HashMap<_, _> = top.iter().map(|i| (i.path.clone(), true)).collect();
        let n = tally(modes, &stay, &l); let v: Vec<_> = CATS.iter().rev().map(|c| (c.0, n.get(c.0).copied().unwrap_or(0))).collect();
        if pack(&mut l, &v, 0, false, grid, cols - 2).is_some() {
            habit(&mut l, &n);
            if let Some(mut i) = build("pod-reka", tr!("Najczęściej używane pod ręką"), modes.clone(), stay, l) {
                i.why = tr!("Gdy ciągle otwierasz to samo: z lewej są Twoje najczęściej używane, np. {1}.", top.iter().take(3).map(|i| i.name.as_str()).collect::<Vec<_>>().join(", ")); out.push(i);
            }
        }
    }

    // 3. Gaming: launchery i gry na półce na środku u dołu, blisko paska zadań. Zostają też gry, w które dawno nikt nie grał.
    let games: Vec<&Icon> = icons.iter().filter(|i| i.cat == "Gry" && !remove.contains(&i.path)).collect();
    if !games.is_empty() {
        let mut m = modes.clone(); for c in ["Gry", "Launchery gier"] { m.insert(c.into(), false); }
        let stay: HashMap<_, _> = icons.iter().filter(|i| left(&i.cat) && i.link.is_some()).map(|i| (i.path.clone(), true)).collect();
        let mut l = Layout::default(); let n = tally(&m, &stay, &l); let of = |c: &str| n.get(c).copied().unwrap_or(0);
        let v: Vec<_> = CATS.iter().filter(|c| !left(c.0) && !["Foldery", "Inne programy", "Narzędzia"].contains(&c.0)).map(|c| (c.0, of(c.0))).collect();
        let (a, b) = (pack(&mut l, &v, 0, true, grid, cols), pack(&mut l, &["Foldery", "Narzędzia", "Inne programy"].map(|c| (c, of(c))), 0, false, grid, cols));
        let (a, b) = (a.unwrap_or(cols), b.unwrap_or(cols)); let (g, k) = (of("Gry"), of("Launchery gier")); let free = cols - a - b - 2;
        // Najniższa półka, która mieści się między bokami i nie zajmuje więcej niż dwie trzecie szerokości ekranu.
        let wide = |h: i32| { let w = |n: i32| (n + h - 1) / h; w(g) + if k > 0 { w(k) + 1 } else { 0 } };
        if let Some(h) = (1..=(rows / 2).max(1)).find(|h| wide(*h) <= free.min(cols * 2 / 3)) {
            let w = wide(h); let c = ((cols - w) / 2).clamp(a + 1, cols - b - 1 - w); let kw = if k > 0 { (k + h - 1) / h + 1 } else { 0 };
            if k > 0 { l.cats.insert("Launchery gier".into(), Anchor { c, r: rows - h, h }); }
            l.cats.insert("Gry".into(), Anchor { c: c + kw, r: rows - h, h });
            if let Some(mut i) = build("gaming", tr!("Gaming"), m, stay, l) { i.why = tr!("Gdy głównie grasz: gry na środku u dołu, a reszta z boku.").into(); out.push(i); }
        } else {
            // Dużo gier albo mały ekran: gry zajmują całą lewą stronę, a reszta prawą.
            let mut l = Layout::default(); let v: Vec<_> = ["Foldery"].into_iter().chain(CATS.iter().rev().map(|c| c.0).filter(|c| *c != "Foldery" && !left(c))).map(|c| (c, of(c))).collect();
            if let Some(a) = pack(&mut l, &[("Launchery gier", k), ("Gry", g)], 0, true, grid, cols - 1) { if pack(&mut l, &v, 0, false, grid, cols - a - 1).is_some() {
                if let Some(mut i) = build("gaming", tr!("Gaming"), m, stay, l) { i.why = tr!("Gdy głównie grasz: wszystkie gry z lewej, a reszta z prawej.").into(); out.push(i); }
            } }
        }
    }

    // 4. Praca: narzędzia do pracy z lewej, gry i launchery w folderach, żeby nie rozpraszały.
    let work = ["Programowanie", "Biuro", "Grafika i wideo", "AI"];
    if icons.iter().filter(|i| work.contains(&i.cat.as_str()) && !remove.contains(&i.path) && !i.tucked()).count() >= 3 && icons.iter().any(|i| left(&i.cat) && i.own && !i.leaves(modes) && !remove.contains(&i.path)) {
        let mut m = modes.clone(); for c in ["Gry", "Launchery gier"] { m.insert(c.into(), true); }
        let mut l = Layout::default(); let n = tally(&m, &none, &l); let of = |c: &&'static str| (*c, n.get(*c).copied().unwrap_or(0));
        let near: Vec<_> = ["System"].iter().chain(&work).chain(&["Internet", "Komunikatory", "Dokumenty"]).map(of).collect();
        let far: Vec<_> = ["Foldery", "Narzędzia", "Inne programy", "Muzyka", "Zdjęcia i filmy", "Archiwa", "Instalatory", "Inne pliki", "Gry", "Launchery gier"].iter().map(of).collect();
        if let Some(a) = pack(&mut l, &near, 0, true, grid, cols - 1) { if pack(&mut l, &far, 0, false, grid, cols - a - 1).is_some() {
            if let Some(mut i) = build("praca", tr!("Praca"), m, HashMap::new(), l) { i.why = tr!("Do pracy i nauki: potrzebne programy z lewej, a gry schowane w folderach.").into(); out.push(i); }
        } }
    }

    // 5. Wszystko na wierzchu przy krawędziach: programy w rzędach u góry, gry z prawej, foldery na dole.
    let mut l = Layout::default(); let (g, k) = (count("Gry"), count("Launchery gier"));
    if let Some(gw) = pack(&mut l, &[("Gry", g), ("Launchery gier", k)], 0, false, grid, cols / 2) {
        let wide = (cols - gw - i32::from(gw > 0)).max(1); let (mut c, mut r) = (0, 0);
        for (cat, n) in CATS.iter().map(|c| (c.0, count(c.0))).filter(|(c, n)| *n > 0 && !left(c) && *c != "Foldery") {
            if c > 0 && c + n > wide { c = 0; r += 1; }
            let h = (n + wide - 1) / wide; l.cats.insert(cat.into(), Anchor { c, r, h }); if h > 1 { r += h; c = 0; } else { c += n + 1; }
        }
        let n = count("Foldery"); let h = (n + wide - 1) / wide; if n > 0 { l.cats.insert("Foldery".into(), Anchor { c: 0, r: rows - h, h }); }
        // Bez wolnego środka ten układ nie ma sensu.
        let top = if c > 0 { r + 1 } else { r }; if top <= rows / 3 && h <= rows / 3 { if let Some(mut i) = build("strefy", tr!("Pusty środek"), modes.clone(), HashMap::new(), l) {
            i.why = if g + k > 0 { tr!("Gdy chcesz mieć wszystko na wierzchu i widzieć tapetę: programy u góry, gry z prawej, foldery na dole.") } else { tr!("Gdy chcesz mieć wszystko na wierzchu i widzieć tapetę: programy u góry, foldery na dole.") }.into(); out.push(i);
        } }
    }

    // 6. Na pulpicie tylko ulubione, reszta w folderach kategorii. Wszystko w dwóch grupach przy lewej krawędzi.
    let few = favourites(icons, now, 8.min(rows as usize - 1)); let mut m: HashMap<String, bool> = CATS.iter().map(|c| (c.0.to_owned(), c.0 != "System")).collect(); m.insert("System".into(), false);
    let stay: HashMap<_, _> = few.iter().map(|i| (i.path.clone(), true)).collect(); let mut l = Layout::default();
    l.cats.insert("System".into(), Anchor { c: 0, r: 0, h: rows }); let sys = tally(&m, &stay, &l).get("System").copied().unwrap_or(0);
    let c = if sys + few.len() as i32 <= rows { pins(&mut l, &few, 0, sys); 0 } else { let c = (sys + rows - 1) / rows; pins(&mut l, &few, c, 0); c };
    let n = tally(&m, &stay, &l); let v: Vec<_> = ["Foldery"].into_iter().chain(CATS.iter().map(|c| c.0).filter(|c| *c != "Foldery" && *c != "System")).map(|c| (c, n.get(c).copied().unwrap_or(0))).collect();
    if pack(&mut l, &v, c + 1, true, grid, cols / 2 - c - 1).is_some() { if let Some(mut i) = build("minimalny", tr!("Jak najmniej ikon"), m, stay, l) {
        if i.cells.len() * 4 <= icons.len() * 3 { i.why = tr!("Gdy lubisz pusty pulpit: na wierzchu {1}, a reszta w folderach.", plural(i.cells.len(), "ikona", "ikony", "ikon")); out.push(i); }
    } }

    out.sort_by(|a, b| mem.liked.get(b.id).unwrap_or(&0.).total_cmp(mem.liked.get(a.id).unwrap_or(&0.)));
    distinct(out, &[])
}

/// Usuwa układy prawie takie same jak wcześniejszy albo jak ostatnio zastosowany (`own`), żeby każda karta coś wnosiła.
pub fn distinct(ideas: Vec<Idea>, own: &[Cell]) -> Vec<Idea> {
    let spots = |c: &[Cell]| c.iter().map(|c| (c.path.clone(), c.col, c.row)).collect::<HashSet<_>>();
    let mut seen = vec![]; if !own.is_empty() { seen.push(spots(own)); }
    ideas.into_iter().filter(|i| { let k = spots(&i.cells); let new = seen.iter().all(|s| k.intersection(s).count() * 20 < k.len().max(s.len()) * 17); if new { seen.push(k); } new }).collect()
}
