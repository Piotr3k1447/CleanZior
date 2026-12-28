#![windows_subsystem = "windows"]
use cleaner_core::{ai_brain::{self, Memory}, usage::{self, Usage, RARE_DAYS, DAY}, desktop::{self, Dirs, Icon as Item3, Screen, View}, deskview, engine::{Counters, Engine, Item}, lang, tr, finder::{inside, Finder, Found, Progress}, install::{Place, QUIET, UNINSTALL}, paths::AppPaths, registry::{Leftover, Registry}, safemode, startup, update, win, NAME};
use serde_json::{json, Value};
use std::{collections::{HashMap, HashSet}, path::PathBuf, os::windows::process::CommandExt, process::Command, sync::{atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering::*}, Arc, Mutex}, thread, time::{Duration, Instant}};
use tao::{dpi::LogicalSize, event::{Event, WindowEvent}, event_loop::{ControlFlow, EventLoopBuilder, EventLoopProxy}, platform::windows::{IconExtWindows, WindowExtWindows}, window::{Icon, Theme, WindowBuilder}};
use wry::{WebContext, WebViewBuilder};

enum Msg { Js(Value), Exit }
const ASK_SAFE: &str = "--zapytaj-tryb-awaryjny";
const ASK_REG: &str = "--rejestr";

struct State {
    eng: Engine,
    items: Mutex<Vec<Item>>,
    busy: AtomicBool,
    run: Mutex<Option<Arc<Vec<Counters>>>>,
    out: EventLoopProxy<Msg>,
    drives: Vec<(String, String)>,
    found: Mutex<Found>,
    finding: Mutex<Option<Arc<Progress>>>,
    hwnd: isize,
    /** strona okna wczytała się i działa */ ready: AtomicBool,
    ask_safe: AtomicBool,
    ask_reg: AtomicBool,
    reg: Registry,
    backup: Mutex<Option<PathBuf>>,
    /** skąd brać ikony autostartu, w kolejności listy */ starts: Mutex<Vec<Option<String>>>, /** programy z menu Start */ apps: std::sync::OnceLock<Vec<(String, String)>>,
    /** ostatnio odczytany pulpit */ desk: Mutex<Option<(Vec<Item3>, Screen)>>,
    view: Box<dyn View + Send + Sync>,
    dirs: Dirs,
    fake: bool,
    /** odkąd Windows prowadzi historię uruchomień */ since: Mutex<Option<i64>>,
    release: Mutex<Option<update::Release>>,
    /** pobieranie aktualizacji zatrzymane */ halt: AtomicBool,
    /** zdarzenie, na które czeka poprzednia wersja */ hello: Mutex<Option<String>>,
}

fn js_reg(v: &[Leftover]) -> Value {
    json!(v.iter().map(|l| json!({"key": l.key, "value": l.value, "what": l.what, "label": l.label, "size": l.size, "admin": l.admin})).collect::<Vec<_>>())
}

/// Wybór z okna: kategorie, foldery i rzeczy do usunięcia z pulpitu.
struct Choice { cats: HashMap<String, String>, modes: HashMap<String, bool>, remove: HashSet<String>, layout: desktop::Layout, stay: HashMap<String, bool>, /** wybrana propozycja ai_brain */ idea: Option<String>, /** kategorie przeciągnięte ręcznie */ moved: HashSet<String>, /** układ domyślny: bez zapisanych decyzji */ fresh: bool }
fn choice(v: &Value) -> Choice {
    Choice { cats: v["cats"].as_object().into_iter().flatten().filter_map(|(k, x)| Some((k.clone(), x.as_str()?.to_owned()))).collect(),
        modes: v["modes"].as_object().into_iter().flatten().filter_map(|(k, x)| Some((k.clone(), x.as_bool()?))).collect(),
        remove: v["remove"].as_array().into_iter().flatten().filter_map(|x| x.as_str().map(str::to_owned)).collect(),
        layout: desktop::Layout::read(&v["layout"]),
        stay: v["stay"].as_object().into_iter().flatten().filter_map(|(k, x)| Some((k.clone(), x.as_bool()?))).collect(),
        idea: v["idea"].as_str().map(str::to_owned),
        fresh: v["fresh"] == true,
        moved: v["moved"].as_array().into_iter().flatten().filter_map(|x| x.as_str().map(str::to_owned)).collect() }
}

fn js_found(f: &Found, ms: u64) -> Value {
    let t = |u: i64| (u - 116_444_736_000_000_000) / 10_000;
    json!({"type": "found", "ms": ms, "stopped": f.stopped, "more": f.groups.len().saturating_sub(300),
        "entries": f.entries.iter().take(6000).map(|e| json!([e.path, e.dir, e.size, e.files, t(e.used), t(e.bulk), e.unit])).collect::<Vec<_>>(),
        "groups": f.groups.iter().take(300).map(|g| json!([g.dir, g.size, g.copies.iter().map(|c| json!([c.path, t(c.used)])).collect::<Vec<_>>()])).collect::<Vec<_>>()})
}

impl State {
    fn send(&self, v: Value) { let _ = self.out.send_event(Msg::Js(v)); }
    fn disk(&self) -> Value { let (t, f) = win::disk(&self.eng.paths.drive_str()); json!({"total": t, "free": f}) }

    fn drives(&self) -> Value {
        json!(self.drives.iter().map(|(d, l)| { let (t, f) = win::disk(d); json!({"path": d, "label": l, "total": t, "free": f}) }).collect::<Vec<_>>())
    }
    fn finder(&self) -> Finder<'_> {
        let own = std::env::current_exe().ok().and_then(|e| e.parent().map(|p| p.to_string_lossy().into_owned())).unwrap_or_default();
        Finder { paths: &self.eng.paths, limits: Default::default(), own_dir: own }
    }

    fn find(&self, roots: Vec<String>) {
        let roots: Vec<String> = roots.into_iter().filter(|r| self.drives.iter().any(|d| d.0 == *r)).collect();
        let pr = Arc::new(Progress::default());
        *self.finding.lock().unwrap() = Some(pr.clone());
        let t = Instant::now();
        let finished = AtomicBool::new(false);
        let found = thread::scope(|sc| {
            sc.spawn(|| while !finished.load(Relaxed) {
                self.send(json!({"type": "finding", "files": pr.files.load(Relaxed), "done": pr.done.load(Relaxed), "todo": pr.todo.load(Relaxed)}));
                thread::sleep(Duration::from_millis(100));
            });
            let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| self.finder().find(&roots, &pr)));
            finished.store(true, Relaxed);
            r
        });
        *self.finding.lock().unwrap() = None;
        let Ok(found) = found else { self.send(json!({"type": "error"})); return };
        self.send(js_found(&found, t.elapsed().as_millis() as u64));
        *self.found.lock().unwrap() = found;
    }

    /// Przenosi zaznaczone pliki i foldery do Kosza.
    fn recycle(&self, picks: Vec<(String, bool)>) {
        let cs: Arc<Vec<Counters>> = Arc::new(picks.iter().map(|_| Counters::default()).collect());
        *self.run.lock().unwrap() = Some(cs.clone());
        let t = Instant::now();
        let finished = AtomicBool::new(false);
        let current = AtomicUsize::new(0);
        let total = |f: fn(&Counters) -> u64| cs.iter().map(f).sum::<u64>();
        let mut found = self.found.lock().unwrap();
        let res = thread::scope(|sc| {
            sc.spawn(|| while !finished.load(Relaxed) {
                let n = current.load(Relaxed);
                self.send(json!({"type": "progress", "freed": total(|c| c.freed.load(Relaxed)), "files": total(|c| c.deleted.load(Relaxed)), "checked": total(|c| c.checked.load(Relaxed)),
                    "index": n, "count": picks.len(), "name": picks[n].0}));
                thread::sleep(Duration::from_millis(100));
            });
            let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| self.finder().recycle(&found, &picks, &cs, self.hwnd, |n| current.store(n, Relaxed))));
            finished.store(true, Relaxed);
            r
        });
        *self.run.lock().unwrap() = None;
        let Ok(res) = res else { self.send(json!({"type": "error"})); return };
        let gone: Vec<&String> = picks.iter().zip(&res).filter(|(_, r)| r.is_ok()).map(|(p, _)| &p.0).collect();
        for g in &gone {
            let Some(e) = found.entries.iter().find(|e| e.path == **g).cloned() else { continue };
            for p in found.entries.iter_mut().filter(|p| p.dir && p.path != e.path && inside(&e.path, &p.path)) { p.size = p.size.saturating_sub(e.size); p.files = p.files.saturating_sub(e.files); }
        }
        found.entries.retain(|e| !gone.iter().any(|g| inside(&e.path, g)));
        for g in &mut found.groups { g.copies.retain(|c| !gone.iter().any(|x| inside(&c.path, x) || inside(x, &c.path))); }
        found.groups.retain(|g| g.copies.len() > 1);
        let paths: Vec<String> = gone.iter().map(|g| g.to_string()).collect();
        self.send(js_found(&found, 0));
        let reg = self.leftovers(paths);
        let results: Vec<Value> = picks.iter().zip(&res).zip(cs.iter()).map(|((p, r), c)| json!({"name": p.0, "freed": c.freed.load(Relaxed), "failed": 0, "skipped": r.as_ref().err()})).collect();
        self.send(json!({"type": "done", "moved": true, "results": results, "freed": total(|c| c.freed.load(Relaxed)), "files": total(|c| c.deleted.load(Relaxed)),
            "registry": reg, "stopped": cs.iter().any(|c| c.stop.load(Relaxed)), "ms": t.elapsed().as_millis() as u64, "disk": self.disk()}));
    }

    /// Po starcie: porządki po poprzedniej aktualizacji i pytanie GitHuba o nowszą wersję.
    fn updates(self: &Arc<Self>) {
        let after = self.hello.lock().unwrap().take();
        if let Some(name) = &after { update::started(name); self.send(json!({"type": "updated", "version": env!("CARGO_PKG_VERSION")})); }
        let s = self.clone();
        thread::spawn(move || {
            if let Ok(exe) = std::env::current_exe() {
                if after.is_some() { if let Some(p) = Place::real() { p.refresh(&exe); } }
                let old = update::old_file(&exe);
                for _ in 0..20 { if !old.exists() || std::fs::remove_file(&old).is_ok() { break; } thread::sleep(Duration::from_millis(500)); }
            }
            if s.fake && std::env::var_os("CLEANER_TEST_API").is_none() { return; }
            if let Some(r) = update::check(env!("CARGO_PKG_VERSION")) {
                s.send(json!({"type": "update", "version": r.version, "notes": r.notes, "size": r.size}));
                *s.release.lock().unwrap() = Some(r);
            }
        });
    }
    fn update(&self) {
        let Some(r) = self.release.lock().unwrap().clone() else { return };
        self.halt.store(false, Relaxed);
        let (done, finished) = (AtomicU64::new(0), AtomicBool::new(false));
        let got = thread::scope(|sc| {
            sc.spawn(|| while !finished.load(Relaxed) { self.send(json!({"type": "downloading", "done": done.load(Relaxed), "size": r.size})); thread::sleep(Duration::from_millis(100)); });
            let b = update::download(&r, &done, &self.halt); finished.store(true, Relaxed); b
        });
        let res = got.and_then(|b| { self.send(json!({"type": "starting"})); let exe = std::env::current_exe().map_err(|e| e.to_string())?; update::install(&exe, &b, 40_000) });
        match res { Ok(()) => { let _ = self.out.send_event(Msg::Exit); } Err(e) => self.send(json!({"type": "updatefail", "error": e})) }
    }

    fn read_desk(&self) -> Result<(Vec<Item3>, Screen), String> {
        let raw = self.view.list()?;
        #[cfg(debug_assertions)]
        let screen = if self.fake { desktop::Fake::screen() } else { deskview::screen(&raw)? };
        #[cfg(not(debug_assertions))]
        let screen = deskview::screen(&raw)?;
        let games = if self.fake { HashSet::new() } else { deskview::games() };
        let mut icons = self.dirs.icons(raw, deskview::link, &games, &self.dirs.prefs());
        let (now, running) = (win::now_unix(), deskview::running());
        let u = if self.fake { let mut u = Usage::default(); u.steam.insert("65540".into(), now - 200 * DAY); u } else { Usage::read() };
        for i in icons.iter_mut().filter(|i| i.link.is_some()) { (i.last, i.uses) = u.of(i, &running, now); i.rare = i.last.is_some_and(|t| now - t > RARE_DAYS * DAY); }
        *self.since.lock().unwrap() = u.since;
        if icons.iter().any(|i| i.dir) {
            use rayon::prelude::*;
            icons.par_iter_mut().filter(|i| i.dir).for_each(|i| { i.last = usage::touched(std::path::Path::new(&i.path)); i.rare = i.last.is_some_and(|t| now - t > RARE_DAYS * DAY); });
            let mut links = if self.fake { vec![] } else { deskview::menu_links() };
            links.extend(icons.iter().filter(|i| !i.broken).filter_map(|i| Some((i.name.clone(), i.link.clone()?))));
            for i in icons.iter_mut().filter(|i| i.dir) { i.hold = desktop::hold(&i.path, &running, &links); }
        }
        Ok((icons, screen))
    }
    fn js_backups(&self) -> Value { json!(self.dirs.backups().iter().map(|b| json!({"id": b.id, "moved": b.moves.len(), "removed": b.removed.iter().map(|r| &r.0).collect::<Vec<_>>()})).collect::<Vec<_>>()) }
    /// Odczytuje pulpit i pokazuje go w oknie. Niczego nie zmienia.
    fn desk(&self, note: Value) {
        let (icons, s) = match self.read_desk() { Ok(d) => d, Err(e) => { self.send(json!({"type": "desk", "error": e, "note": note})); return } };
        let list: Vec<Value> = icons.iter().map(|i| json!({"path": i.path, "name": i.name, "x": i.x, "y": i.y, "cat": i.cat, "own": i.own, "public": i.public, "broken": i.broken, "dup": i.dup, "dir": i.dir, "hold": i.hold, "stay": i.stays(), "last": i.last, "rare": i.rare, "tuck": i.tucked(), "born": std::fs::metadata(&i.path).and_then(|m| m.created()).ok().and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map(|d| d.as_secs()), "target": i.link.as_ref().map(|l| &l.target)})).collect();
        // ai_brain liczy na tym samym, co zobaczy użytkownik: zaznaczone zepsute i podwójne skróty znikają.
        let gone: HashSet<String> = icons.iter().filter(|i| (i.broken || i.dup.is_some()) && (i.own || i.public && win::is_admin())).map(|i| i.path.clone()).collect();
        let mem = Memory::load(&self.dirs.store);
        let (prefs, dirs) = (self.dirs.prefs(), self.dirs.folders());
        let own = if prefs.layout.cats.is_empty() && prefs.layout.icons.is_empty() { vec![] } else { desktop::plan(&icons, &prefs.modes, &gone, &prefs.layout, &s, &dirs).cells };
        let mut ideas = ai_brain::distinct(ai_brain::propose(&icons, &prefs.modes, &gone, &s, &dirs, &mem, win::now_unix()), &own);
        // Ostatni układ ma swoją kartę, więc przy wielu propozycjach „Jak teraz” już nic nie wnosi.
        if !own.is_empty() && ideas.len() > 5 { ideas.retain(|i| i.id != "teraz"); }
        let ideas: Vec<Value> = ideas.into_iter().map(|i| json!({"id": i.id, "name": i.name, "why": i.why, "modes": i.modes, "stay": i.stay, "layout": i.layout.json(), "liked": mem.liked.get(i.id).is_some_and(|x| *x > 0.),
            "dots": i.cells.iter().map(|c| json!([c.col, c.row, desktop::CATS.iter().position(|k| k.0 == c.cat)])).collect::<Vec<_>>()})).collect();
        *self.desk.lock().unwrap() = Some((icons, s.clone()));
        self.send(json!({"type": "desk", "ideas": ideas, "base": desktop::CATS.iter().map(|c| (c.0.to_owned(), json!(c.1))).collect::<serde_json::Map<_, _>>(), "since": *self.since.lock().unwrap(), "icons": list, "cats": desktop::CATS.iter().map(|c| c.0).collect::<Vec<_>>(), "modes": self.dirs.prefs().modes, "layout": self.dirs.prefs().layout.json(), "backups": self.js_backups(), "note": note, "admin": win::is_admin(),
            "screen": {"x": s.x, "y": s.y, "w": s.w, "h": s.h, "wx": s.wx, "wy": s.wy, "ww": s.ww, "wh": s.wh, "sx": s.sx, "sy": s.sy, "icon": s.icon, "hidden": s.hidden, "screens": s.screens}, "wall": {"fit": if self.fake { 4 } else { deskview::wallpaper().fit }}}));
    }
    fn plan(&self, c: &Choice) -> Option<desktop::Plan> {
        let (mut icons, s) = self.desk.lock().unwrap().clone()?; // kopia, bo oglądana propozycja nie może wpływać na następną
        for i in icons.iter_mut() { if c.fresh { i.stay = None; } if let Some(x) = c.cats.get(&i.path) { i.cat = x.clone(); } if let Some(x) = c.stay.get(&i.path) { i.stay = Some(*x); } }
        Some(desktop::plan(&icons, &c.modes, &c.remove, &c.layout, &s, &self.dirs.folders()))
    }
    /// Zapamiętuje poprawki kategorii i wylicza podgląd.
    fn desk_plan(&self, mut c: Choice, random: Option<(bool, u64)>) {
        self.remember(&c, c.idea.is_none());
        if let Some((scatter, seed)) = random {
            c.layout = Default::default();
            let Some(p) = self.plan(&c) else { return };
            if let Some((_, s)) = &*self.desk.lock().unwrap() { c.layout = desktop::random(&p.cells, s, scatter, seed); }
        }
        if let Some(p) = self.plan(&c) {
            self.send(json!({"type": "deskplan", "layout": c.layout.json(), "over": p.over, "moves": p.moves.iter().map(|m| json!([m.0, m.1])).collect::<Vec<_>>(), "remove": p.remove,
                "cells": p.cells.iter().map(|c| json!({"path": c.path, "name": c.name, "cat": c.cat, "x": c.x, "y": c.y, "c": c.col, "r": c.row, "folder": c.folder, "count": c.count})).collect::<Vec<_>>()}));
        }
    }
    /// Poprawki kategorii zapisuje od razu, a resztę tylko wtedy, gdy to wybór użytkownika, a nie oglądana propozycja.
    fn remember(&self, c: &Choice, all: bool) {
        let mut p = self.dirs.prefs();
        for (k, v) in &c.cats { p.cats.insert(k.to_lowercase(), v.clone()); }
        if all {
            if c.fresh { p.stay.clear(); }
            for (k, v) in &c.stay { p.stay.insert(k.to_lowercase(), *v); }
            for (k, v) in &c.modes { p.modes.insert(k.clone(), *v); }
        }
        self.dirs.save_prefs(&p);
    }
    fn desk_apply(&self, c: Choice) {
        // Zmieniamy tylko to, co było w podglądzie.
        let before: Option<HashSet<String>> = self.desk.lock().unwrap().as_ref().map(|d| d.0.iter().map(|i| i.path.clone()).collect());
        let now = self.view.list().map(|l| l.into_iter().map(|r| r.path).collect::<HashSet<_>>());
        if now.is_ok() && now.ok() != before { return self.desk(json!({"error": tr!("Pulpit zmienił się od czasu podglądu, więc nic nie ruszałem. Sprawdź nowy podgląd i spróbuj jeszcze raz.")})); }
        let Some(p) = self.plan(&c) else { return };
        let r = self.dirs.apply(&*self.view, &p, &win::stamp());
        if r.is_ok() {
            self.remember(&c, true);
            if let Some((_, s)) = &*self.desk.lock().unwrap() { let mut m = Memory::load(&self.dirs.store); m.learn(c.idea.as_deref(), &c.moved, &p.cells, s); m.save(&self.dirs.store); }
            let mut p = self.dirs.prefs(); p.layout = desktop::Layout { first: None, ..c.layout.clone() }; self.dirs.save_prefs(&p); }
        self.desk(match r { Ok(r) => json!({"done": "apply", "moved": r.moved, "removed": r.removed, "placed": r.placed, "want": p.cells.len(), "failed": r.failed}), Err(e) => json!({"error": e}) });
    }
    fn desk_undo(&self, id: &str) {
        let r = self.dirs.undo(&*self.view, id);
        self.desk(match r { Ok(r) => json!({"done": "undo", "moved": r.moved, "removed": r.removed, "failed": r.failed}), Err(e) => json!({"error": e}) });
    }
    fn desk_restore(&self, id: &str, path: &str) {
        let r = self.dirs.restore(&*self.view, id, path);
        self.desk(match r { Ok(()) => json!({"done": "restore", "name": path.rsplit('\\').next(), "failed": []}), Err(e) => json!({"error": e}) });
    }
    /// Obrazki do podglądu: tapeta i ikony rzeczy, które są na pulpicie.
    fn picture(&self, path: &str) -> Option<(&'static str, Vec<u8>)> {
        let apps = || self.apps.get_or_init(deskview::apps);
        if let Some(n) = path.strip_prefix("/app/") { return Some(("image/bmp", deskview::app_icon(apps(), &n.replace("%20", " "), 48)?)); }
        let mut p = path.trim_start_matches('/').split('/');
        match (p.next()?, p.next_back().and_then(|n| n.parse::<usize>().ok())) {
            ("wall", _) => {
                let f = deskview::wallpaper().file?;
                if std::fs::metadata(&f).ok()?.len() > 60 << 20 { return None; }
                let b = std::fs::read(f).ok()?;
                Some((if b.starts_with(b"\x89PNG") { "image/png" } else if b.starts_with(b"BM") { "image/bmp" } else if b.get(8..12) == Some(b"WEBP") { "image/webp" } else { "image/jpeg" }, b))
            }
            ("folder", _) => Some(("image/bmp", deskview::icon_bmp(&self.dirs.store.parent()?.to_string_lossy(), 96).or_else(|| deskview::icon_bmp(&self.dirs.user.to_string_lossy(), 96))?)),
            ("start", Some(n)) => {
                let f = self.starts.lock().unwrap().get(n)?.clone()?;
                let f = match f.strip_prefix('!') { Some(fam) => format!("shell:AppsFolder\\{}", apps().iter().find(|a| a.1.split('!').next() == Some(fam))?.1), None => f };
                Some(("image/bmp", deskview::icon_bmp(&f, 48)?))
            }
            ("icon", Some(n)) => { let f = self.desk.lock().unwrap().as_ref()?.0.get(n)?.path.clone(); Some(("image/bmp", deskview::icon_bmp(&f, 96)?)) }
            _ => None,
        }
    }

    /// Jedna operacja naraz.
    fn startup(&self) -> startup::Real {
        if self.fake { startup::Real::fake(r"Software\CleanerTest-okno", self.dirs.user.with_file_name("Startup")) } else { startup::Real::new() }
    }
    fn spawn(self: &Arc<Self>, f: impl FnOnce(&State) + Send + 'static) {
        if self.busy.swap(true, SeqCst) { return; }
        let s = self.clone();
        thread::spawn(move || {
            if std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| f(&s))).is_err() { s.send(json!({"type": "error"})); }
            s.busy.store(false, SeqCst);
        });
    }

    fn scan(&self) {
        let t = Instant::now();
        let items = self.eng.analyze();
        let ms = t.elapsed().as_millis() as u64;
        let pr = win::processes();
        let list: Vec<Value> = items.iter().enumerate().map(|(id, i)| json!({
            "id": id, "group": i.group, "name": i.name, "desc": i.desc, "safe": i.safe, "admin": i.admin, "bin": i.bin.is_some(),
            "size": i.size, "files": i.files, "top": i.top, "running": Engine::running(i, &pr) })).collect();
        *self.items.lock().unwrap() = items;
        self.send(json!({"type": "scan", "items": list, "ms": ms, "disk": self.disk(), "drives": self.drives(), "admin": win::is_admin(), "safemode": win::safe_mode(), "askReg": self.ask_reg.swap(false, Relaxed), "askSafe": self.ask_safe.swap(false, Relaxed)}));
    }

    fn clean(&self, ids: HashSet<usize>) {
        let items: Vec<(usize, Item)> = self.items.lock().unwrap().iter().cloned().enumerate().filter(|(i, _)| ids.contains(i)).collect();
        let cs: Arc<Vec<Counters>> = Arc::new(items.iter().map(|_| Counters::default()).collect());
        *self.run.lock().unwrap() = Some(cs.clone());
        let t = Instant::now();
        let finished = AtomicBool::new(false);
        let current = Mutex::new((0usize, String::new()));
        let total = |f: fn(&Counters) -> u64| cs.iter().map(f).sum::<u64>();
        let mut results = vec![];
        thread::scope(|sc| {
            sc.spawn(|| while !finished.load(Relaxed) {
                let (n, name) = current.lock().unwrap().clone();
                self.send(json!({"type": "progress", "freed": total(|c| c.freed.load(Relaxed)), "files": total(|c| c.deleted.load(Relaxed)), "index": n, "count": items.len(), "name": name}));
                thread::sleep(Duration::from_millis(70));
            });
            for (n, (id, it)) in items.iter().enumerate() {
                let c = &cs[n];
                if c.stop.load(Relaxed) { break; }
                *current.lock().unwrap() = (n, it.name.clone());
                let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| self.eng.clean(it, c))).unwrap_or(Err(tr!("nieoczekiwany błąd").into()));
                results.push(json!({"id": id, "name": it.name, "freed": c.freed.load(Relaxed), "failed": c.failed.load(Relaxed), "skipped": r.err()}));
            }
            finished.store(true, Relaxed);
        });
        let stopped = cs.iter().any(|c| c.stop.load(Relaxed));
        *self.run.lock().unwrap() = None;
        let gone = items.iter().flat_map(|(_, i)| i.top.iter().map(|t| t.0.clone()).chain(i.targets.iter().filter(|t| !t.contents).map(|t| t.path.to_string_lossy().into_owned()))).collect();
        let reg = self.leftovers(gone);
        self.items.lock().unwrap().clear(); // po czyszczeniu potrzebna jest nowa analiza
        self.send(json!({"type": "done", "results": results, "freed": total(|c| c.freed.load(Relaxed)), "files": total(|c| c.deleted.load(Relaxed)),
            "stopped": stopped, "registry": reg, "ms": t.elapsed().as_millis() as u64, "disk": self.disk()}));
    }

    fn gone_file(&self) -> PathBuf { self.eng.paths.local.join("Cleaner").join("usuniete.json") }
    /// Usunięte ścieżki, o których wpisy w rejestrze jeszcze nie zapytaliśmy do końca.
    fn gone(&self) -> Vec<String> { std::fs::read(self.gone_file()).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default() }
    fn set_gone(&self, v: &[String]) {
        let f = self.gone_file();
        if v.is_empty() { let _ = std::fs::remove_file(f); return; }
        let _ = std::fs::create_dir_all(f.parent().unwrap());
        let _ = std::fs::write(f, json!(v).to_string());
    }
    /// Po czyszczeniu: co zostało w rejestrze po usuniętych rzeczach. Pusta lista, gdy nic.
    fn leftovers(&self, new: Vec<String>) -> Value {
        let mut all = self.gone();
        for p in new { if !all.contains(&p) { all.push(p); } }
        all.retain(|p| win::stat(&win::long(std::path::Path::new(p))).is_none());
        let found = self.reg.find(&all);
        self.set_gone(if found.is_empty() { &[] } else { &all });
        js_reg(&found)
    }
    fn reg_clean(&self, picks: Vec<(String, Option<String>)>) {
        let dir = self.eng.paths.local.join("Cleaner").join("Kopie rejestru");
        let r = self.reg.remove(&self.gone(), &picks, &dir, &win::stamp());
        self.send(match r {
            Ok((file, ok, bad)) => {
                self.set_gone(&[]);
                let v = json!({"type": "regdone", "removed": js_reg(&ok), "failed": js_reg(&bad), "backup": file.to_string_lossy()});
                *self.backup.lock().unwrap() = Some(file);
                v
            }
            Err(e) => json!({"type": "regdone", "error": e}),
        });
    }

    /// Restart w trybie awaryjnym, dopiero po potwierdzeniu w oknie.
    fn safe_restart(&self) {
        let exe = std::env::current_exe().map(|e| e.to_string_lossy().into_owned()).unwrap_or_default();
        let r = if win::is_admin() { safemode::enter(&mut safemode::Real, &exe) } else { Err(tr!("Potrzebne są uprawnienia administratora.").into()) };
        self.send(json!({"type": "restart", "error": r.err()}));
    }

    /// Gdy okno nie działa (np. w trybie awaryjnym), zostają zwykłe okienka Windows i tylko zalecane pozycje.
    fn plain(&self) {
        let gb = |n: u64| { let s = format!("{:.1} GB", n as f64 / (1u64 << 30) as f64); if ["en", "zh", "ja", "ko"].iter().any(|c| lang::js()["code"].as_str().unwrap_or("").starts_with(c)) { s } else { s.replace('.', ",") } };
        let admin = win::is_admin();
        let items: Vec<Item> = self.eng.analyze().into_iter().filter(|i| i.safe && (admin || !i.admin)).collect();
        if items.is_empty() { win::message(&tr!("Pełne okno programu nie działa w tym trybie. Nie znalazłem niczego zalecanego do usunięcia."), false); return; }
        let mut list: Vec<&Item> = items.iter().collect();
        list.sort_by_key(|i| std::cmp::Reverse(i.size));
        let names: Vec<String> = list.iter().map(|i| format!("{}: {}", i.name, gb(i.size))).collect();
        let sum = items.iter().map(|i| i.size).sum();
        if !win::message(&tr!("Pełne okno programu nie działa w tym trybie, ale mogę usunąć zalecane pozycje ({1}):\n\n{2}\n\nUsunąć je na stałe?", gb(sum), names.join("\n")), true) { return; }
        let c = Counters::default();
        let skipped = items.iter().filter(|i| self.eng.clean(i, &c).is_err()).count();
        win::message(&tr!("Gotowe. Zwolniono {1}. Pominięte pozycje: {2}. Następny restart uruchomi normalny Windows.", gb(c.freed.load(Relaxed)), skipped), false);
    }

    fn handle(self: &Arc<Self>, body: &str) {
        self.ready.store(true, Relaxed);
        let Ok(v) = serde_json::from_str::<Value>(body) else { return };
        let ids = || v["ids"].as_array().map(|a| a.iter().filter_map(|x| x.as_u64().map(|n| n as usize)).collect::<HashSet<_>>()).unwrap_or_default();
        match v["cmd"].as_str().unwrap_or("") {
            "hello" => self.updates(),
            "update" => self.spawn(|s| s.update()),
            "page" => { let _ = Command::new("explorer.exe").arg("https://github.com/Piotr3k1447/CleanZior/releases/latest").spawn(); }
            "lang" => if let Some(c) = v["code"].as_str().filter(|c| lang::set(c)) { lang::save(&self.eng.paths.local.join("Cleaner"), c); self.send(json!({"type": "lang", "lang": lang::js()})); }
            "scan" => self.spawn(|s| s.scan()),
            "startup" => self.spawn(|s| { let mut b = s.startup(); let l = startup::list(&mut b); *s.starts.lock().unwrap() = l.iter().map(|e| b.icon(e)).collect(); s.send(startup::to_json(&l)); }),
            "startuptoggle" => {
                let id = v["id"].as_str().unwrap_or("").to_owned();
                let enabled = v["enabled"] == true;
                if !id.is_empty() {
                    self.spawn(move |s| {
                        let mut b = s.startup();
                        let out = match startup::set_enabled(&mut b, &id, enabled) {
                            Ok(()) => json!({"type": "startupdone", "id": id, "enabled": enabled}),
                            Err(e) => json!({"type": "startupdone", "id": id, "error": e}),
                        };
                        s.send(out);
                    });
                }
            }
            "clean" => { let ids = ids(); if !ids.is_empty() { self.spawn(move |s| s.clean(ids)); } }
            "running" => {
                let pr = win::processes();
                let r: Vec<Value> = self.items.lock().unwrap().iter().enumerate().map(|(i, it)| json!([i, Engine::running(it, &pr)])).collect();
                self.send(json!({"type": "running", "running": r}));
            }
            "stop" => {
                self.halt.store(true, Relaxed);
                if let Some(c) = &*self.run.lock().unwrap() { c.iter().for_each(|c| c.stop.store(true, Relaxed)); }
                if let Some(p) = &*self.finding.lock().unwrap() { p.stop.store(true, Relaxed); }
            }
            "find" => {
                let r: Vec<String> = v["roots"].as_array().map(|a| a.iter().filter_map(|x| x.as_str().map(str::to_owned)).collect()).unwrap_or_default();
                if !r.is_empty() { self.spawn(move |s| s.find(r)); }
            }
            "recycle" => {
                let p: Vec<(String, bool)> = v["picks"].as_array().map(|a| a.iter().filter_map(|x| Some((x[0].as_str()?.to_owned(), x[1].as_bool()?))).collect()).unwrap_or_default();
                if !p.is_empty() { self.spawn(move |s| s.recycle(p)); }
            }
            "show" => {
                let p = v["path"].as_str().unwrap_or("");
                let known = self.found.try_lock().is_ok_and(|f| f.entries.iter().any(|e| e.path == p) || f.groups.iter().any(|g| g.copies.iter().any(|c| c.path == p)));
                if known { let _ = Command::new("explorer.exe").raw_arg(format!("/select,\"{p}\"")).spawn(); }
            }
            "open" => {
                let i = v["id"].as_u64().unwrap_or(u64::MAX) as usize;
                let path = self.items.lock().unwrap().get(i).and_then(|it| if it.bin.is_some() { Some("shell:RecycleBinFolder".into()) }
                    else { it.top.first().map(|t| format!("/select,\"{}\"", t.0)) });
                if let Some(p) = path { let _ = Command::new("explorer.exe").raw_arg(p).spawn(); }
            }
            "desk" => self.spawn(|s| s.desk(Value::Null)),
            // Od razu, bez kolejki zadań: to ułamek sekundy, a prośba nie może przepaść, gdy kończy się poprzednie zadanie.
            "deskplan" => self.desk_plan(choice(&v), None),
            "deskrandom" => self.desk_plan(choice(&v), Some((v["scatter"] == true, v["seed"].as_u64().unwrap_or(1)))),
            "deskapply" => { let c = choice(&v); self.spawn(move |s| s.desk_apply(c)); }
            "deskundo" => if let Some(id) = v["id"].as_str().map(str::to_owned) { self.spawn(move |s| s.desk_undo(&id)); },
            "deskrestore" => if let (Some(id), Some(p)) = (v["id"].as_str().map(str::to_owned), v["path"].as_str().map(str::to_owned)) { self.spawn(move |s| s.desk_restore(&id, &p)); },
            "deskcopies" => { let _ = Command::new("explorer.exe").arg(&self.dirs.store).spawn(); }
            "regcheck" => self.spawn(|s| { let v = s.leftovers(vec![]); s.send(json!({"type": "reg", "registry": v})); }),
            "regskip" => self.set_gone(&[]),
            "regclean" => {
                let p: Vec<(String, Option<String>)> = v["picks"].as_array().map(|a| a.iter().filter_map(|x| Some((x[0].as_str()?.to_owned(), x[1].as_str().map(str::to_owned)))).collect()).unwrap_or_default();
                if !p.is_empty() { self.spawn(move |s| s.reg_clean(p)); }
            }
            "backup" => if let Some(f) = &*self.backup.lock().unwrap() { let _ = Command::new("explorer.exe").raw_arg(format!("/select,\"{}\"", f.display())).spawn(); },
            "safe" => self.spawn(|s| s.safe_restart()),
            "normal" => self.spawn(|s| { use safemode::System; let r = safemode::Real.restart(); s.send(json!({"type": "restart", "error": r.err()})); }),
            "admin" => if !self.busy.load(SeqCst) && win::relaunch_admin(if v["safe"] == true { ASK_SAFE } else if v["reg"] == true { ASK_REG } else { "" }) { let _ = self.out.send_event(Msg::Exit); },
            #[cfg(debug_assertions)]
            "log" => if let Ok(f) = std::env::var("CLEANER_TEST_LOG") { let _ = std::fs::write(f, v["text"].as_str().unwrap_or("")); },
            _ => {}
        }
    }
}

/// Uruchamiane z listy aplikacji Windows.
fn uninstall(quiet: bool) {
    let Some(p) = Place::real() else { return };
    // Tylko zainstalowany program odinstalowuje sam siebie. Wersja portable nic tu nie zmienia.
    let me = std::env::current_exe().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
    if me != p.exe().to_string_lossy().to_lowercase() { return; }
    if !quiet && !win::message(&tr!("Odinstalować {1}? Kopie rejestru i pulpitu zostaną na dysku.", NAME), true) { return; }
    // Inne okna programu: dowolne oraz te, które działają z folderu instalacji.
    let others = || win::process_list().into_iter().filter(|p| p.0 == NAME.to_lowercase() && p.1 != std::process::id())
        .map(|p| win::process_path(p.1).is_none_or(|x| x.to_lowercase() == me)).collect::<Vec<_>>();
    while others().contains(&true) {
        if quiet { std::process::exit(1); }
        if !win::message(&tr!("{1} jest jeszcze otwarty. Zamknij jego okno i wybierz Tak, aby odinstalować.", NAME), true) { return; }
    }
    p.uninstall(others().is_empty());
    if !quiet { win::message(&tr!("{1} został odinstalowany.", NAME), false); }
    p.remove_exe();
}

fn main() {
    if let Some(p) = Place::real() { lang::init(&p.data); }
    if std::env::args().any(|a| a == UNINSTALL) { return uninstall(std::env::args().any(|a| a == QUIET)); }
    let Some(paths) = AppPaths::real() else { return };
    let data = paths.local.join("Cleaner").join("WebView2");
    #[allow(unused_mut)]
    let (mut paths, mut drives, mut reg) = (paths, win::drives(), Registry::real());
    // Wersja deweloperska potrafi działać na sztucznym profilu zamiast na prawdziwym dysku.
    #[cfg(debug_assertions)]
    if let Ok(r) = std::env::var("CLEANER_TEST_ROOT") {
        let r = std::path::PathBuf::from(r);
        paths = AppPaths::new(r.clone(), r.join("L"), r.join("R"), r.join("w"), r.join("pd"), r.join("sys"), false);
        reg = Registry::fake(r"Software\CleanerTest-okno");
        drives = vec![(r.to_string_lossy().into_owned(), "test".into())];
    }
    lang::init(&paths.local.join("Cleaner"));
    let (user, public) = (deskview::user_dir().unwrap_or_else(|| paths.profile.join("Desktop")), deskview::public_dir().unwrap_or_default());
    #[allow(unused_mut)]
    let (mut dirs, mut view, mut fake): (Dirs, Box<dyn View + Send + Sync>, bool) = (Dirs { user, public, store: paths.local.join("Cleaner").join("Pulpit") }, Box::new(deskview::Real), false);
    #[cfg(debug_assertions)]
    if std::env::var_os("CLEANER_TEST_ROOT").is_some() {
        dirs = Dirs { user: paths.profile.join("Desktop"), public: paths.profile.join("Wspolny"), store: dirs.store };
        (view, fake) = (Box::new(desktop::Fake::new(&dirs.user, &dirs.public)), true);
    }
    let el = EventLoopBuilder::<Msg>::with_user_event().build();
    let mut wb = WindowBuilder::new().with_title(NAME).with_theme(Some(Theme::Dark))
        .with_inner_size(LogicalSize::new(1180.0, 780.0)).with_min_inner_size(LogicalSize::new(900.0, 600.0)).with_background_color((15, 24, 32, 255));
    if let Ok(i) = Icon::from_resource(1, None) { wb = wb.with_window_icon(Some(i)); }
    let window = wb.build(&el).expect("okno");
    // Okno testu nie przeszkadza na ekranie i nie przyjmuje kliknięć.
    #[cfg(debug_assertions)]
    if std::env::var_os("CLEANER_TEST_JS").is_some() {
        window.set_outer_position(tao::dpi::PhysicalPosition::new(-9000, 100));
        let _ = window.set_ignore_cursor_events(true);
    }
    win::title_color(window.hwnd() as isize, 0x121b22);
    let st = Arc::new(State { eng: Engine { paths }, items: Mutex::default(), busy: AtomicBool::new(false), run: Mutex::new(None), out: el.create_proxy(), drives, found: Mutex::default(), finding: Mutex::new(None), hwnd: window.hwnd() as isize, ready: AtomicBool::new(false), ask_safe: AtomicBool::new(std::env::args().any(|a| a == ASK_SAFE)),
        ask_reg: AtomicBool::new(std::env::args().any(|a| a == ASK_REG)), reg, backup: Mutex::new(None), desk: Mutex::new(None), starts: Mutex::default(), apps: std::sync::OnceLock::new(), view, dirs, fake, since: Mutex::new(None), release: Mutex::new(None), halt: AtomicBool::new(false), hello: Mutex::new(std::env::args().find_map(|a| a.strip_prefix(update::AFTER).map(str::to_owned))) });
    let h = st.clone();
    // Obrazki robi jeden wątek z włączonym COM, żeby okno się nie zacinało.
    let (pics, queue) = std::sync::mpsc::channel::<(String, wry::RequestAsyncResponder)>();
    let ps = st.clone();
    thread::spawn(move || {
        unsafe { let _ = windows::Win32::System::Com::CoInitializeEx(None, windows::Win32::System::Com::COINIT_APARTMENTTHREADED); }
        for (path, out) in queue {
            let (mime, body) = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| ps.picture(&path))).ok().flatten().unwrap_or(("", vec![]));
            let code = if body.is_empty() { 404 } else { 200 };
            if let Ok(r) = wry::http::Response::builder().status(code).header("Content-Type", mime).body(body) { out.respond(r); }
        }
    });
    let mut ctx = WebContext::new(Some(data));
    let builder = WebViewBuilder::new_with_web_context(&mut ctx);
    // Tylko wersja deweloperska: skrypt testu interfejsu.
    #[cfg(debug_assertions)]
    let builder = match std::env::var("CLEANER_TEST_JS").ok().and_then(|f| std::fs::read_to_string(f).ok()) { Some(j) => builder.with_initialization_script(j), None => builder };
    let view = builder
        .with_background_color((15, 24, 32, 255)).with_focused(false)
        .with_initialization_script(format!("window.__lang={}", lang::js()))
        .with_html(include_str!("../ui/index.html"))
        .with_navigation_handler(|u| u.starts_with("about:") || u.starts_with("data:text/html"))
        .with_asynchronous_custom_protocol("pulpit".into(), move |_, r, out| { let _ = pics.send((r.uri().path().to_owned(), out)); })
        .with_ipc_handler(move |r| h.handle(r.body()))
        .build(&window);
    // Sprzątamy wpis startowy po poprzednim trybie awaryjnym.
    if win::is_admin() { thread::spawn(|| safemode::cleanup(&mut safemode::Real)); }
    #[allow(unused_mut)]
    let mut broken = view.is_err();
    #[cfg(debug_assertions)]
    { broken |= std::env::var_os("CLEANER_TEST_PLAIN").is_some(); }
    if broken { window.set_visible(false); st.plain(); return; }
    let view = view.unwrap();
    // Fokus osobno: gdy Windows go odmówi, bo okno otwiera się w tle, program ma działać dalej, a nie przejść na zwykłe okienka.
    let _ = view.focus();
    if win::safe_mode() {
        let s = st.clone();
        thread::spawn(move || {
            thread::sleep(Duration::from_secs(25));
            if !s.ready.load(Relaxed) { s.plain(); let _ = s.out.send_event(Msg::Exit); }
        });
    }
    el.run(move |ev, _, flow| {
        *flow = ControlFlow::Wait;
        match ev {
            Event::UserEvent(Msg::Js(v)) => { let _ = view.evaluate_script(&format!("window.__on({v})")); }
            Event::UserEvent(Msg::Exit) | Event::WindowEvent { event: WindowEvent::CloseRequested, .. } => *flow = ControlFlow::Exit,
            _ => {}
        }
    });
}
