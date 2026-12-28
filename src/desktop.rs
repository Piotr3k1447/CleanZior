//! Porządkowanie pulpitu: kategorie, układ ikon, foldery na luźne pliki, kopie i cofanie.
//! Nic nie jest tu kasowane: rzeczy „usuwane” z pulpitu trafiają w całości do folderu kopii.
use crate::tr;
use serde_json::{json, Value};
use std::{collections::{HashMap, HashSet}, fs, path::{Path, PathBuf}, thread, time::Duration};

#[derive(Clone, Debug)]
pub struct Raw { pub path: String, pub name: String, pub x: i32, pub y: i32 }
/// Cały ekran, obszar roboczy bez paska zadań (`w*`), odstępy siatki i rozmiar ikony.
#[derive(Clone, Debug, Default)]
pub struct Screen { pub x: i32, pub y: i32, pub w: i32, pub h: i32, pub wx: i32, pub wy: i32, pub ww: i32, pub wh: i32, pub sx: i32, pub sy: i32, pub icon: i32, pub hidden: bool, pub screens: usize }

pub trait View {
    fn list(&self) -> Result<Vec<Raw>, String>;
    fn place(&self, at: &[(String, i32, i32)]) -> Result<(), String>;
    /// Autorozmieszczanie ikon: zwraca, czy było włączone, i opcjonalnie je zmienia.
    fn auto(&self, set: Option<bool>) -> Result<bool, String>;
    fn changed(&self, dir: &Path);
}

/// Kategorie w kolejności na pulpicie: (nazwa, czy domyślnie zebrać w folderze).
pub const CATS: &[(&str, bool)] = &[("System", false), ("Gry", false), ("Launchery gier", false), ("Komunikatory", false), ("Internet", false), ("AI", false), ("Programowanie", false),
    ("Grafika i wideo", false), ("Muzyka", false), ("Biuro", false), ("Narzędzia", false), ("Inne programy", false), ("Foldery", true),
    ("Dokumenty", true), ("Zdjęcia i filmy", true), ("Archiwa", true), ("Instalatory", true), ("Inne pliki", true)];
/// Nazwa folderu, w którym zbieramy kategorię.
fn folder_key(cat: &str) -> &str { if cat == "Foldery" { "Foldery do uporządkowania" } else { cat } }
/// Nazwa folderu w wybranym języku, bez znaków niedozwolonych w Windows.
pub fn folder_name(cat: &str) -> String { let n = tr!(@ folder_key(cat)).replace(['\\', '/', ':', '*', '?', '"', '<', '>', '|'], "-"); let n = n.trim().trim_end_matches('.'); if n.is_empty() { folder_key(cat).into() } else { n.into() } }
fn folder_cats() -> impl Iterator<Item = &'static str> { CATS.iter().map(|c| c.0).chain([RARE]) }

/// Foldery kategorii na pulpicie. Raz utworzony zostaje ten sam także po zmianie języka programu.
pub struct Folders(HashMap<&'static str, PathBuf>);
impl Folders {
    pub fn at(desk: &Path, known: &HashMap<String, PathBuf>) -> Self {
        Self(folder_cats().map(|c| (c, known.get(c).filter(|d| d.is_dir()).cloned().unwrap_or_else(|| { let n = folder_name(c); let d = desk.join(&n); if d.exists() && !d.is_dir() { desk.join(format!("{n} (folder)")) } else { d } }))).collect())
    }
    pub fn has(&self, path: &str) -> bool { self.0.values().any(|d| low(&d.to_string_lossy()) == low(path)) }
}
pub const REMOVE: &str = "usuń";
fn known(c: &str) -> bool { CATS.iter().any(|k| k.0 == c) }

/// Słowa sprawdzane po kolei, od najpewniejszych. Szukane jako początek słowa w nazwie, ścieżce i opisie programu.
const WORDS: &[(&str, &[&str])] = &[
    ("Launchery gier", &["steam", "epic games launcher", "battle.net", "gog galaxy", "ubisoft connect", "uplay", "ea app", "eadesktop", "origin", "riot client", "rockstar games launcher", "xbox", "playnite", "itch", "minecraft launcher", "faceit", "curseforge"]),
    ("Komunikatory", &["discord", "teamspeak", "ts3client", "telegram", "whatsapp", "signal", "messenger", "skype", "slack", "microsoft teams", "ms-teams", "zoom", "viber", "thunderbird", "outlook"]),
    ("AI", &["claude", "chatgpt", "ollama", "lm studio", "gemini", "copilot", "comfyui", "perplexity", "jan.exe"]),
    ("Internet", &["chrome", "firefox", "opera", "msedge", "microsoft edge", "brave", "vivaldi", "tor browser", "qbittorrent", "utorrent", "transmission", "jdownloader", "internet download manager", "onedrive", "dropbox", "google drive", "megasync", "anydesk", "teamviewer", "rustdesk", "nordvpn", "protonvpn"]),
    ("Programowanie", &["visual studio", "vs code", "code.exe", "trae", "cursor", "windsurf", "jetbrains", "intellij", "pycharm", "webstorm", "phpstorm", "rider", "clion", "datagrip", "android studio", "sublime", "notepad++", "docker", "github", "gitkraken", "git bash", "sourcetree", "postman", "insomnia", "dbeaver", "heidisql", "pgadmin", "mysql", "xampp", "laragon", "winscp", "filezilla", "putty", "hxd", "unity hub", "unreal", "godot", "arduino", "python", "node.js", "wireshark", "virtualbox", "vmware"]),
    ("Grafika i wideo", &["photoshop", "illustrator", "lightroom", "premiere", "after effects", "gimp", "krita", "inkscape", "blender", "paint", "figma", "canva", "coreldraw", "affinity", "obs studio", "obs64", "capcut", "davinci", "vegas", "vlc", "mpc-hc", "potplayer", "handbrake", "photo", "sketchup", "autocad", "3ds max", "model viewer", "irfanview", "sharex"]),
    ("Muzyka", &["spotify", "aimp", "winamp", "foobar", "itunes", "tidal", "audacity", "fl studio", "ableton", "reaper", "musicbee"]),
    ("Biuro", &["winword", "word", "excel", "powerpnt", "powerpoint", "onenote", "onlyoffice", "libreoffice", "openoffice", "acrobat", "adobe reader", "foxit", "sumatrapdf", "wps office", "notion", "obsidian", "evernote"]),
    ("Narzędzia", &["7-zip", "7zfm", "winrar", "poweriso", "daemon tools", "ultraiso", "rufus", "ccleaner", "cleanzior", "cpu-z", "gpu-z", "hwinfo", "hwmonitor", "msi afterburner", "crystaldisk", "everything", "treesize", "windirstat", "process hacker", "powertoys", "geforce", "nvidia", "radeon", "logitech", "razer", "corsair", "smartpss", "malwarebytes", "avast", "eset", "backup"]),
    ("Gry", &["tibia", "minecraft", "roblox", "gothic", "half-life", "counter-strike", "gunz", "poke", "dosbox", "retroarch", "emulator", "league of legends", "valorant", "fortnite", "genshin"]),
];
fn word(text: &str, w: &str) -> bool { text.match_indices(w).any(|(i, _)| !text[..i].chars().next_back().is_some_and(char::is_alphanumeric)) }

#[derive(Clone, Debug, Default)]
pub struct Link { pub target: String, pub args: String, /** opis i producent programu */ pub about: String }

fn ext(p: &str) -> String { Path::new(p).extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default() }
fn game_dir(p: &str) -> bool {
    let p = p.replace('/', "\\").to_lowercase();
    ["\\gry\\", "\\games\\", "\\steamapps\\common\\", "\\epic games\\", "\\gog games\\", "\\gog galaxy\\games\\", "\\xboxgames\\", "\\riot games\\", "\\ea games\\", "\\origin games\\", "\\ubisoft game launcher\\games\\"].iter().any(|d| p.contains(d))
}
fn installer(name: &str) -> bool {
    let n = name.to_lowercase(); let n = n.strip_suffix(".exe").unwrap_or(&n);
    if ["setup", "install", "instalator", "instalac"].iter().any(|w| n.contains(w)) { return true; }
    // np. datagrip-2026.3.2, 7z2605-x64, program_3_42
    let end = n.split(['-', '_', ' ']).next_back().unwrap_or("");
    ["x64", "x86", "win64", "amd64", "64bit"].contains(&end) || n.contains(['-', '_', ' ', '.']) && end.chars().all(|c| c.is_ascii_digit() || c == '.' || c == 'v') && end.chars().any(|c| c.is_ascii_digit())
}

/// Do której kategorii należy ikona. `games`: pliki exe, które Windows sam rozpoznał jako gry.
pub fn classify(path: &str, name: &str, dir: bool, link: Option<&Link>, games: &HashSet<String>) -> &'static str {
    let e = ext(path);
    if dir { return "Foldery"; }
    let Some(l) = link else {
        return match e.as_str() {
            "exe" if installer(name) || installer(path.rsplit('\\').next().unwrap_or("")) => "Instalatory",
            "exe" | "bat" | "cmd" | "ps1" | "jar" => program(name, "", "", ""),
            "msi" | "msix" | "appx" | "msixbundle" | "apk" => "Instalatory",
            "pdf" | "doc" | "docx" | "odt" | "rtf" | "txt" | "md" | "xls" | "xlsx" | "ods" | "csv" | "ppt" | "pptx" | "odp" | "htm" | "html" | "epub" | "xps" => "Dokumenty",
            "jpg" | "jpeg" | "png" | "gif" | "webp" | "bmp" | "svg" | "heic" | "tif" | "tiff" | "psd" | "mp4" | "mov" | "mkv" | "avi" | "webm" | "wmv" | "mp3" | "wav" | "flac" | "ogg" | "m4a" => "Zdjęcia i filmy",
            "zip" | "rar" | "7z" | "tar" | "gz" | "xz" | "bz2" | "zst" | "iso" | "img" => "Archiwa",
            _ => "Inne pliki",
        };
    };
    let t = l.target.to_lowercase();
    if t.starts_with("steam://") || t.starts_with("com.epicgames") || t.starts_with("goggalaxy:") || t.starts_with("uplay:") || t.starts_with("origin2:") { return "Gry"; }
    if t.starts_with("http") { return "Internet"; }
    if Path::new(&l.target).is_dir() { return "Foldery"; }
    let exe = t.rsplit('\\').next().unwrap_or("");
    // Sam launcher, a nie gra uruchamiana przez niego albo leżąca w jego folderze.
    if t.is_empty() || WORDS[0].1.iter().any(|w| word(&name.to_lowercase(), w) || word(exe, w)) { return if t.is_empty() { program(name, "", "", &l.about) } else { "Launchery gier" }; }
    if games.contains(&t) || game_dir(&l.target) || game_dir(&l.args) { return "Gry"; }
    match e.as_str() { "lnk" | "url" => {} _ => return "Inne pliki" }
    program(name, exe, &t, &l.about)
}
fn program(name: &str, exe: &str, path: &str, about: &str) -> &'static str {
    // Nazwa i plik exe mówią więcej niż folder, a folder więcej niż opis producenta.
    for text in [format!("{name} {exe}"), path.replace('\\', " "), about.to_string()] {
        let text = text.to_lowercase();
        if let Some(c) = WORDS.iter().find(|c| c.1.iter().any(|w| word(&text, w))) { return c.0; }
    }
    let all = format!("{name} {exe} {path} {about}").to_lowercase();
    if all.contains("game") { "Gry" } else if all.contains("launcher") { "Launchery gier" } else { "Inne programy" }
}

#[derive(Clone, Debug)]
pub struct Icon { pub path: String, pub name: String, pub x: i32, pub y: i32, pub cat: String, /** leży w folderze pulpitu użytkownika, więc można go przenieść */ pub own: bool, /** na pulpicie wspólnym */ pub public: bool,
    pub link: Option<Link>, pub broken: bool, pub dup: Option<String>,
    /** własny folder użytkownika, nie folder kategorii */ pub dir: bool, /** dlaczego folder lepiej zostawić na miejscu */ pub hold: Option<String>, /** decyzja użytkownika: true zostawia folder na pulpicie */ pub stay: Option<bool>,
    /** ostatnie użycie skrótu albo zmiana w folderze, czas uniksowy */ pub last: Option<i64>, pub uses: u32, /** dawno nieużywane, z pewną datą */ pub rare: bool }
/// Folder na skróty, z których dawno nikt nie korzystał.
pub const RARE: &str = "Rzadko używane";
impl Icon {
    /// Zostaje na pulpicie, choć jej kategoria idzie do folderu.
    pub fn stays(&self) -> bool { self.stay.unwrap_or(self.dir && self.hold.is_some()) }
    /// Skrót, który trafi do folderu „Rzadko używane”.
    pub fn tucked(&self) -> bool { self.own && !self.dir && self.link.is_some() && !self.stay.map_or(!self.rare, |s| s) }
    pub fn leaves(&self, modes: &HashMap<String, bool>) -> bool { self.tucked() || self.own && modes.get(&self.cat).copied().unwrap_or(false) && !self.stays() }
}

/// Przeniesienie folderu zmienia jego ścieżkę. Zwraca powód, gdy coś z niej korzysta: działający program, skrót albo projekt.
pub fn hold(dir: &str, running: &[String], links: &[(String, Link)]) -> Option<String> {
    let d = format!("{}\\", low(dir.trim_end_matches('\\')));
    let quoted = format!("{}\"", d.trim_end_matches('\\'));
    if let Some(p) = running.iter().find(|p| low(p).starts_with(&d)) { return Some(tr!("Działa z niego {1}", file_name(p))); }
    if let Some((n, _)) = links.iter().find(|(_, l)| { let (t, a) = (low(&l.target), low(&l.args)); t.starts_with(&d) || t == d.trim_end_matches('\\') || a.contains(&d) || a.contains(&quoted) }) { return Some(tr!("Prowadzi do niego skrót „{1}”", n)); }
    let project = fs::read_dir(dir).ok()?.flatten().any(|e| { let n = low(&e.file_name().to_string_lossy()); matches!(n.as_str(), ".git" | ".claude" | ".venv" | "venv" | "node_modules" | "cargo.toml" | "package.json" | "pyproject.toml") || n.ends_with(".sln") });
    project.then(|| tr!("Wygląda na projekt programistyczny").into())
}

pub struct Dirs { pub user: PathBuf, pub public: PathBuf, /** `%LOCALAPPDATA%\Cleaner\Pulpit` */ pub store: PathBuf }
fn low(p: &str) -> String { p.to_lowercase() }
fn parent_is(p: &str, d: &Path) -> bool { Path::new(p).parent().is_some_and(|x| low(&x.to_string_lossy()) == low(&d.to_string_lossy())) }

/// Cel skrótu na dysku, który jest podłączony, już nie istnieje.
fn broken(l: &Link) -> bool {
    let b = l.target.as_bytes();
    b.len() > 3 && b[1] == b':' && b[2] == b'\\' && Path::new(&l.target[..3]).is_dir() && matches!(fs::symlink_metadata(&l.target), Err(e) if e.kind() == std::io::ErrorKind::NotFound)
}

pub struct Prefs { pub cats: HashMap<String, String>, pub modes: HashMap<String, bool>, pub layout: Layout, /** foldery: czy zostają na pulpicie */ pub stay: HashMap<String, bool>, /** foldery kategorii utworzone przez program */ pub folders: HashMap<String, PathBuf> }
impl Dirs {
    pub fn prefs(&self) -> Prefs {
        let v: Value = fs::read(self.store.join("kategorie.json")).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
        Prefs { cats: v["cats"].as_object().into_iter().flatten().filter_map(|(k, v)| Some((k.clone(), v.as_str().filter(|c| known(c))?.to_owned()))).collect(),
            modes: CATS.iter().map(|c| (c.0.to_owned(), v["modes"][c.0].as_bool().filter(|_| c.0 != "Foldery" || v["v"].as_u64() >= Some(2)).unwrap_or(c.1))).collect(), // 1.2.0 zapisywała „Foldery” bez pytania
            layout: Layout::read(&v["layout"]), stay: v["stay"].as_object().into_iter().flatten().filter_map(|(k, x)| Some((k.clone(), x.as_bool()?))).collect(),
            // Do wersji 1.3.0 foldery miały zawsze polskie nazwy i nie były zapisywane.
            folders: match v["v"].as_u64() {
                Some(n) if n >= 3 => v["folders"].as_object().into_iter().flatten().filter_map(|(k, x)| Some((k.clone(), PathBuf::from(x.as_str()?)))).filter(|x| parent_is(&x.1.to_string_lossy(), &self.user)).collect(),
                Some(_) => folder_cats().filter_map(|c| { let n = folder_key(c); [self.user.join(n), self.user.join(format!("{n} (folder)"))].into_iter().find(|d| d.is_dir()).map(|d| (c.to_owned(), d)) }).collect(),
                None => HashMap::new() } }
    }
    pub fn folders(&self) -> Folders { Folders::at(&self.user, &self.prefs().folders) }
    pub fn save_prefs(&self, p: &Prefs) {
        let _ = fs::create_dir_all(&self.store);
        let _ = fs::write(self.store.join("kategorie.json"), json!({"v": 3, "folders": p.folders, "cats": p.cats, "modes": p.modes, "layout": p.layout.json(), "stay": p.stay}).to_string());
    }

    pub fn icons(&self, raw: Vec<Raw>, link: impl Fn(&str) -> Option<Link>, games: &HashSet<String>, prefs: &Prefs) -> Vec<Icon> {
        let made = Folders::at(&self.user, &prefs.folders);
        let mut seen: HashMap<(String, String), String> = HashMap::new();
        let mut v: Vec<Icon> = raw.into_iter().map(|r| {
            let (own, public) = (parent_is(&r.path, &self.user), parent_is(&r.path, &self.public));
            let link = if matches!(ext(&r.path).as_str(), "lnk" | "url") { link(&r.path) } else { None };
            let is_dir = Path::new(&r.path).is_dir();
            let auto = if own || public { classify(&r.path, &r.name, is_dir, link.as_ref(), games) } else { "System" };
            Icon { cat: prefs.cats.get(&low(&r.path)).cloned().unwrap_or_else(|| auto.into()), broken: link.as_ref().is_some_and(broken), dup: None, dir: own && is_dir && !made.has(&r.path), hold: None, last: None, uses: 0, rare: false, stay: prefs.stay.get(&low(&r.path)).copied(), own, public, link, path: r.path, name: r.name, x: r.x, y: r.y }
        }).collect();
        // Z dwóch takich samych skrótów zostaje ten na pulpicie wspólnym, bo jego usunięcie wymaga administratora.
        let mut order: Vec<usize> = (0..v.len()).collect();
        order.sort_by_key(|i| (!v[*i].public, v[*i].name.chars().count()));
        for i in order {
            let Some(l) = v[i].link.as_ref().filter(|l| !l.target.is_empty() && !v[i].broken) else { continue };
            let k = (low(&l.target), low(l.args.trim()));
            match seen.get(&k) { Some(n) => { let n = n.clone(); v[i].dup = Some(n); } None => { seen.insert(k, v[i].name.clone()); } }
        }
        v
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Cell { pub path: String, pub name: String, pub cat: String, pub x: i32, pub y: i32, pub col: i32, pub row: i32, /** nowy folder na luźne pliki */ pub folder: bool, pub count: usize }
#[derive(Default, Debug)]
pub struct Plan { pub cells: Vec<Cell>, /** (skąd, folder) */ pub moves: Vec<(String, PathBuf)>, /** kategoria i jej folder */ pub folders: HashMap<String, PathBuf>, pub remove: Vec<String>, /** tyle ikon nie mieści się na ekranie */ pub over: usize }

/// Klucz kolejności: części jednej serii stoją obok siebie i po kolei, także gdy numer jest rzymski albo sklejony z nazwą.
pub fn series(name: &str) -> Vec<(u32, String)> {
    let n = name.to_lowercase(); let n = [" — skrót", " - skrót", " - shortcut", " - verknüpfung", " - acceso directo", " - raccourci", " - collegamento", " - atalho", " — ярлык", " - ярлык", " - kısayol", " - 快捷方式", " - ショートカット", " - 바로 가기"].iter().find_map(|s| n.split_once(s)).map_or(n.as_str(), |x| x.0).trim_end_matches(".exe").trim_end_matches(".lnk").replace(['™', '®', '\'', '’'], "");
    let mut o: Vec<(u32, String)> = vec![];
    for w in n.split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()) {
        // „gothic2” to „gothic” i „2”. Liczba przed słowem, więc „Gothic 2” jest przed „Gothic Dodatek”.
        let mut part = String::new();
        for c in w.chars() { if part.chars().next_back().is_some_and(|p| p.is_ascii_digit() != c.is_ascii_digit()) { o.push(token(&part, false)); part.clear(); } part.push(c); }
        o.push(token(&part, !o.is_empty()));
    }
    o
}
fn token(w: &str, roman: bool) -> (u32, String) {
    let r = ["i", "ii", "iii", "iv", "v", "vi", "vii", "viii", "ix", "x", "xi", "xii", "xiii", "xiv", "xv"].iter().position(|r| *r == w).filter(|_| roman).map(|p| p as u32 + 1);
    match r.or_else(|| w.parse().ok()) { Some(n) => (n.min(u32::MAX - 1), String::new()), None => (u32::MAX, w.into()) }
}
/// Programy o podobnym działaniu obok siebie: kolejność z listy słów. Gry i pliki idą tylko według nazw.
fn kind(cat: &str, name: &str) -> usize {
    let n = name.to_lowercase();
    WORDS.iter().filter(|c| c.0 == cat && cat != "Gry").flat_map(|c| c.1).position(|w| word(&n, w)).unwrap_or(usize::MAX)
}

/// Najczęstsze przesunięcie ikon względem siatki.
fn offset(v: impl Iterator<Item = i32>, fallback: i32) -> i32 {
    let mut m: HashMap<i32, usize> = HashMap::new();
    for x in v { *m.entry(x).or_default() += 1; }
    m.into_iter().max_by_key(|(x, n)| (*n, -*x)).map_or(fallback, |x| x.0)
}

/// Układ po porządkach. Niczego nie zmienia.
pub fn plan(icons: &[Icon], modes: &HashMap<String, bool>, remove: &HashSet<String>, lay: &Layout, s: &Screen, desk: &Folders) -> Plan {
    let mut p = Plan::default();
    let mut groups: Vec<Vec<Cell>> = vec![vec![]; CATS.len()];
    let dirs = &desk.0;
    let mut count: HashMap<&str, usize> = HashMap::new();
    for i in icons {
        if remove.contains(&i.path) && (i.own || i.public) { p.remove.push(i.path.clone()); continue; }
        let n = CATS.iter().position(|c| c.0 == i.cat).unwrap_or(11); let c = CATS[n].0;
        let target = desk.has(&i.path);
        if !target && i.leaves(modes) { let c = if i.tucked() { RARE } else { c }; p.moves.push((i.path.clone(), dirs[c].clone())); p.folders.insert(c.into(), dirs[c].clone()); *count.entry(c).or_default() += 1; continue; }
        groups[n].push(Cell { path: i.path.clone(), name: i.name.clone(), cat: c.into(), x: 0, y: 0, col: 0, row: 0, folder: false, count: 0 });
    }
    let folders = CATS.iter().position(|c| c.0 == "Foldery").unwrap();
    for (c, n) in count {
        let path = dirs[c].to_string_lossy().into_owned();
        let old = groups.iter_mut().flatten().find(|x| low(&x.path) == low(&path));
        if let Some(x) = old { (x.folder, x.count) = (true, n); continue; }
        groups[folders].push(Cell { name: dirs[c].file_name().unwrap().to_string_lossy().into_owned(), path, cat: "Foldery".into(), x: 0, y: 0, col: 0, row: 0, folder: true, count: n });
    }
    for g in &mut groups { g.sort_by_cached_key(|c| (!c.folder, kind(&c.cat, &c.name), series(&c.name))); }
    groups.retain(|g| !g.is_empty());

    let (cols, rows) = grid(s);
    let slots = arrange(&groups, icons, lay, s);
    p.over = groups.iter().map(Vec::len).sum::<usize>().saturating_sub(cols * rows);
    let (ox, oy) = origin(icons, s);
    p.cells = groups.into_iter().flatten().zip(slots).filter_map(|(mut c, n)| {
        let n = n?; (c.col, c.row) = ((n / rows) as i32, (n % rows) as i32);
        c.x = s.wx + ox + c.col * s.sx; c.y = s.wy + oy + c.row * s.sy; Some(c)
    }).collect();
    p
}

/// Gdzie użytkownik chce mieć kategorię: lewe górne pole i wysokość bloku. Pola liczone od lewego górnego rogu ekranu.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Anchor { pub c: i32, pub r: i32, pub h: i32 }
/// Własny układ: miejsca kategorii i pojedynczych ikon (ścieżka małymi literami). `first` ma pierwszeństwo, gdy coś się nakłada.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Layout { pub cats: HashMap<String, Anchor>, pub icons: HashMap<String, (i32, i32)>, pub first: Option<String> }
impl Layout {
    pub fn json(&self) -> Value { json!({"cats": self.cats.iter().map(|(k, a)| (k.clone(), json!([a.c, a.r, a.h]))).collect::<serde_json::Map<_, _>>(), "icons": self.icons}) }
    pub fn read(v: &Value) -> Self {
        let n = |x: &Value| x.as_i64().map(|n| n.clamp(-9999, 9999) as i32);
        Self { cats: v["cats"].as_object().into_iter().flatten().filter(|(k, _)| known(k)).filter_map(|(k, a)| Some((k.clone(), Anchor { c: n(&a[0])?, r: n(&a[1])?, h: n(&a[2])? }))).collect(),
            icons: v["icons"].as_object().into_iter().flatten().filter_map(|(k, a)| Some((low(k), (n(&a[0])?, n(&a[1])?)))).collect(), first: v["first"].as_str().map(str::to_owned) }
    }
}
fn grid(s: &Screen) -> (usize, usize) { ((s.ww / s.sx).max(1) as usize, (s.wh / s.sy).max(1) as usize) }
fn origin(icons: &[Icon], s: &Screen) -> (i32, i32) {
    let ours = || icons.iter().filter(|i| i.x >= s.x && i.x < s.x + s.w && i.y >= s.y && i.y < s.y + s.h);
    (offset(ours().map(|i| (i.x - s.wx).rem_euclid(s.sx)), (s.sx - s.icon) / 2), offset(ours().map(|i| (i.y - s.wy).rem_euclid(s.sy)), 2))
}

/// Siatka pulpitu z zajętymi polami. Pole ma numer kolumna * wiersze + wiersz.
struct Grid { cols: usize, rows: usize, used: Vec<bool> }
impl Grid {
    fn new(s: &Screen) -> Self { let (cols, rows) = grid(s); Self { cols, rows, used: vec![false; cols * rows] } }
    fn nearest(&self, c: i32, r: i32) -> Option<usize> {
        (0..self.used.len()).filter(|n| !self.used[*n]).min_by_key(|n| { let (x, y) = ((n / self.rows) as i32 - c, (n % self.rows) as i32 - r); x * x + y * y })
    }
    /// Czy prostokąt jest wolny, razem z odstępem dookoła.
    fn clear(&self, c: usize, r: usize, w: usize, h: usize, gap: usize) -> bool {
        c + w <= self.cols && r + h <= self.rows && (c.saturating_sub(gap)..(c + w + gap).min(self.cols)).all(|x| (r.saturating_sub(gap)..(r + h + gap).min(self.rows)).all(|y| !self.used[x * self.rows + y]))
    }
    fn block(&self, n: usize, h: i32) -> (usize, usize) {
        let h = (h.max(1) as usize).min(self.rows).max(n.div_ceil(self.cols).min(self.rows)); (n.div_ceil(h), h.min(n))
    }
    fn take(&mut self, n: usize) -> usize { self.used[n] = true; n }
}

/// Numer pola dla każdej ikony, w kolejności grup. None, gdy zabrakło miejsca.
fn arrange(groups: &[Vec<Cell>], icons: &[Icon], lay: &Layout, s: &Screen) -> Vec<Option<usize>> {
    let mut g = Grid::new(s); let rows = g.rows;
    let mut out: Vec<Vec<Option<usize>>> = groups.iter().map(|v| vec![None; v.len()]).collect();
    // 1. Ikony ustawione ręcznie.
    let mut pins: Vec<(usize, usize, (i32, i32))> = groups.iter().enumerate().flat_map(|(a, v)| v.iter().enumerate().filter_map(move |(b, c)| lay.icons.get(&low(&c.path)).map(|p| (a, b, *p)))).collect();
    pins.sort_by_key(|p| lay.first.as_deref().is_none_or(|f| low(f) != low(&groups[p.0][p.1].path)));
    for (a, b, (c, r)) in pins { out[a][b] = g.nearest(c, r).map(|n| g.take(n)); }
    // 2. Kategorie z wybranym miejscem, najpierw ta przesunięta jako ostatnia.
    let rest = |out: &Vec<Vec<Option<usize>>>, a: usize| -> Vec<usize> { (0..groups[a].len()).filter(|b| out[a][*b].is_none()).collect() };
    let mut set: Vec<usize> = (0..groups.len()).filter(|a| lay.cats.contains_key(&groups[*a][0].cat)).collect();
    set.sort_by_key(|a| lay.first.as_ref() != Some(&groups[*a][0].cat));
    for a in &set {
        let v = rest(&out, *a); if v.is_empty() { continue; }
        let k = lay.cats[&groups[*a][0].cat]; let (w, h) = g.block(v.len(), k.h);
        let (c, r) = (k.c.clamp(0, g.cols.saturating_sub(w) as i32), k.r.clamp(0, (rows - h) as i32));
        let at = (0..g.cols * rows).map(|n| (n / rows, n % rows)).filter(|p| g.clear(p.0, p.1, w, h, 0)).min_by_key(|p| { let (x, y) = (p.0 as i32 - c, p.1 as i32 - r); x * x + y * y });
        for (i, b) in v.into_iter().enumerate() {
            let n = match at { Some((c, r)) => Some((c + i / h) * rows + r + i % h), None => g.nearest(c + (i / h) as i32, r + (i % h) as i32) };
            out[*a][b] = n.map(|n| g.take(n));
        }
    }
    // 3. Reszta po kolei: od lewej, a kategorie, które już teraz leżą głównie po prawej, od prawej.
    let free: Vec<usize> = (0..groups.len()).filter(|a| !set.contains(a)).collect();
    let right = |a: usize| {
        // Launchery trzymają się gier.
        let cat = match groups[a][0].cat.as_str() { "Launchery gier" if groups.iter().any(|g| g[0].cat == "Gry") => "Gry", c => c };
        let v: Vec<&Icon> = icons.iter().filter(|i| i.cat == cat).collect();
        v.len() > 2 && v.iter().filter(|i| i.x - s.wx > s.ww * 3 / 5).count() * 10 >= v.len() * 6
    };
    let start = (g.used.clone(), out.clone());
    for dense in [false, true] {
        (g.used, out) = start.clone(); let mut fits = true;
        for side in [false, true] {
            let col = |n: usize, cols: usize| if side { cols - 1 - n } else { n };
            let mut cur = 0;
            for a in free.iter().copied().filter(|a| right(*a) == side) {
                let v = rest(&out, a); let n = v.len(); if n == 0 { continue; }
                let mut spots: Option<Vec<usize>> = None;
                if !dense {
                    let ok = |c: usize, r: usize, n: usize| (r.saturating_sub(1)..(r + n + 1).min(rows)).all(|y| !g.used[c * rows + y]);
                    if n <= rows { for k in cur..g.cols { let c = col(k, g.cols); if let Some(r) = (0..=rows - n).find(|r| ok(c, *r, n)) { cur = k; spots = Some((r..r + n).map(|r| c * rows + r).collect()); break; } } }
                    else { let w = n.div_ceil(rows); if let Some(k) = (cur..(g.cols + 1).saturating_sub(w)).find(|k| (*k..k + w).all(|k| ok(col(k, g.cols), 0, rows))) { cur = k + w - 1; spots = Some((0..n).map(|i| col(k + i / rows, g.cols) * rows + i % rows).collect()); } }
                    if spots.is_none() { fits = false; break; }
                }
                let spots = spots.unwrap_or_else(|| (0..g.cols * rows).map(|i| col(i / rows, g.cols) * rows + i % rows).filter(|n| !g.used[*n]).take(n).collect());
                for (b, n) in v.into_iter().zip(spots) { out[a][b] = Some(g.take(n)); }
            }
            if !fits { break; }
        }
        if fits { break; }
    }
    out.into_iter().flatten().collect()
}

struct Rng(u64);
impl Rng { fn below(&mut self, n: usize) -> usize { self.0 ^= self.0 << 13; self.0 ^= self.0 >> 7; self.0 ^= self.0 << 17; (self.0 >> 16) as usize % n.max(1) }
    fn shuffle<T>(&mut self, v: &mut [T]) { for i in (1..v.len()).rev() { let j = self.below(i + 1); v.swap(i, j); } } }
/// Losowy układ dla ikon z podglądu: całe kategorie w losowych miejscach albo każda ikona osobno.
pub fn random(cells: &[Cell], s: &Screen, scatter: bool, seed: u64) -> Layout {
    let mut rng = Rng(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1); for _ in 0..8 { rng.below(2); }
    let mut g = Grid::new(s); let rows = g.rows; let mut l = Layout::default();
    if scatter {
        let mut all: Vec<usize> = (0..g.cols * rows).collect(); rng.shuffle(&mut all);
        l.icons = cells.iter().zip(all).map(|(c, n)| (low(&c.path), ((n / rows) as i32, (n % rows) as i32))).collect();
        return l;
    }
    let mut n: HashMap<&str, usize> = HashMap::new(); for c in cells { *n.entry(&c.cat).or_default() += 1; }
    let mut v: Vec<_> = n.into_iter().collect(); v.sort(); rng.shuffle(&mut v); v.sort_by_key(|x| std::cmp::Reverse(x.1 / 6)); // duże najpierw, bo trudniej je zmieścić
    for (cat, n) in v {
        let mut hs: Vec<usize> = (1..=rows.min(n)).filter(|h| n.div_ceil(*h) <= g.cols && h * 3 >= n.div_ceil(*h)).collect(); rng.shuffle(&mut hs);
        'found: for gap in [1, 0] { for h in &hs {
            let w = n.div_ceil(*h); let at: Vec<usize> = (0..g.cols * rows).filter(|i| g.clear(i / rows, i % rows, w, *h, gap)).collect();
            if at.is_empty() { continue; }
            let i = at[rng.below(at.len())]; let (c, r) = (i / rows, i % rows);
            for x in c..c + w { for y in r..r + h { g.used[x * rows + y] = true; } }
            l.cats.insert(cat.into(), Anchor { c: c as i32, r: r as i32, h: *h as i32 }); break 'found;
        } }
    }
    l
}

/// Wolna nazwa w folderze: „plik.txt”, „plik (2).txt”…
fn free(dir: &Path, name: &str, is_dir: bool, taken: &mut HashSet<String>) -> PathBuf {
    let n = Path::new(name); let is_dir_like = n.extension().is_none() || is_dir;
    let (stem, e) = if is_dir_like { (name.to_owned(), String::new()) } else { (n.file_stem().unwrap().to_string_lossy().into_owned(), format!(".{}", n.extension().unwrap().to_string_lossy())) };
    (1..).map(|i| dir.join(if i == 1 { name.to_owned() } else { format!("{stem} ({i}){e}") }))
        .find(|p| fs::symlink_metadata(p).is_err() && taken.insert(low(&p.to_string_lossy()))).unwrap()
}
fn file_name(p: &str) -> String { Path::new(p).file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default() }

/// Przenosi bez nadpisywania. Między dyskami tylko pliki: kopia, porównanie, dopiero potem usunięcie oryginału.
fn carry(from: &Path, to: &Path) -> Result<(), String> {
    if fs::symlink_metadata(to).is_ok() { return Err(tr!("miejsce docelowe jest zajęte").into()); }
    let Err(e) = fs::rename(from, to) else { return Ok(()) };
    let say = |e: std::io::Error| match e.raw_os_error() { Some(5) => tr!("brak uprawnień albo jest używane przez inny program").to_string(), Some(32) => tr!("jest używane przez inny program").into(), Some(2 | 3) => tr!("już tego nie ma").into(), _ => e.to_string() };
    if e.raw_os_error() != Some(17) || !from.is_file() { return Err(say(e)); }
    let r = (|| { fs::copy(from, to)?; Ok(fs::metadata(from)?.len() == fs::metadata(to)?.len() && same(from, to)?) })();
    match r {
        Ok(true) => fs::remove_file(from).map_err(|e| { let _ = fs::remove_file(to); say(e) }),
        Ok(false) => { let _ = fs::remove_file(to); Err(tr!("kopia różni się od oryginału").into()) }
        Err(e) => { let _ = fs::remove_file(to); Err(say(e)) }
    }
}
fn same(a: &Path, b: &Path) -> std::io::Result<bool> {
    use std::io::Read;
    let (mut a, mut b) = (fs::File::open(a)?, fs::File::open(b)?); let (mut x, mut y) = (vec![0; 1 << 20], vec![0; 1 << 20]);
    loop {
        let n = a.read(&mut x)?;
        if n == 0 { return Ok(b.read(&mut y)? == 0); }
        if b.read_exact(&mut y[..n]).is_err() || x[..n] != y[..n] { return Ok(false); }
    }
}

#[derive(Clone, Debug, Default)]
pub struct Backup { pub id: String, pub auto: bool, pub pos: Vec<(String, i32, i32)>, pub moves: Vec<(String, String)>, pub removed: Vec<(String, String)>, pub made: Vec<String> }
#[derive(Default, Debug)]
pub struct Report { pub moved: usize, pub removed: usize, pub placed: usize, pub failed: Vec<(String, String)> }

impl Dirs {
    fn file(&self, id: &str) -> PathBuf { self.store.join(id).join("dane.json") }
    fn save(&self, b: &Backup) -> Result<(), String> {
        let f = self.file(&b.id); let tmp = f.with_extension("tmp");
        let text = json!({"auto": b.auto, "pos": b.pos, "moves": b.moves, "removed": b.removed, "made": b.made}).to_string();
        fs::create_dir_all(f.parent().unwrap()).and_then(|_| fs::write(&tmp, &text)).and_then(|_| fs::rename(&tmp, &f)).map_err(|e| tr!("Nie udało się zapisać kopii pulpitu: {1}", e))?;
        if fs::read_to_string(&f).is_ok_and(|t| t == text) { Ok(()) } else { Err(tr!("Zapisana kopia pulpitu jest niepełna.").into()) }
    }
    /// Zapisane kopie, od najnowszej.
    pub fn backups(&self) -> Vec<Backup> {
        let pairs = |v: &Value| v.as_array().into_iter().flatten().filter_map(|x| Some((x[0].as_str()?.to_owned(), x[1].as_str()?.to_owned()))).collect();
        let mut o: Vec<Backup> = fs::read_dir(&self.store).into_iter().flatten().flatten().filter_map(|d| {
            let id = d.file_name().to_string_lossy().into_owned();
            let v: Value = serde_json::from_slice(&fs::read(self.file(&id)).ok()?).ok()?;
            Some(Backup { auto: v["auto"] == true, moves: pairs(&v["moves"]), removed: pairs(&v["removed"]), made: v["made"].as_array().into_iter().flatten().filter_map(|x| x.as_str().map(str::to_owned)).collect(),
                pos: v["pos"].as_array().into_iter().flatten().filter_map(|x| Some((x[0].as_str()?.to_owned(), x[1].as_i64()? as i32, x[2].as_i64()? as i32))).collect(), id })
        }).collect();
        o.sort_by(|a, b| b.id.cmp(&a.id)); o
    }
    fn refresh(&self, v: &dyn View, dirs: &[String]) { v.changed(&self.user); v.changed(&self.public); for d in dirs { v.changed(Path::new(d)); } }
    /// Eksplorator pokazuje zmiany z opóźnieniem, a świeżo dodane ikony ustawia po swojemu, więc sprawdzamy i powtarzamy.
    fn settle(&self, v: &dyn View, want: &[(String, i32, i32)], gone: &HashSet<String>) -> Result<usize, String> {
        for _ in 0..40 {
            let have: HashSet<String> = v.list()?.iter().map(|r| low(&r.path)).collect();
            if want.iter().all(|w| have.contains(&low(&w.0)) || fs::symlink_metadata(&w.0).is_err()) && !have.iter().any(|h| gone.contains(h)) { break; }
            thread::sleep(Duration::from_millis(150));
        }
        let mut ok = 0;
        for n in 0..4 {
            let now: HashMap<String, (i32, i32)> = v.list()?.into_iter().map(|r| (low(&r.path), (r.x, r.y))).collect();
            let bad: Vec<_> = want.iter().filter(|w| now.get(&low(&w.0)).is_some_and(|p| (p.0 - w.1).abs() > 8 || (p.1 - w.2).abs() > 8)).cloned().collect();
            ok = want.iter().filter(|w| now.contains_key(&low(&w.0))).count() - bad.len();
            if bad.is_empty() || n == 3 { break; }
            v.place(&bad)?;
            thread::sleep(Duration::from_millis(120));
        }
        Ok(ok)
    }

    /// Zapisuje kopię, a dopiero potem zmienia pulpit.
    pub fn apply(&self, v: &dyn View, p: &Plan, id: &str) -> Result<Report, String> {
        if p.over > 0 { return Err(tr!("Ikony nie mieszczą się na ekranie. Zbierz więcej kategorii w folderach.").into()); }
        let mut b = Backup { id: id.into(), auto: v.auto(None)?, pos: v.list()?.into_iter().map(|r| (r.path, r.x, r.y)).collect(), ..Default::default() };
        let bin = self.store.join(id).join(tr!("Usunięte z pulpitu"));
        let mut taken = HashSet::new();
        let ours = |f: &str| parent_is(f, &self.user) || parent_is(f, &self.public);
        for f in p.remove.iter().filter(|f| ours(f)) { b.removed.push((f.clone(), free(&bin, &file_name(f), Path::new(f).is_dir(), &mut taken).to_string_lossy().into_owned())); }
        for (f, d) in p.moves.iter().filter(|m| parent_is(&m.0, &self.user)) {
            if !d.exists() && !b.made.contains(&d.to_string_lossy().into_owned()) { b.made.push(d.to_string_lossy().into_owned()); }
            b.moves.push((f.clone(), free(d, &file_name(f), Path::new(f).is_dir(), &mut taken).to_string_lossy().into_owned()));
        }
        // Plan przeniesień jest zapisany przed pierwszą zmianą, więc nawet przerwane porządki da się cofnąć.
        self.save(&b)?;
        let mut r = Report::default();
        if !b.removed.is_empty() { fs::create_dir_all(&bin).map_err(|e| tr!("Nie udało się utworzyć folderu kopii: {1}", e))?; }
        for d in &b.made { fs::create_dir_all(d).map_err(|e| tr!("Nie udało się utworzyć folderu {1}: {2}", d, e))?; }
        let mut gone = HashSet::new();
        let mut run = |list: &mut Vec<(String, String)>, n: &mut usize| list.retain(|(f, t)| match carry(Path::new(f), Path::new(t)) {
            Ok(()) => { *n += 1; gone.insert(low(f)); true }
            Err(e) => { r.failed.push((file_name(f), e)); false }
        });
        let (mut a, mut c) = (0, 0);
        run(&mut b.removed, &mut a); run(&mut b.moves, &mut c);
        (r.removed, r.moved) = (a, c);
        b.made.retain(|d| fs::remove_dir(d).is_err()); // pusty folder, gdy nic się nie przeniosło
        self.save(&b)?;
        let mut f = self.prefs(); f.folders.extend(p.folders.iter().filter(|x| x.1.is_dir()).map(|(c, d)| (c.clone(), d.clone()))); self.save_prefs(&f);
        self.refresh(v, &[]);
        if b.auto { v.auto(Some(false))?; }
        let want: Vec<_> = p.cells.iter().map(|c| (c.path.clone(), c.x, c.y)).collect();
        r.placed = self.settle(v, &want, &gone)?;
        Ok(r)
    }

    /// Przywraca cały pulpit z kopii: pliki, usunięte rzeczy i położenie ikon.
    pub fn undo(&self, v: &dyn View, id: &str) -> Result<Report, String> {
        let mut b = self.backups().into_iter().find(|b| b.id == id).ok_or(tr!("Nie znalazłem tej kopii."))?;
        let mut r = Report::default(); let (mut a, mut c) = (0, 0);
        let mut back = |list: &mut Vec<(String, String)>, n: &mut usize| list.retain(|(f, t)| {
            // Przerwane porządki: plik nigdy nie opuścił pulpitu.
            if fs::symlink_metadata(t).is_err() && fs::symlink_metadata(f).is_ok() { return false; }
            match carry(Path::new(t), Path::new(f)) { Ok(()) => { *n += 1; false } Err(e) => { r.failed.push((file_name(f), e)); true } }
        });
        back(&mut b.removed, &mut a); back(&mut b.moves, &mut c);
        (r.removed, r.moved) = (a, c);
        let made = b.made.clone();
        b.made.retain(|d| Path::new(d).exists() && fs::remove_dir(d).is_err());
        self.refresh(v, &made);
        if !b.auto { r.placed = self.settle(v, &b.pos, &HashSet::new())?; }
        v.auto(Some(b.auto))?;
        if r.failed.is_empty() { self.forget(&b.id); } else { self.save(&b)?; }
        Ok(r)
    }

    /// Przywraca jedną rzecz usuniętą z pulpitu.
    pub fn restore(&self, v: &dyn View, id: &str, from: &str) -> Result<(), String> {
        let mut b = self.backups().into_iter().find(|b| b.id == id).ok_or(tr!("Nie znalazłem tej kopii."))?;
        let n = b.removed.iter().position(|x| x.0 == from).ok_or(tr!("Tej rzeczy nie ma już w kopii."))?;
        carry(Path::new(&b.removed[n].1), Path::new(from))?;
        b.removed.remove(n);
        self.save(&b)?; self.refresh(v, &[]);
        Ok(())
    }
    /// Usuwa opis kopii i puste foldery. Folder, w którym coś jeszcze jest, zostaje.
    fn forget(&self, id: &str) {
        let _ = fs::remove_file(self.file(id));
        for n in crate::lang::every("Usunięte z pulpitu") { let _ = fs::remove_dir(self.store.join(id).join(n)); } let _ = fs::remove_dir(self.store.join(id));
    }
}

/// Sztuczny pulpit do testów: ikony to pliki w dwóch folderach, a położenie jest w pamięci.
#[cfg(debug_assertions)]
pub struct Fake { pub dirs: [PathBuf; 2], pub pos: std::sync::Mutex<HashMap<String, (i32, i32)>>, pub auto: std::sync::atomic::AtomicBool }
#[cfg(debug_assertions)]
impl Fake {
    pub fn new(user: &Path, public: &Path) -> Self { Self { dirs: [user.into(), public.into()], pos: Default::default(), auto: Default::default() } }
    pub fn screen() -> Screen { Screen { w: 1920, h: 1080, ww: 1920, wh: 1040, sx: 100, sy: 100, icon: 48, screens: 1, ..Default::default() } }
}
#[cfg(debug_assertions)]
impl View for Fake {
    fn list(&self) -> Result<Vec<Raw>, String> {
        let mut pos = self.pos.lock().unwrap();
        let mut v: Vec<PathBuf> = self.dirs.iter().flat_map(|d| fs::read_dir(d).into_iter().flatten().flatten().map(|e| e.path())).collect(); v.sort();
        let mut o = vec![Raw { path: "::{KOSZ}".into(), name: "Kosz".into(), x: 0, y: 0 }];
        o.extend(v.into_iter().map(|p| { let n = p.file_name().unwrap().to_string_lossy().into_owned(); Raw { name: n.strip_suffix(".lnk").or(n.strip_suffix(".url")).unwrap_or(&n).into(), path: p.to_string_lossy().into_owned(), x: 0, y: 0 } }));
        for r in &mut o {
            let k = low(&r.path);
            if !pos.contains_key(&k) { let used: HashSet<_> = pos.values().copied().collect(); let f = (0..).map(|n| (26 + n / 10 * 100, 2 + n % 10 * 100)).find(|c| !used.contains(c)).unwrap(); pos.insert(k.clone(), f); }
            (r.x, r.y) = pos[&k];
        }
        Ok(o)
    }
    fn place(&self, at: &[(String, i32, i32)]) -> Result<(), String> { let mut p = self.pos.lock().unwrap(); for a in at { p.insert(low(&a.0), (a.1, a.2)); } Ok(()) }
    fn auto(&self, set: Option<bool>) -> Result<bool, String> { use std::sync::atomic::Ordering::*; let w = self.auto.load(SeqCst); if let Some(s) = set { self.auto.store(s, SeqCst); } Ok(w) }
    fn changed(&self, _: &Path) {}
}
