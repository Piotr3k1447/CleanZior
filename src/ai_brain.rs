//! ai_brain: proponuje kilka układów pulpitu i uczy się z tego, co użytkownik zatwierdza.
//! To reguły i pamięć wyborów na tym komputerze. Nie jest to model językowy i niczego nigdzie nie wysyła.
use crate::{desktop::{plan, Anchor, Cell, Icon, Layout, Screen, CATS}, usage::DAY};
use serde_json::{json, Value};
use std::{collections::{HashMap, HashSet}, fs, path::Path};

pub struct Idea { pub id: &'static str, pub name: &'static str, pub why: String, pub modes: HashMap<String, bool>, /** ścieżka ikony: czy zostaje na pulpicie */ pub stay: HashMap<String, bool>, pub layout: Layout, pub cells: Vec<Cell> }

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
fn plural(n: usize, a: &str, b: &str, c: &str) -> String { format!("{n} {}", if n == 1 { a } else if (2..=4).contains(&(n % 10)) && !(12..=14).contains(&(n % 100)) { b } else { c }) }

/// Kilka wyraźnie różnych układów, od najbardziej w stylu użytkownika. Niczego nie zmienia.
pub fn propose(icons: &[Icon], modes: &HashMap<String, bool>, remove: &HashSet<String>, s: &Screen, desk: &Path, mem: &Memory, now: i64) -> Vec<Idea> {
    let (cols, rows) = size(s); let mut out: Vec<Idea> = vec![];
    let build = |id, name, modes: HashMap<String, bool>, stay: HashMap<String, bool>, layout: Layout| {
        let v: Vec<Icon> = icons.iter().cloned().map(|mut i| { if let Some(x) = stay.get(&i.path) { i.stay = Some(*x); } i }).collect();
        let p = plan(&v, &modes, remove, &layout, s, desk);
        (p.over == 0).then_some(Idea { id, name, why: String::new(), modes, stay, layout, cells: p.cells })
    };
    // Ile ikon ma kategoria po zebraniu w foldery, żeby dobrać kształt bloku.
    let Some(base) = build("", "", modes.clone(), HashMap::new(), Layout::default()) else { return out };
    let count = |c: &str| base.cells.iter().filter(|x| x.cat == c).count() as i32;
    let at = |n: i32, h: i32, x: f64, y: f64| { let h = h.clamp(1, rows); let w = (n + h - 1) / h; Anchor { c: ((x * cols as f64 - w as f64 / 2.).round() as i32).clamp(0, (cols - w).max(0)), r: ((y * rows as f64 - h.min(n) as f64 / 2.).round() as i32).clamp(0, (rows - h.min(n)).max(0)), h } };
    let habit = |l: &mut Layout| for (c, (x, y)) in &mem.place { let n = count(c); if n > 0 { l.cats.insert(c.clone(), at(n, n.min(rows), *x, *y)); } };

    // 1. Każda kategoria tam, gdzie leży dziś większość jej ikon.
    let mut l = Layout::default();
    for c in CATS {
        let v: Vec<&Icon> = icons.iter().filter(|i| i.cat == c.0 && !i.leaves(modes)).collect(); let n = count(c.0); if v.is_empty() || n == 0 { continue; }
        let mid = |f: fn(&Icon) -> i32| { let mut x: Vec<i32> = v.iter().map(|i| f(i)).collect(); x.sort(); x[x.len() / 2] };
        l.cats.insert(c.0.into(), at(n, n.min(rows), (mid(|i| i.x) - s.wx) as f64 / s.ww as f64, (mid(|i| i.y) - s.wy) as f64 / s.wh as f64));
    }
    if let Some(mut i) = build("teraz", "Jak teraz, tylko równo", modes.clone(), HashMap::new(), l) { i.why = "Każda kategoria zostaje w tej części ekranu, w której dziś leży większość jej ikon.".into(); out.push(i); }

    // 2. Ulubione w pierwszych kolumnach, reszta kategoriami.
    let top = favourites(icons, now, rows as usize);
    if top.len() >= 3 {
        let mut l = Layout::default(); habit(&mut l);
        for (n, i) in top.iter().enumerate() { l.icons.insert(i.path.to_lowercase(), (0, n as i32)); }
        let stay = top.iter().map(|i| (i.path.clone(), true)).collect();
        if let Some(mut i) = build("pod-reka", "Najczęściej używane pod ręką", modes.clone(), stay, l) {
            i.why = format!("Pierwsza kolumna to {} z ostatnich 30 dni, od najczęściej używanych: {}.", plural(top.len(), "skrót", "skróty", "skrótów"), top.iter().take(3).map(|i| i.name.as_str()).collect::<Vec<_>>().join(", ")); out.push(i);
        }
    }

    // 3. Strefy: programy w rzędach u góry, gry przy prawej krawędzi, foldery na dole.
    let mut l = Layout::default(); let g = count("Gry"); let gw = if g > 0 { (g + rows - 1) / rows } else { 0 };
    if g > 0 { l.cats.insert("Gry".into(), Anchor { c: cols - gw, r: 0, h: rows }); }
    let k = count("Launchery gier"); if k > 0 { l.cats.insert("Launchery gier".into(), Anchor { c: (cols - gw - (k + rows - 1) / rows).max(0), r: 0, h: rows }); }
    let mut row = 0; for c in CATS.iter().map(|c| c.0).filter(|c| !["Gry", "Launchery gier", "Foldery"].contains(c)) { let n = count(c); if n == 0 || row >= rows - 2 { continue; } let h = (n + cols / 2 - 1) / (cols / 2).max(1); l.cats.insert(c.into(), Anchor { c: 0, r: row, h }); row += h; }
    let n = count("Foldery"); if n > 0 { let w = (cols - gw - 2).max(1); let h = ((n + w - 1) / w).min(rows); l.cats.insert("Foldery".into(), Anchor { c: 0, r: rows - h, h }); }
    habit(&mut l);
    if let Some(mut i) = build("strefy", "Strefy", modes.clone(), HashMap::new(), l) { i.why = "Programy w rzędach u góry, gry przy prawej krawędzi, a foldery na dole. Środek zostaje pusty.".into(); out.push(i); }

    // 4. Na pulpicie tylko ulubione, reszta w folderach kategorii.
    let few = favourites(icons, now, 8); let mut m: HashMap<String, bool> = CATS.iter().map(|c| (c.0.to_owned(), c.0 != "System")).collect(); m.insert("System".into(), false);
    let mut l = Layout::default(); habit(&mut l);
    if let Some(mut i) = build("minimalny", "Minimalny", m, few.iter().map(|i| (i.path.clone(), true)).collect(), l) {
        i.why = format!("Z {} zostaje {}. Na wierzchu są najczęściej używane, a reszta w folderach kategorii.", plural(icons.len(), "ikony", "ikon", "ikon"), i.cells.len()); out.push(i);
    }

    let mut seen: Vec<Vec<(String, i32, i32)>> = vec![];
    out.retain(|i| { let mut k: Vec<_> = i.cells.iter().map(|c| (c.path.clone(), c.col, c.row)).collect(); k.sort(); if seen.contains(&k) { false } else { seen.push(k); true } });
    out.sort_by(|a, b| mem.liked.get(b.id).unwrap_or(&0.).total_cmp(mem.liked.get(a.id).unwrap_or(&0.)));
    out
}
