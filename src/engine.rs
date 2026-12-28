//! Analiza (tylko odczyt) i usuwanie, oba wielowątkowe.
use crate::tr;
use crate::{catalog, paths::AppPaths, win::{self, Del}};
use rayon::prelude::*;
use std::{collections::HashSet, path::PathBuf, sync::atomic::{AtomicBool, AtomicU64, Ordering::Relaxed}};

const HOUR: i64 = 36_000_000_000;

#[derive(Clone)]
pub struct Target {
    pub path: PathBuf,
    /// true: usuń zawartość, a folder zostaw. false: usuń samą pozycję.
    pub contents: bool,
    /// Pozycje młodsze niż tyle godzin zostają (0 = bez limitu).
    pub min_age: i64,
    /// Nazwy (małymi literami), które zostają.
    pub exclude: Vec<String>,
}

#[derive(Clone)]
pub struct Item {
    pub group: &'static str, pub name: String, pub desc: String,
    /// Zaznaczane domyślnie. W pozostałych przypadkach decyduje użytkownik.
    pub safe: bool, pub admin: bool,
    /// Kosz na tym dysku.
    pub bin: Option<String>,
    /// Programy, które muszą być zamknięte (małymi literami, bez .exe).
    pub procs: Vec<&'static str>,
    pub targets: Vec<Target>,
    pub size: u64, pub files: u64,
    pub top: Vec<(String, u64)>,
}

#[derive(Clone, Copy)]
pub struct Measured { pub size: u64, pub files: u64, pub newest: i64, pub complete: bool }
impl Measured {
    fn add(self, o: Self) -> Self {
        Self { size: self.size + o.size, files: self.files + o.files, newest: self.newest.max(o.newest), complete: self.complete && o.complete }
    }
}

pub fn measure(p: &[u16]) -> Measured {
    match win::stat(p) {
        None => Measured { size: 0, files: 0, newest: i64::MAX, complete: false },
        Some((a, _, t)) if a & win::DIR != 0 && a & win::LINK != 0 => Measured { size: 0, files: 1, newest: t, complete: true },
        Some((a, len, t)) if a & win::DIR == 0 => Measured { size: len, files: 1, newest: t, complete: true },
        Some((_, _, t)) => { let m = measure_dir(p); Measured { newest: m.newest.max(t), ..m } }
    }
}
fn measure_dir(dir: &[u16]) -> Measured {
    let mut m = Measured { size: 0, files: 0, newest: 0, complete: true };
    let mut subs = Vec::new();
    m.complete = win::each(dir, |e| {
        m.newest = m.newest.max(e.newest);
        if e.attr & win::DIR == 0 { m.size += e.len; m.files += 1; }
        else if e.attr & win::LINK == 0 { subs.push(win::child(dir, e.name)); }
    });
    match subs.len() {
        0 => m,
        1 => m.add(measure_dir(&subs[0])),
        _ => subs.par_iter().map(|s| measure_dir(s)).reduce(|| Measured { size: 0, files: 0, newest: 0, complete: true }, Measured::add).add(m),
    }
}

#[derive(Default)]
pub struct Counters { pub freed: AtomicU64, pub deleted: AtomicU64, pub failed: AtomicU64, pub checked: AtomicU64, pub stop: AtomicBool }

pub struct Engine { pub paths: AppPaths }

impl Engine {
    /// Konkretne pozycje do usunięcia. Liczone przy analizie i jeszcze raz tuż przed usuwaniem.
    pub fn expand(&self, t: &Target) -> Vec<(Vec<u16>, Measured)> {
        let root = win::long(&t.path);
        let Some((attr, _, _)) = win::stat(&root) else { return vec![] };
        let mut list = Vec::new();
        if !t.contents { list.push(root); }
        else {
            if attr & win::LINK != 0 || attr & win::DIR == 0 { return vec![]; }
            win::each(&root, |e| {
                let n = String::from_utf16_lossy(e.name).to_lowercase();
                if !t.exclude.contains(&n) { list.push(win::child(&root, e.name)); }
            });
        }
        let cutoff = win::now() - t.min_age * HOUR;
        list.into_par_iter().filter_map(|p| {
            if !self.paths.may_delete(&win::show(&p)) { return None; }
            let m = measure(&p);
            // Świeże albo nie w pełni odczytane pozycje zostają, gdy obowiązuje limit wieku.
            if t.min_age > 0 && (!m.complete || m.newest > cutoff) { return None; }
            Some((p, m))
        }).collect()
    }

    fn scan(&self, it: &mut Item) {
        if let Some(d) = &it.bin { (it.size, it.files) = win::bin_size(d); return; }
        let mut all: Vec<_> = it.targets.par_iter().flat_map(|t| self.expand(t)).collect();
        it.size = all.iter().map(|x| x.1.size).sum();
        it.files = all.iter().map(|x| x.1.files).sum();
        all.sort_unstable_by_key(|x| std::cmp::Reverse(x.1.size));
        it.top = all.iter().take(6).map(|x| (win::show(&x.0), x.1.size)).collect();
    }

    /// Niczego nie zmienia na dysku.
    pub fn analyze(&self) -> Vec<Item> {
        let mut items = catalog::build(&self.paths);
        items.par_iter_mut().for_each(|i| self.scan(i));
        items.retain(|i| i.size > 0);
        items
    }

    pub fn running(it: &Item, procs: &HashSet<String>) -> Vec<&'static str> {
        it.procs.iter().copied().filter(|p| procs.contains(*p)).collect()
    }

    /// Err = pozycja pominięta w całości, z podanym powodem.
    pub fn clean(&self, it: &Item, c: &Counters) -> Result<(), String> {
        let run = Self::running(it, &win::processes());
        if !run.is_empty() { return Err(tr!("działa program: {1}", run.join(", "))); }
        if c.stop.load(Relaxed) { return Ok(()); }
        if let Some(d) = &it.bin {
            let (s, n) = win::bin_size(d);
            if !win::bin_empty(d) { return Err(tr!("nie udało się opróżnić Kosza").into()); }
            c.freed.fetch_add(s, Relaxed); c.deleted.fetch_add(n, Relaxed);
            return Ok(());
        }
        for t in &it.targets {
            self.expand(t).par_iter().for_each(|(p, _)| self.delete(p, c));
        }
        Ok(())
    }

    fn delete(&self, p: &[u16], c: &Counters) {
        if c.stop.load(Relaxed) { return; }
        match win::stat(p) {
            None => {}
            Some((a, _, _)) if a & win::DIR != 0 && a & win::LINK != 0 => self.link(p, c),
            Some((a, len, _)) if a & win::DIR == 0 => self.file(p, if a & win::LINK != 0 { 0 } else { len }, c),
            Some(_) => self.dir(p, c),
        }
    }
    fn link(&self, p: &[u16], c: &Counters) {
        if self.paths.may_delete(&win::show(p)) && matches!(win::delete_dir(p), Del::Failed) { c.failed.fetch_add(1, Relaxed); }
    }
    fn file(&self, p: &[u16], len: u64, c: &Counters) {
        if c.stop.load(Relaxed) || !self.paths.may_delete(&win::show(p)) { return; }
        match win::delete_file(p) {
            Del::Ok => { c.freed.fetch_add(len, Relaxed); c.deleted.fetch_add(1, Relaxed); }
            Del::Gone => {}
            Del::Failed => { c.failed.fetch_add(1, Relaxed); }
        }
    }
    fn dir(&self, d: &[u16], c: &Counters) {
        if c.stop.load(Relaxed) || !self.paths.may_delete(&win::show(d)) { return; }
        let (mut dirs, mut links, mut files) = (vec![], vec![], vec![]);
        win::each(d, |e| {
            let p = win::child(d, e.name);
            match (e.attr & win::DIR != 0, e.attr & win::LINK != 0) {
                (true, false) => dirs.push(p),
                (true, true) => links.push(p),
                (false, l) => files.push((p, if l { 0 } else { e.len })),
            }
        });
        links.iter().for_each(|p| self.link(p, c));
        rayon::join(|| files.par_iter().with_min_len(8).for_each(|(p, n)| self.file(p, *n, c)), || dirs.par_iter().for_each(|p| self.dir(p, c)));
        // Gdy w środku coś zostało, bo jest używane, folder też zostaje.
        if !c.stop.load(Relaxed) { win::delete_dir(d); }
    }
}
