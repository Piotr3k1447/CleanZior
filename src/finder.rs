//! Duże, rzadko używane pliki i foldery oraz duplikaty. Analiza tylko czyta dyski.
use crate::tr;
use crate::{engine::Counters, paths::AppPaths, win};
use rayon::prelude::*;
use std::{collections::{HashMap, HashSet}, hash::{DefaultHasher, Hash, Hasher}, os::windows::fs::FileExt, path::Path,
    sync::{atomic::{AtomicBool, AtomicU64, Ordering::Relaxed}, Mutex}};

pub struct Limits { pub big_file: u64, pub big_dir: u64, pub dup_file: u64, pub dup_dir: u64 }
impl Default for Limits { fn default() -> Self { Self { big_file: 100 << 20, big_dir: 100 << 20, dup_file: 10 << 20, dup_dir: 50 << 20 } } }

#[derive(Clone)]
pub struct Entry { pub path: String, pub dir: bool, pub size: u64, pub files: u64, /** ostatnie użycie lub zmiana (FILETIME) */ pub used: i64,
    /// Kiedy ostatnio użyto większości zawartości (90% rozmiaru). Pojedyncze pliki gry bywają ruszane w tle.
    pub bulk: i64,
    /// Folder całej gry albo programu: proponujemy go tylko w całości.
    pub unit: bool }
pub struct Group { pub dir: bool, pub size: u64, pub copies: Vec<Entry> }
#[derive(Default)]
pub struct Found { pub entries: Vec<Entry>, pub groups: Vec<Group>, pub stopped: bool }

#[derive(Default)]
pub struct Progress { pub files: AtomicU64, pub done: AtomicU64, pub todo: AtomicU64, pub stop: AtomicBool }

pub struct Finder<'a> { pub paths: &'a AppPaths, pub limits: Limits, pub own_dir: String }

#[derive(Clone, Copy)]
struct Agg { size: u64, files: u64, used: i64, sig: u64, blocked: bool, nodup: bool, exe: bool, hist: Hist }
struct DirRec { e: Entry, sig: u64, nodup: bool }
#[derive(Default)]
struct Bag { big: Vec<Entry>, dups: Vec<Entry>, dirs: Vec<DirRec>, /** foldery z programami w środku: czy to zbiór wielu rzeczy */ exe: HashMap<String, bool> }

/// Granice wieku w dniach; hist[i] to bajty użyte od EDGES[i] do EDGES[i + 1] dni temu.
const EDGES: [i64; 24] = [0, 1, 3, 7, 14, 21, 30, 45, 60, 75, 90, 120, 150, 180, 240, 300, 365, 450, 550, 730, 1000, 1500, 2000, 3000];
type Hist = [u64; 24];
const DAY: i64 = 864_000_000_000;
fn bulk(h: &Hist, size: u64, now: i64, used: i64) -> i64 {
    let mut sum = 0;
    for (i, n) in h.iter().enumerate() { sum += n; if sum * 10 > size { return used.min(now - EDGES[i] * DAY); } }
    used
}

/// Zwykłe części gry lub programu, a nie osobne programy.
const PARTS: &[&str] = &["bin", "bin32", "bin64", "binaries", "x64", "x86", "win32", "win64", "windows", "system", "system32", "engine", "data", "content", "redist", "_redist",
    "redistributables", "_commonredist", "commonredist", "directx", "dotnet", "vcredist", "support", "__installer", "installer", "tools", "launcher", "crack", "update", "updates",
    "patch", "bonus", "extras", "lib", "libs", "plugins", "resources", "build", "out", "release", "debug", "dist", "target", "src", "game", "retail", "_retail_", "client", "server", "uninstall"];
/// Foldery ogólne: trzymają wiele niezwiązanych rzeczy, więc nigdy nie proponujemy ich w całości.
const GENERAL: &[&str] = &["gry", "gry pc", "games", "xboxgames", "steamlibrary", "steamapps", "common", "epic games", "gog games", "ea games", "origin games", "ubisoft", "ubisoft game launcher",
    "program files", "program files (x86)", "programs", "programy", "programatory", "pobrane", "downloads", "download", "torrents", "torrenty", "filmy", "movies", "seriale", "muzyka", "music", "mp3", "obrazy", "pictures",
    "images", "iso", "wideo", "videos", "książki", "dokumenty", "documents", "desktop", "pulpit", "stare", "stary dysk", "stare filmy", "old", "backup", "backups", "kopie", "kopia", "instalki", "sterowniki", "drivers", "source",
    "repos", "projekty", "projects", "trae_projects", "www", "htdocs", "users", "pliki luzem", "rozne", "różne", "saved games", "my games"];
/// Folder nazwany jak konto w Windows też zwykle trzyma wszystko naraz.
fn general(name: &str) -> bool {
    static USER: std::sync::OnceLock<String> = std::sync::OnceLock::new();
    GENERAL.contains(&name) || (!name.is_empty() && name == USER.get_or_init(|| std::env::var("USERNAME").unwrap_or_default().to_lowercase()))
}

const CLOUD: u32 = 0x0044_1000; // pliki trzymane w chmurze: ich odczyt oznaczałby pobieranie
const SYSTEM: u32 = 4;
/// Części programów: kopie są tam normalne, a ich usunięcie psuje program.
const PROGRAM_EXT: &[&str] = &[".dll", ".sys", ".pyd", ".lib", ".obj", ".pdb", ".so", ".node", ".mui", ".cab", ".msi", ".msp"];

fn low(p: &str) -> String { p.trim_end_matches('\\').to_lowercase() }
pub fn inside(child: &str, parent: &str) -> bool {
    let (c, p) = (low(child), low(parent));
    c.strip_prefix(p.as_str()).is_some_and(|r| r.is_empty() || r.starts_with('\\'))
}
fn overlap(a: &str, b: &str) -> bool { inside(a, b) || inside(b, a) }
fn h64(x: impl Hash) -> u64 { let mut h = DefaultHasher::new(); x.hash(&mut h); h.finish() }

impl Finder<'_> {
    /// Foldery systemowe i danych programów. Nie wchodzimy do nich, a folder, który je zawiera, nie jest do usunięcia.
    fn skip(&self, path: &str, name: &str) -> bool {
        if matches!(name, "$recycle.bin" | "system volume information" | "recovery" | "windowsapps" | "config.msi" | "$windows.~bt" | "$winreagent" | "msdownld.tmp") { return true; }
        let p = low(path); let drive = low(&self.paths.drive_str());
        ["windows", "program files", "program files (x86)", "programdata"].iter().any(|d| p == format!("{drive}\\{d}"))
            || p == low(&self.paths.profile.join("AppData").to_string_lossy()) || p == low(&self.paths.local.to_string_lossy()) || p == low(&self.paths.roaming.to_string_lossy())
            || (!self.own_dir.is_empty() && p == low(&self.own_dir))
    }

    fn walk(&self, dir: &[u16], root: bool, hide: bool, bag: &Mutex<Bag>, pr: &Progress) -> Agg {
        let mut a = Agg { size: 0, files: 0, used: 0, sig: 0, blocked: root, nodup: false, exe: false, hist: [0; 24] };
        let now = win::now();
        let mut direct = false;
        if pr.stop.load(Relaxed) { a.blocked = true; a.nodup = true; return a; }
        let (mut subs, mut parts, mut big, mut dups) = (vec![], vec![], vec![], vec![]);
        let ok = win::each(dir, |e| {
            let name = String::from_utf16_lossy(e.name).to_lowercase();
            if e.attr & win::DIR != 0 {
                if e.attr & win::LINK != 0 && e.attr & CLOUD == 0 { a.nodup = true; } else { subs.push((win::child(dir, e.name), name)); }
                return;
            }
            a.size += e.len; a.files += 1; a.used = a.used.max(e.used);
            let age = (now - e.used).max(0) / DAY;
            a.hist[EDGES.iter().rposition(|d| age >= *d).unwrap_or(0)] += e.len;
            direct |= name.ends_with(".exe");
            parts.push(h64((&name, e.len)));
            if e.attr & (CLOUD | win::LINK) != 0 { a.nodup = true; }
            if hide || e.attr & SYSTEM != 0 || e.len < self.limits.dup_file.min(self.limits.big_file) { return; }
            let f = Entry { path: win::show(&win::child(dir, e.name)), dir: false, size: e.len, files: 1, used: e.used, bulk: e.used, unit: false };
            if !self.paths.may_delete(&f.path) { return; }
            if e.len >= self.limits.dup_file && e.attr & (CLOUD | win::LINK) == 0 && !PROGRAM_EXT.iter().any(|x| name.ends_with(x)) { dups.push(f.clone()); }
            if e.len >= self.limits.big_file { big.push(f); }
        });
        pr.files.fetch_add(a.files, Relaxed);
        if !ok { a.blocked = true; a.nodup = true; }
        if !big.is_empty() || !dups.is_empty() { let mut b = bag.lock().unwrap(); b.big.append(&mut big); b.dups.append(&mut dups); }
        let kids: Vec<(Agg, u64, bool)> = subs.par_iter().map(|(p, n)| {
            let path = win::show(p);
            if self.skip(&path, n) { return (Agg { size: 0, files: 0, used: 0, sig: 0, blocked: true, nodup: true, exe: false, hist: [0; 24] }, 0, false); }
            let parent = path.rsplit('\\').nth(1).unwrap_or("").to_lowercase();
            let game = parent == "common" && path.to_lowercase().contains(r"\steamapps\common\");
            // Wnętrza gier, repozytoriów i bibliotek liczą się do rozmiaru, ale nie pokazujemy z nich pojedynczych pozycji.
            let hide_in = hide || matches!(n.as_str(), ".git" | ".svn" | ".claude" | ".ssh" | "node_modules" | "steamapps" | "vcpkg_installed");
            let mut k = self.walk(p, false, hide_in, bag, pr);
            if !self.paths.may_delete(&path) { k.blocked = true; }
            if !k.blocked && k.size >= self.limits.dup_dir.min(self.limits.big_dir) && (!hide_in || game) {
                let e = Entry { path, dir: true, size: k.size, files: k.files, used: k.used, bulk: bulk(&k.hist, k.size, now, k.used), unit: false };
                bag.lock().unwrap().dirs.push(DirRec { e, sig: k.sig, nodup: k.nodup || hide_in });
            }
            (k, h64(n), !PARTS.contains(&n.as_str()))
        }).collect();
        // Zbiór wielu rzeczy czy jedna gra? Osobne programy w podfolderach oznaczają zbiór.
        let own: Vec<&Agg> = kids.iter().filter(|k| k.0.exe && k.2).map(|k| &k.0).collect();
        let total: u64 = a.size + kids.iter().map(|k| k.0.size).sum::<u64>();
        a.exe = direct || kids.iter().any(|k| k.0.exe);
        let collection = match own.len() { 0 => false, 1 => !direct && own[0].size * 10 < total * 9, n => n >= if direct { 4 } else { 2 } };
        for (k, n, _) in kids {
            for (x, y) in a.hist.iter_mut().zip(k.hist) { *x += y; }
            a.size += k.size; a.files += k.files; a.used = a.used.max(k.used); a.blocked |= k.blocked; a.nodup |= k.nodup;
            parts.push(h64((n, k.sig, 1u8)));
        }
        parts.sort_unstable();
        a.sig = h64(&parts);
        if a.exe {
            let path = win::show(dir);
            let name = path.trim_end_matches('\\').rsplit('\\').next().unwrap_or("").to_lowercase();
            let many = root || collection || general(&name) || !self.paths.may_delete(&path);
            bag.lock().unwrap().exe.insert(low(&path), many);
        }
        a
    }

    pub fn find(&self, roots: &[String], pr: &Progress) -> Found {
        let bag = Mutex::new(Bag::default());
        roots.par_iter().for_each(|r| { self.walk(&win::long(Path::new(r)), true, false, &bag, pr); });
        let mut bag = bag.into_inner().unwrap();
        // Części gry lub programu znikają z list, zostaje tylko jego cały folder.
        let place = |p: &str| place(p, roots, &bag.exe);
        bag.big.retain(|e| place(&e.path) != Place::Part);
        bag.dups.retain(|e| place(&e.path) != Place::Part);
        bag.dirs.retain_mut(|d| { let p = place(&d.e.path); d.e.unit = p == Place::Unit; p != Place::Part });
        let many: HashSet<String> = bag.dirs.iter().filter(|d| {
            let l = low(&d.e.path); bag.exe.get(&l).copied().unwrap_or(false) || general(l.rsplit('\\').next().unwrap_or(""))
        }).map(|d| low(&d.e.path)).collect();
        let mut out = Found::default();
        // Duplikaty folderów: ta sama struktura, nazwy i rozmiary, potem próbki zawartości.
        let mut by: HashMap<(u64, u64), Vec<&DirRec>> = HashMap::new();
        for d in bag.dirs.iter().filter(|d| !d.nodup && d.e.size >= self.limits.dup_dir) { by.entry((d.e.size, d.sig)).or_default().push(d); }
        by.retain(|_, v| v.len() > 1);
        let twin: HashSet<String> = by.values().flatten().map(|d| low(&d.e.path)).collect();
        // Podfoldery zduplikowanego folderu są już w nim zawarte.
        by.retain(|_, v| !v.iter().all(|d| d.e.path.rsplit_once('\\').is_some_and(|(p, _)| twin.contains(&low(p)))));
        let dir_list: Vec<&Entry> = by.values().flatten().map(|d| &d.e).collect();
        let mut sizes: HashMap<u64, u32> = HashMap::new();
        for f in &bag.dups { *sizes.entry(f.size).or_default() += 1; }
        let files: Vec<&Entry> = bag.dups.iter().filter(|f| sizes[&f.size] > 1).collect();
        pr.todo.store((dir_list.len() + files.len()) as u64, Relaxed);
        let hd = self.sample(&dir_list, roots, pr, |e| dir_sample(&e.path));
        let hf = self.sample(&files, roots, pr, |e| file_sample(&e.path, e.size, &[1]));
        let mut second: HashMap<(u64, u64), Vec<&Entry>> = HashMap::new();
        for f in &files { if let Some(h) = hf.get(&f.path) { second.entry((f.size, h.0)).or_default().push(f); } }
        let files: Vec<&Entry> = second.into_values().filter(|v| v.len() > 1).flatten().collect();
        pr.todo.fetch_add(files.len() as u64, Relaxed);
        let hf = self.sample(&files, roots, pr, |e| file_sample(&e.path, e.size, &[0, 1, 2]));

        for (k, v) in &by {
            let mut m: HashMap<u64, Vec<Entry>> = HashMap::new();
            for d in v { if let Some(h) = hd.get(&d.e.path) { m.entry(h.0).or_default().push(d.e.clone()); } }
            for c in m.into_values().filter(|c| c.len() > 1) { out.groups.push(Group { dir: true, size: k.0, copies: c }); }
        }
        // Najpierw kolejność kopii, potem lista kopii, których plików nie powtarzamy osobno.
        for g in &mut out.groups { g.copies.sort_by(|a, b| a.path.len().cmp(&b.path.len()).then(a.path.cmp(&b.path))); }
        let extra: Vec<String> = out.groups.iter().flat_map(|g| g.copies[1..].iter().map(|c| c.path.clone())).collect();
        let mut m: HashMap<(u64, u64), Vec<(&Entry, u64)>> = HashMap::new();
        for f in &files { if let Some(h) = hf.get(&f.path) { m.entry((f.size, h.0)).or_default().push((f, h.1)); } }
        for ((size, _), v) in m {
            let mut ids = HashSet::new();
            // Twarde linki to jeden plik pod kilkoma nazwami, więc usunięcie jednej niczego nie zwalnia.
            let c: Vec<Entry> = v.into_iter().filter(|(e, id)| ids.insert(*id) && !extra.iter().any(|x| inside(&e.path, x))).map(|(e, _)| e.clone()).collect();
            if c.len() > 1 { out.groups.push(Group { dir: false, size, copies: c }); }
        }
        for g in &mut out.groups { g.copies.sort_by(|a, b| a.path.len().cmp(&b.path.len()).then(a.path.cmp(&b.path))); }
        out.groups.sort_by_key(|g| std::cmp::Reverse(g.size * (g.copies.len() as u64 - 1)));
        out.entries = bag.dirs.into_iter().filter(|d| d.e.size >= self.limits.big_dir && !many.contains(&low(&d.e.path))).map(|d| d.e).chain(bag.big).collect();
        out.entries.sort_by_key(|e| std::cmp::Reverse(e.size));
        out.stopped = pr.stop.load(Relaxed);
        out
    }

    /// Każdy dysk osobno; dysk talerzowy jednym wątkiem i po kolei, żeby głowica nie skakała.
    fn sample(&self, list: &[&Entry], roots: &[String], pr: &Progress, f: impl Fn(&Entry) -> Option<(u64, u64)> + Sync) -> HashMap<String, (u64, u64)> {
        let out = Mutex::new(HashMap::new());
        let one = |e: &Entry| {
            if pr.stop.load(Relaxed) { return; }
            if let Some(h) = f(e) { out.lock().unwrap().insert(e.path.clone(), h); }
            pr.done.fetch_add(1, Relaxed);
        };
        std::thread::scope(|s| for r in roots {
            let mut mine: Vec<&Entry> = list.iter().copied().filter(|e| inside(&e.path, r)).collect();
            mine.sort_by(|a, b| a.path.cmp(&b.path));
            let one = &one;
            s.spawn(move || if win::spinning(r) { mine.iter().for_each(|e| one(e)) } else { mine.par_iter().for_each(|e| one(e)) });
        });
        out.into_inner().unwrap()
    }

    /// Przenosi wybrane pozycje (ścieżka, czy wybrana jako duplikat) do Kosza. Duplikat tylko wtedy, gdy pełne porównanie potwierdzi, że druga kopia zostaje.
    pub fn recycle(&self, found: &Found, picked: &[(String, bool)], cs: &[Counters], hwnd: isize, mut step: impl FnMut(usize)) -> Vec<Result<(), String>> {
        let set: HashSet<String> = picked.iter().map(|p| low(&p.0)).collect();
        picked.iter().enumerate().map(|(i, (p, dup))| {
            step(i);
            let c = &cs[i];
            if c.stop.load(Relaxed) { return Err(tr!("zatrzymano")); }
            let group = found.groups.iter().find(|g| g.copies.iter().any(|e| low(&e.path) == low(p)));
            let single = found.entries.iter().find(|e| low(&e.path) == low(p));
            let Some(rec) = single.or(group.and_then(|g| g.copies.iter().find(|e| low(&e.path) == low(p)))) else { return Err(tr!("nie ma tej pozycji w wynikach analizy").into()) };
            if !self.paths.may_delete(p) { return Err(tr!("miejsce chronione").into()); }
            if set.iter().any(|s| *s != low(p) && inside(p, s)) { return Ok(()); } // zniknie razem z zaznaczonym folderem
            let now = measure_used(p).ok_or(tr!("nie ma już tej pozycji albo brak dostępu"))?;
            // Pliki całej gry bywają odczytywane w tle, więc dla niej liczy się tylko rozmiar.
            if now.0 != rec.size || (!rec.unit && now.1 > rec.used) { return Err(tr!("zmieniło się od czasu analizy").into()); }
            if *dup {
                let g = group.ok_or(tr!("nie ma tej pozycji wśród duplikatów"))?;
                let mut same = false;
                for k in g.copies.iter().filter(|k| !picked.iter().any(|s| overlap(&k.path, &s.0))) {
                    if equal(p, &k.path, g.dir, c) { same = true; break; }
                }
                if c.stop.load(Relaxed) { return Err(tr!("zatrzymano")); }
                if !same { return Err(tr!("nie potwierdziłem, że zostaje druga taka sama kopia").into()); }
            }
            win::recycle(p, hwnd)?;
            c.freed.fetch_add(rec.size, Relaxed); c.deleted.fetch_add(rec.files, Relaxed);
            Ok(())
        }).collect()
    }
}

#[derive(PartialEq, Clone, Copy)]
enum Place { Free, Unit, Part }
/// Schodzi od dysku w dół: pierwszy folder z programem, który nie jest zbiorem wielu rzeczy, to cała gra lub program.
fn place(path: &str, roots: &[String], exe: &HashMap<String, bool>) -> Place {
    let Some(r) = roots.iter().find(|r| inside(path, r)) else { return Place::Free };
    let (p, mut at) = (low(path), low(r).len());
    while at < p.len() {
        at = p[at + 1..].find('\\').map_or(p.len(), |i| at + 1 + i);
        match exe.get(&p[..at]) {
            None => return Place::Free,
            Some(true) => {}
            Some(false) => return if at == p.len() { Place::Unit } else { Place::Part },
        }
    }
    Place::Free
}

/// (rozmiar, ostatnie użycie) pliku albo całego folderu.
fn measure_used(p: &str) -> Option<(u64, i64)> {
    let w = win::long(Path::new(p));
    let (a, len, used) = win::stat_used(&w)?;
    if a & win::LINK != 0 && a & CLOUD == 0 { return None; }
    if a & win::DIR == 0 { return Some((len, used)); }
    let mut t = (0, 0);
    for f in tree(&w)? { t.0 += f.1; t.1 = t.1.max(f.2); }
    Some(t)
}
/// Wszystkie pliki folderu: (ścieżka względna, rozmiar, użycie). None, gdy czegoś nie da się odczytać.
fn tree(root: &[u16]) -> Option<Vec<(Vec<u16>, u64, i64)>> {
    let (mut out, mut stack) = (vec![], vec![root.to_vec()]);
    while let Some(d) = stack.pop() {
        if !win::each(&d, |e| {
            let p = win::child(&d, e.name);
            if e.attr & win::DIR == 0 { out.push((p[root.len()..].to_vec(), e.len, e.used)); }
            else if e.attr & win::LINK == 0 || e.attr & CLOUD != 0 { stack.push(p); }
        }) { return None; }
    }
    Some(out)
}
fn read_full(f: &std::fs::File, buf: &mut [u8], mut off: u64) -> std::io::Result<usize> {
    let mut n = 0;
    while n < buf.len() { match f.seek_read(&mut buf[n..], off)? { 0 => break, r => { n += r; off += r as u64; } } }
    Ok(n)
}
fn sample_file(w: &[u16], size: u64, at: &[u64]) -> Option<(u64, u64)> {
    let f = win::open_quiet(w)?;
    let mut h = DefaultHasher::new();
    let mut b = vec![0u8; 65536];
    for k in at {
        let n = read_full(&f, &mut b, size.saturating_sub(65536) / 2 * k).ok()?;
        h.write(&b[..n]);
    }
    Some((h.finish(), win::file_id(&f)?))
}
fn file_sample(p: &str, size: u64, at: &[u64]) -> Option<(u64, u64)> { sample_file(&win::long(Path::new(p)), size, at) }
fn dir_sample(p: &str) -> Option<(u64, u64)> {
    let root = win::long(Path::new(p));
    let mut t = tree(&root)?;
    t.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
    let mut h = DefaultHasher::new();
    for (rel, size, _) in t.iter().take(8) {
        let mut w = root.clone(); w.extend_from_slice(rel);
        h.write_u64(sample_file(&w, *size, &[1])?.0);
    }
    Some((h.finish(), 0))
}
/// Pełne porównanie bajt po bajcie.
fn equal(a: &str, b: &str, dir: bool, c: &Counters) -> bool {
    let (a, b) = (win::long(Path::new(a)), win::long(Path::new(b)));
    if !dir { return equal_file(&a, &b, c); }
    let (Some(mut x), Some(mut y)) = (tree(&a), tree(&b)) else { return false };
    if x.is_empty() || x.len() != y.len() { return false; }
    let key = |v: &Vec<u16>| String::from_utf16_lossy(v).to_lowercase();
    x.sort_by_cached_key(|f| key(&f.0)); y.sort_by_cached_key(|f| key(&f.0));
    if x.iter().zip(&y).any(|(f, g)| f.1 != g.1 || key(&f.0) != key(&g.0)) { return false; }
    x.iter().zip(&y).all(|(f, g)| equal_file(&[&a[..], &f.0].concat(), &[&b[..], &g.0].concat(), c))
}
fn equal_file(a: &[u16], b: &[u16], c: &Counters) -> bool {
    let (Some(f), Some(g)) = (win::open_quiet(a), win::open_quiet(b)) else { return false };
    let (Ok(m), Ok(n)) = (f.metadata(), g.metadata()) else { return false };
    if m.len() != n.len() || (m.len() > 0 && win::file_id(&f) == win::file_id(&g)) { return false; }
    let cap = (m.len().clamp(1, 8 << 20)) as usize;
    let (mut x, mut y, mut off) = (vec![0u8; cap], vec![0u8; cap], 0u64);
    while off < m.len() {
        if c.stop.load(Relaxed) { return false; }
        let (Ok(i), Ok(j)) = (read_full(&f, &mut x, off), read_full(&g, &mut y, off)) else { return false };
        if i == 0 || i != j || x[..i] != y[..i] { return false; }
        off += i as u64;
        c.checked.fetch_add(i as u64, Relaxed);
    }
    true
}
