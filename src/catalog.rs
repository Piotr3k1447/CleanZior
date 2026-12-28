//! Co wolno zaproponować do usunięcia i jak to opisać.
use crate::tr;
use crate::{engine::{measure, Item, Target}, paths::AppPaths, win};
use rayon::prelude::*;
use std::{collections::HashSet, fs, path::{Path, PathBuf}};

const AI: &str = "Narzędzia AI";
const WIN: &str = "Windows i pliki tymczasowe";
const WEB: &str = "Przeglądarki i komunikatory";
const GAMES: &str = "Gry i grafika";
const DEV: &str = "Programowanie";

const CHROMIUM: &[&str] = &["Cache", "Code Cache", "GPUCache", "GrShaderCache", "ShaderCache", "GraphiteDawnCache", "DawnCache",
    "DawnGraphiteCache", "DawnWebGPUCache", "GPUPersistentCache", "System Cache", r"Crashpad\reports"];

fn name(p: &Path) -> String { p.file_name().unwrap_or_default().to_string_lossy().into_owned() }
fn dirs(d: &Path) -> Vec<PathBuf> {
    fs::read_dir(d).map(|r| r.flatten().filter(|e| e.file_type().is_ok_and(|t| t.is_dir())).map(|e| e.path()).collect()).unwrap_or_default()
}
fn all(p: PathBuf) -> Target { Target { path: p, contents: true, min_age: 0, exclude: vec![] } }
fn aged(p: PathBuf, h: i64) -> Target { Target { min_age: h, ..all(p) } }
fn whole(p: PathBuf) -> Target { Target { contents: false, ..all(p) } }
fn within(root: &Path, names: &[&str]) -> Vec<Target> { names.iter().map(|n| all(root.join(n))).collect() }
fn chromium(root: &Path) -> Vec<Target> {
    let mut v = within(root, CHROMIUM);
    for d in dirs(root) { let n = name(&d); if n == "Default" || n.starts_with("Profile ") { v.extend(within(&d, CHROMIUM)); } }
    v
}
fn electron(root: &Path) -> Vec<Target> {
    let mut v = within(root, CHROMIUM);
    v.extend(within(root, &["CachedData", "CachedExtensionVSIXs", "logs"]));
    for d in dirs(&root.join("Partitions")) { v.extend(within(&d, CHROMIUM)); }
    v
}

struct B(Vec<Item>);
impl B {
    fn add(&mut self, group: &'static str, name: impl Into<String>, desc: impl Into<String>, safe: bool, procs: &[&'static str], targets: Vec<Target>) -> &mut Item {
        self.0.push(Item { group, name: name.into(), desc: desc.into(), safe, admin: false, bin: None, procs: procs.to_vec(), targets, size: 0, files: 0, top: vec![] });
        self.0.last_mut().unwrap()
    }
}

pub fn build(p: &AppPaths) -> Vec<Item> {
    let mut b = B(vec![]);
    ai(p, &mut b); windows(p, &mut b); browsers(p, &mut b); games(p, &mut b); dev(p, &mut b);
    b.0
}

fn claude_packages(p: &AppPaths) -> Vec<PathBuf> { dirs(&p.local.join("Packages")).into_iter().filter(|d| name(d).starts_with("Claude_")).collect() }

fn ai(p: &AppPaths, b: &mut B) {
    let mut claude = dirs(&p.local.join("Claude-Data"));
    claude.push(p.roaming.join("Claude"));
    claude.extend(claude_packages(p).iter().map(|d| d.join(r"LocalCache\Roaming\Claude")));
    let mut t: Vec<_> = claude.iter().flat_map(|d| electron(d)).collect();
    t.push(all(p.local.join(r"Claude\logs")));
    b.add(AI, tr!("Claude: cache i logi"), tr!("Pamięć podręczna i dzienniki aplikacji. Rozmowy, projekty i logowanie zostają."), true, &["claude"], t);
    b.add(AI, tr!("Claude: stare pliki robocze sesji"), tr!("Foldery robocze sesji nieużywane od ponad 48 godzin. Mogą zawierać pliki, które Claude dla Ciebie przygotował, więc zajrzyj do nich przed usunięciem."),
        false, &[], vec![aged(p.temp.join(r"claude\s"), 48)]);
    let vm = claude.iter().flat_map(|d| dirs(&d.join("vm_bundles"))).filter(|d| name(d).ends_with(".bundle"))
        .map(|d| Target { exclude: vec!["sessiondata.vhdx".into()], ..all(d) }).collect();
    b.add(AI, tr!("Claude: maszyna wirtualna Cowork"), tr!("Obraz systemu dla trybu Cowork. Claude powinien pobrać go ponownie, gdy będzie potrzebny. Dane sesji zostają."), false, &["claude"], vm);
    b.add(AI, tr!("Trae: cache i logi"), tr!("Pamięć podręczna i dzienniki. Projekty, historia i ustawienia zostają."), true, &["trae"], electron(&p.roaming.join("Trae")));
    b.add(AI, tr!("Codex: pliki tymczasowe"), tr!("Pliki tymczasowe starsze niż 24 godziny. Sesje zostają."), true, &["codex"], vec![aged(p.profile.join(r".codex\.tmp"), 24)]);
    b.add(AI, tr!("Ollama: pobrane aktualizacje"), tr!("Instalatory aktualizacji starsze niż 24 godziny."), true, &["ollama", "ollama app"], vec![aged(p.local.join(r"Ollama\updates_v2"), 24)]);
    ollama(p, b);
    for d in dirs(&p.profile.join(r".cache\huggingface\hub")) {
        if let Some(n) = name(&d).strip_prefix("models--") {
            b.add(AI, tr!("Model Hugging Face: {1}", n.replace("--", "/")), tr!("Pobrany model AI. Usuń, jeśli już z niego nie korzystasz. Można go pobrać ponownie."), false, &["llama-server", "llama-cli"], vec![whole(d)]);
        }
    }
}

fn files_rec(d: &Path, out: &mut Vec<PathBuf>) -> std::io::Result<()> {
    for e in fs::read_dir(d)? { let e = e?; if e.file_type()?.is_dir() { files_rec(&e.path(), out)?; } else { out.push(e.path()); } }
    Ok(())
}

/// Modele Ollama dzielą pliki, więc usuwamy tylko te, których nie używa żaden inny model.
fn ollama(p: &AppPaths, b: &mut B) {
    let root = p.profile.join(r".ollama\models");
    let mut files = vec![];
    if files_rec(&root.join("manifests"), &mut files).is_err() { return; }
    let mut models: Vec<(PathBuf, HashSet<String>)> = vec![];
    for f in files {
        // Nieczytelny manifest: nie wiadomo, co jest współdzielone, więc nie proponujemy żadnego modelu.
        let Some(j) = fs::read(&f).ok().and_then(|d| serde_json::from_slice::<serde_json::Value>(&d).ok()) else { return };
        let Some(layers) = j["layers"].as_array() else { return };
        models.push((f, layers.iter().chain([&j["config"]]).filter_map(|l| l["digest"].as_str().map(str::to_owned)).collect()));
    }
    for (i, (man, blobs)) in models.iter().enumerate() {
        let mut t = vec![whole(man.clone())];
        for d in blobs {
            let hex = d.strip_prefix("sha256:").filter(|h| !h.is_empty() && h.bytes().all(|c| c.is_ascii_alphanumeric()));
            let shared = models.iter().enumerate().any(|(j, m)| j != i && m.1.contains(d));
            if let (Some(h), false) = (hex, shared) { t.push(whole(root.join("blobs").join(format!("sha256-{h}")))); }
        }
        let title = tr!("Model Ollama: {1}:{2}", name(man.parent().unwrap_or(man)), name(man));
        b.add(AI, title, tr!("Pobrany model AI. Usuń, jeśli już z niego nie korzystasz. Można go pobrać ponownie."), false, &["ollama", "ollama app"], t);
    }
}

fn windows(p: &AppPaths, b: &mut B) {
    // Duże foldery w Temp pokazujemy osobno, żeby było widać, co dokładnie zniknie.
    let cutoff = win::now() - 24 * 36_000_000_000;
    let big: Vec<PathBuf> = dirs(&p.temp).into_par_iter().filter(|d| {
        if name(d).eq_ignore_ascii_case("claude") { return false; }
        let m = measure(&win::long(d));
        m.size >= 500 << 20 && m.complete && m.newest <= cutoff
    }).collect();
    let mut exclude: Vec<String> = vec!["claude".into()];
    for d in big {
        exclude.push(name(&d).to_lowercase());
        b.add(WIN, tr!("Duży folder w Temp: {1}", name(&d)), tr!("Leży w plikach tymczasowych od ponad doby. Pokazuję go osobno, aby można było sprawdzić, co w nim jest."), false, &[], vec![Target { min_age: 24, ..whole(d) }]);
    }
    b.add(WIN, tr!("Pliki tymczasowe użytkownika"), tr!("Zawartość folderu Temp starsza niż 24 godziny. Używane pliki są pomijane."), true, &[], vec![Target { exclude, ..aged(p.temp.clone(), 24) }]);
    let wer = |r: &Path| vec![all(r.join(r"Microsoft\Windows\WER\ReportArchive")), all(r.join(r"Microsoft\Windows\WER\ReportQueue"))];
    let mut t = wer(&p.local); t.push(all(p.local.join("CrashDumps")));
    b.add(WIN, tr!("Raporty o awariach"), tr!("Zrzuty pamięci i raporty błędów programów."), true, &[], t);
    b.add(WIN, tr!("Pliki tymczasowe Windows"), tr!("Systemowy folder Temp, pozycje starsze niż 24 godziny."), true, &[], vec![aged(p.windows.join("Temp"), 24)]).admin = true;
    b.add(WIN, tr!("Pobrane aktualizacje Windows"), tr!("Pliki instalacyjne starsze niż 3 dni. Windows pobierze je ponownie, jeśli będą potrzebne."), true, &[], vec![aged(p.windows.join(r"SoftwareDistribution\Download"), 72)]).admin = true;
    let mut t = wer(&p.program_data);
    t.extend([whole(p.windows.join("MEMORY.DMP")), all(p.windows.join("Minidump")), all(p.windows.join("LiveKernelReports"))]);
    b.add(WIN, tr!("Systemowe zrzuty awarii"), tr!("Zrzuty pamięci po awariach systemu i raporty błędów."), true, &[], t).admin = true;
    if p.recycle_bin {
        for (d, _) in win::drives() {
            let title = tr!("Kosz na dysku {1}", &d[..2]);
            b.add(WIN, title, tr!("Usunięte wcześniej pliki. Po opróżnieniu Kosza nie da się ich przywrócić."), false, &[], vec![]).bin = Some(d);
        }
    }
}

fn browsers(p: &AppPaths, b: &mut B) {
    let d = &tr!("Tylko pamięć podręczna. Hasła, zakładki, historia i zalogowane konta zostają.");
    let opera = [&p.local, &p.roaming].iter().flat_map(|r| dirs(&r.join("Opera Software"))).flat_map(|x| chromium(&x)).collect();
    b.add(WEB, tr!("Opera: cache"), d, true, &["opera"], opera);
    b.add(WEB, tr!("Edge: cache"), d, true, &["msedge"], chromium(&p.local.join(r"Microsoft\Edge\User Data")));
    b.add(WEB, tr!("Chrome: cache"), d, true, &["chrome"], chromium(&p.local.join(r"Google\Chrome\User Data")));
    b.add(WEB, tr!("Brave: cache"), d, true, &["brave"], chromium(&p.local.join(r"BraveSoftware\Brave-Browser\User Data")));
    b.add(WEB, tr!("Firefox: cache"), d, true, &["firefox"], dirs(&p.local.join(r"Mozilla\Firefox\Profiles")).iter().flat_map(|x| within(x, &["cache2", "startupCache"])).collect());
    b.add(WEB, tr!("Discord: cache"), tr!("Pamięć podręczna obrazów i skryptów. Logowanie zostaje."), true, &["discord"], electron(&p.roaming.join("discord")));
    b.add(WEB, tr!("Steam: cache przeglądarki"), tr!("Pamięć podręczna sklepu i społeczności. Gry zostają."), true, &["steam"], chromium(&p.local.join(r"Steam\htmlcache")));
}

fn games(p: &AppPaths, b: &mut B) {
    let mut t = within(&p.local.join("AMD"), &["DxcCache", "DxCache", "OglCache", "VkCache"]);
    t.extend(within(&p.local.join("NVIDIA"), &["DXCache", "GLCache"]));
    t.push(all(p.local.join("D3DSCache")));
    b.add(GAMES, tr!("Cache shaderów karty graficznej"), tr!("Sterownik zbuduje go ponownie. Gry mogą na początku chwilowo przycinać."), true, &[], t);
    let l = &tr!("Przygotowane dane i shadery gry. Launcher prawdopodobnie zbuduje je od nowa, co może długo potrwać. Zamknij go przed czyszczeniem.");
    b.add(GAMES, tr!("Cache launchera jaxe"), l, false, &["jaxe"], vec![all(p.local.join(r"jaxe\cache"))]);
    b.add(GAMES, tr!("Cache launchera VIctoryBogdy"), l, false, &["victorybogdy"], vec![all(p.local.join(r"VIctoryBogdy\bogdy-cache"))]);
    b.add(GAMES, tr!("Cache launchera VODKA"), l, false, &["vodka"], vec![all(p.roaming.join(r"app.skuza.vodka\cache"))]);
    b.add(GAMES, tr!("Instalatory sterowników AMD"), tr!("Rozpakowane pliki w folderze AMD na dysku systemowym. Zainstalowane sterowniki działają dalej."), false, &[], vec![all(p.drive.join("AMD"))]);
}

fn dev(p: &AppPaths, b: &mut B) {
    // Programy uruchamiane z aplikacji Claude trzymają część cache w jej prywatnym folderze.
    let mut locals = vec![p.local.clone()];
    locals.extend(claude_packages(p).iter().map(|d| d.join(r"LocalCache\Local")));
    let vc = p.profile.join("vcpkg");
    b.add(DEV, tr!("vcpkg: pliki budowania"), tr!("Foldery buildtrees i packages. Zainstalowane biblioteki zostają."), true, &["vcpkg"], within(&vc, &["buildtrees", "packages"]));
    let mut t = vec![all(vc.join("downloads"))];
    t.extend(locals.iter().flat_map(|l| within(&l.join("vcpkg"), &["archives", "downloads"])));
    b.add(DEV, tr!("vcpkg: pobrane archiwa"), tr!("Pobrane źródła, narzędzia i gotowe paczki. Pobiorą się lub zbudują ponownie."), true, &["vcpkg"], t);
    b.add(DEV, tr!("pip, npm i uv: cache"), tr!("Pobrane paczki. Zainstalowane programy działają dalej."), true, &["pip", "npm", "node", "uv"],
        locals.iter().flat_map(|l| within(l, &[r"pip\cache", r"npm-cache\_cacache", r"uv\cache"])).collect());
    b.add(DEV, tr!("NuGet: cache pobierania"), tr!("Pamięć podręczna zapytań. Pakiety projektów zostają."), true, &["devenv"], vec![all(p.local.join(r"NuGet\v3-cache"))]);
    b.add(DEV, tr!("NuGet: pakiety"), tr!("Pakiety używane przez projekty .NET. Przy następnej kompilacji pobiorą się ponownie."), false, &["devenv", "msbuild"], vec![all(p.profile.join(r".nuget\packages"))]);
    b.add(DEV, tr!("VS Code: cache i logi"), tr!("Ustawienia, rozszerzenia i projekty zostają."), true, &["code"], electron(&p.roaming.join("Code")));
    for avd in dirs(&p.profile.join(r".android\avd")) {
        b.add(DEV, tr!("Emulator Android: zapisany stan"), tr!("{1}. Emulator uruchomi się od zera. Jego aplikacje i dane zostają.", name(&avd)), false, &["emulator", "qemu-system-x86_64"], vec![all(avd.join("snapshots"))]);
    }
    let found: Vec<PathBuf> = ["Desktop", "Documents", "source"].par_iter().flat_map(|r| builds(&p.profile.join(r), 0)).collect();
    for d in found {
        let proj = d.parent().unwrap_or(&d);
        let rel = proj.strip_prefix(&p.profile).unwrap_or(proj).to_string_lossy().into_owned();
        b.add(DEV, tr!("Biblioteki projektu: {1}", rel), tr!("Folder {1}. Kod projektu zostaje, ale biblioteki trzeba będzie pobrać lub zbudować ponownie.", name(&d)),
            false, &["devenv", "cmake", "msbuild", "node"], vec![whole(d)]);
    }
}

fn builds(dir: &Path, depth: u32) -> Vec<PathBuf> {
    dirs(dir).into_par_iter().flat_map(|d| {
        let n = name(&d);
        match n.as_str() {
            ".git" | ".claude" => vec![],
            "vcpkg_installed" | "node_modules" => {
                let marker = dir.join(if n == "node_modules" { "package.json" } else { "CMakeCache.txt" });
                if marker.is_file() && measure(&win::long(&d)).size >= 200 << 20 { vec![d] } else { vec![] }
            }
            _ if depth < 6 => builds(&d, depth + 1),
            _ => vec![],
        }
    }).collect()
}
