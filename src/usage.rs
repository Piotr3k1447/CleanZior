//! Kiedy ostatnio używano rzeczy z pulpitu: historia uruchomień Windows, Steam i działające programy. Tylko odczyt.
use crate::{desktop::Icon, win};
use std::{collections::HashMap, fs, path::Path};

pub const DAY: i64 = 86_400;
/// Po tylu dniach bez użycia rzecz jest „rzadko używana”.
pub const RARE_DAYS: i64 = 60;
const EPOCH: i64 = 11_644_473_600;

#[derive(Default)]
pub struct Usage { /** nazwa skrótu albo pełna ścieżka programu, małymi literami: (czas uniksowy, liczba uruchomień) */ pub seen: HashMap<String, (i64, u32)>, pub steam: HashMap<String, i64>, /** odkąd Windows prowadzi historię */ pub since: Option<i64> }

fn rot13(s: &str) -> String { s.chars().map(|c| match c { 'a'..='z' => (((c as u8 - b'a' + 13) % 26) + b'a') as char, 'A'..='Z' => (((c as u8 - b'A' + 13) % 26) + b'A') as char, _ => c }).collect() }

/// Data ostatniego uruchomienia każdej gry z pliku localconfig.vdf.
pub fn steam(text: &str) -> HashMap<String, i64> {
    let (mut o, mut stack, mut key) = (HashMap::new(), Vec::<String>::new(), None::<String>);
    let mut it = text.chars();
    while let Some(c) = it.next() {
        match c {
            '"' => {
                let mut s = String::new();
                while let Some(c) = it.next() { match c { '\\' => { it.next(); } '"' => break, c => s.push(c) } }
                match key.take() {
                    None => key = Some(s),
                    Some(k) => if k == "LastPlayed" { if let (Some(id), Ok(t)) = (stack.last(), s.parse::<i64>()) { if t > 0 { let e = o.entry(id.clone()).or_insert(t); *e = t.max(*e); } } }
                }
            }
            '{' => stack.push(key.take().unwrap_or_default()),
            '}' => { stack.pop(); key = None; }
            _ => {}
        }
    }
    o
}

impl Usage {
    /// Jeden wpis historii Windows (UserAssist): zakodowana nazwa i dane binarne.
    pub fn add(&mut self, name: &str, data: &[u8], known: &[(&str, String)], now: i64) {
        if data.len() < 68 { return; }
        let ft = i64::from_le_bytes(data[60..68].try_into().unwrap()); let n = u32::from_le_bytes(data[4..8].try_into().unwrap());
        let t = ft / 10_000_000 - EPOCH;
        if t < 946_684_800 || t > now + DAY { return; } // brak daty albo wpis pomocniczy
        let mut p = rot13(name).to_lowercase();
        for (id, dir) in known { if let Some(r) = p.strip_prefix(id) { p = format!("{}{r}", dir.to_lowercase()); break; } }
        let k = if p.ends_with(".lnk") { p.rsplit('\\').next().unwrap_or(&p).to_owned() } else { p };
        let e = self.seen.entry(k).or_insert((t, 0)); *e = (e.0.max(t), e.1.saturating_add(n));
        self.since = Some(self.since.map_or(t, |s| s.min(t)));
    }
    pub fn read() -> Self {
        let mut u = Self::default(); let now = win::now_unix();
        let env = |v: &str| std::env::var(v).unwrap_or_default(); let sys = env("SystemRoot");
        let known = [("{7c5a40ef-a0fb-4bfc-874a-c0f2e0b9fa8e}", env("ProgramFiles(x86)")), ("{6d809377-6af0-444b-8957-a3773f02200e}", env("ProgramW6432")), ("{1ac14e77-02e7-4e5d-b744-2eb1ae5198b7}", format!(r"{sys}\System32")), ("{f38bf404-1d43-42f2-9305-67de0b28fc23}", sys)];
        for g in ["{CEBFF5CD-ACE2-4F4F-9178-9926F41749EA}", "{F4E57C4B-2036-45F0-A9AB-443BCFE33D9F}"] {
            for (n, d) in win::user_values(&format!(r"Software\Microsoft\Windows\CurrentVersion\Explorer\UserAssist\{g}\Count")) { u.add(&n, &d, &known, now); }
        }
        if let Some(s) = win::user_get(r"Software\Valve\Steam", "SteamPath") {
            for d in fs::read_dir(Path::new(&s).join("userdata")).into_iter().flatten().flatten() {
                if let Ok(b) = fs::read(d.path().join(r"config\localconfig.vdf")) { for (k, t) in steam(&String::from_utf8_lossy(&b)) { let e = u.steam.entry(k).or_insert(t); *e = t.max(*e); } }
            }
        }
        u
    }
    /// Ostatnie użycie i liczba uruchomień. Brak śladu to None, a nie „dawno”.
    pub fn of(&self, i: &Icon, running: &[String], now: i64) -> (Option<i64>, u32) {
        let Some(l) = &i.link else { return (None, 0) };
        let (t, windir) = (l.target.to_lowercase(), std::env::var("SystemRoot").unwrap_or_default().to_lowercase());
        if let Some(id) = t.strip_prefix("steam://rungameid/") { return (self.steam.get(id.trim_end_matches('/')).copied(), 0); }
        let own = i.path.to_lowercase(); let a = self.seen.get(own.rsplit('\\').next().unwrap_or(&own));
        // Programy z folderu Windows, np. PowerShell, uruchamia wiele różnych skrótów.
        let shared = !windir.is_empty() && t.starts_with(&windir); let b = if shared || t.is_empty() { None } else { self.seen.get(&t) };
        let live = !shared && !t.is_empty() && running.iter().any(|r| r.to_lowercase() == t);
        ([a.map(|x| x.0), b.map(|x| x.0), live.then_some(now)].into_iter().flatten().max(), a.map_or(0, |x| x.1).max(b.map_or(0, |x| x.1)))
    }
}

/// Ostatnia zmiana w folderze: najnowszy plik w środku albo moment pojawienia się na pulpicie. None, gdy plików jest za dużo, żeby sprawdzić szybko.
pub fn touched(dir: &Path) -> Option<i64> {
    let time = |m: &fs::Metadata| [m.modified(), m.created()].into_iter().flatten().filter_map(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map(|d| d.as_secs() as i64).max().unwrap_or(0);
    let mut best = fs::metadata(dir).ok()?.created().ok()?.duration_since(std::time::UNIX_EPOCH).ok()?.as_secs() as i64;
    let (mut todo, mut n) = (vec![dir.to_path_buf()], 0);
    while let Some(d) = todo.pop() {
        for e in fs::read_dir(d).into_iter().flatten().flatten() {
            n += 1; if n > 20_000 { return None; }
            let Ok(m) = e.metadata() else { continue };
            if m.is_dir() { todo.push(e.path()); } else if m.is_file() { best = best.max(time(&m)); }
        }
    }
    Some(best)
}
