//! Języki. Teksty w kodzie są po polsku i służą za klucze, a każdy inny język to jeden plik `lang/<kod>.json`.
//! Brakujący tekst pokazuje się po angielsku. Pliki w folderze `lang` obok programu działają bez kompilacji.
use crate::win;
use serde_json::{json, Value};
use std::{collections::HashMap, fs, path::Path, sync::{Arc, LazyLock, RwLock}};

pub struct Lang { pub code: String, pub name: String, /** format liczb i dat */ pub locale: String, /** kolejność form liczby mnogiej w tłumaczeniach */ pub plural: Vec<String>, pub texts: HashMap<String, String> }
include!(concat!(env!("OUT_DIR"), "/langs.rs")); // const BUILT: &[&str]

fn marks(s: &str) -> Vec<&str> { let mut v: Vec<&str> = s.match_indices('{').filter_map(|(i, _)| s.get(i..i + 3)).filter(|m| m.ends_with('}')).collect(); v.sort(); v.dedup(); v }
pub fn parse(text: &str) -> Option<Lang> {
    let v: Value = serde_json::from_str(text.trim_start_matches('\u{feff}')).ok()?; let s = |k: &str| v[k].as_str().map(str::to_owned);
    let code = s("code").filter(|c| !c.is_empty() && c.len() < 12 && c.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-'))?;
    Some(Lang { name: s("name")?, locale: s("locale").unwrap_or_else(|| code.clone()), plural: v["plural"].as_array().into_iter().flatten().filter_map(|x| x.as_str().map(str::to_owned)).collect(),
        // Tłumaczenie z innymi wstawkami niż oryginał gubiłoby dane, więc go nie używamy.
        texts: v["texts"].as_object()?.iter().filter_map(|(k, x)| Some((k.clone(), x.as_str().filter(|x| !x.is_empty() && marks(x) == marks(k))?.to_owned()))).collect(), code })
}
static ALL: LazyLock<Vec<Arc<Lang>>> = LazyLock::new(|| {
    let mut v: Vec<Lang> = BUILT.iter().filter_map(|t| parse(t)).collect();
    if let Some(d) = std::env::current_exe().ok().and_then(|e| Some(e.parent()?.join("lang"))) {
        for f in fs::read_dir(d).into_iter().flatten().flatten().map(|e| e.path()).filter(|p| p.extension().is_some_and(|e| e == "json")) {
            if let Some(l) = fs::metadata(&f).ok().filter(|m| m.len() < 1 << 20).and_then(|_| fs::read_to_string(&f).ok()).and_then(|t| parse(&t)) { v.retain(|x| x.code != l.code); v.push(l); }
        }
    }
    let en = v.iter().find(|l| l.code == "en").map(|l| l.texts.clone()).unwrap_or_default();
    for l in v.iter_mut().filter(|l| l.code != "pl") { for (k, t) in &en { if !l.texts.contains_key(k) { let t = if k.contains('|') { let last = t.rsplit('|').next().unwrap_or(t); vec![last; l.plural.len().max(1)].join("|") } else { t.clone() }; l.texts.insert(k.clone(), t); } } }
    v.sort_by_key(|l| (l.code != "pl", l.code != "en", l.name.to_lowercase())); v.into_iter().map(Arc::new).collect()
});
static NOW: RwLock<Option<Arc<Lang>>> = RwLock::new(None);

pub fn all() -> &'static [Arc<Lang>] { &ALL }
/// Najlepszy język dla kodu z Windows, np. „pt-PT” dostaje portugalski, a „pl-PL” polski.
pub fn best(tag: &str) -> Option<Arc<Lang>> {
    let t = tag.to_lowercase(); let main = |s: &str| s.split('-').next().unwrap_or("").to_owned();
    // Chiński tradycyjny ma inne pismo, więc nie udajemy, że to uproszczony.
    if main(&t) == "zh" && ["tw", "hk", "mo", "hant"].iter().any(|x| t.split('-').any(|p| p == *x)) && !ALL.iter().any(|l| l.code.to_lowercase() == t) { return None; }
    ALL.iter().find(|l| l.code.to_lowercase() == t).or_else(|| ALL.iter().find(|l| main(&l.code.to_lowercase()) == main(&t))).cloned()
}
pub fn set(code: &str) -> bool { let l = ALL.iter().find(|l| l.code == code).cloned(); let ok = l.is_some(); if ok { *NOW.write().unwrap() = l; } ok }
/// Zapisany wybór, potem język Windows, a na końcu angielski.
pub fn init(data: &Path) {
    #[cfg(debug_assertions)] if let Ok(c) = std::env::var("CLEANER_TEST_LANG") { if set(&c) { return; } }
    let saved = fs::read_to_string(data.join("jezyk.txt")).ok().map(|s| s.trim().to_owned());
    if saved.is_some_and(|s| set(&s)) { return; }
    let l = win::ui_languages().iter().find_map(|t| best(t)).map_or("en".into(), |l| l.code.clone()); set(&l);
}
pub fn save(data: &Path, code: &str) { let _ = fs::create_dir_all(data); let _ = fs::write(data.join("jezyk.txt"), code); }

pub fn tr(key: &str) -> String { NOW.read().unwrap().as_ref().and_then(|l| l.texts.get(key).cloned()).unwrap_or_else(|| key.to_owned()) }
pub fn fill(key: &str, a: &[String]) -> String {
    let t = tr(key); let mut o = String::with_capacity(t.len() + 32); let mut r = t.as_str();
    while let Some(i) = r.find('{') {
        o.push_str(&r[..i]);
        match r.get(i + 1..i + 3).filter(|m| m.ends_with('}')).and_then(|m| m[..1].parse::<usize>().ok()).and_then(|n| a.get(n.wrapping_sub(1))) { Some(x) => { o.push_str(x); r = &r[i + 3..]; } None => { o.push('{'); r = &r[i + 1..]; } }
    }
    o + r
}
fn form(code: &str, n: usize) -> &'static str {
    let (a, b) = (n % 10, n % 100); let few = (2..=4).contains(&a) && !(12..=14).contains(&b);
    match code.split('-').next().unwrap_or("") { "pl" => if n == 1 { "one" } else if few { "few" } else { "many" }, "ru" | "uk" => if a == 1 && b != 11 { "one" } else if few { "few" } else { "many" },
        "zh" | "ja" | "ko" => "other", "fr" | "pt" => if n < 2 { "one" } else { "other" }, _ => if n == 1 { "one" } else { "other" } }
}
/// Liczba ze słowem w dobrej formie. Kluczem w pliku językowym są trzy polskie formy: „plik|pliki|plików”.
pub fn plural(n: usize, a: &str, b: &str, c: &str) -> String {
    let l = NOW.read().unwrap(); let t = l.as_ref().and_then(|l| l.texts.get(&format!("{a}|{b}|{c}")).map(|t| (l, t.split('|').collect::<Vec<_>>())));
    match t { Some((l, v)) => { let i = l.plural.iter().position(|p| p == form(&l.code, n)).unwrap_or(v.len()); format!("{n} {}", v.get(i).or(v.last()).unwrap_or(&"")) } None => format!("{n} {}", match form("pl", n) { "one" => a, "few" => b, _ => c }) }
}
/// To samo słowo we wszystkich językach, zaczynając od obecnego.
pub fn every(key: &str) -> Vec<String> { let mut v = vec![tr(key), key.to_owned()]; v.extend(ALL.iter().filter_map(|l| l.texts.get(key).cloned())); v }
/// Dane dla okna.
pub fn js() -> Value {
    let g = NOW.read().unwrap(); let list: Vec<_> = ALL.iter().map(|l| json!([l.code, l.name])).collect();
    match &*g { Some(l) => json!({"code": l.code, "locale": l.locale, "plural": l.plural, "texts": l.texts, "list": list}), None => json!({"code": "pl", "locale": "pl-PL", "plural": [], "texts": {}, "list": list}) }
}
/// Tekst w wybranym języku. Wstawki to {1}, {2}…
#[macro_export]
macro_rules! tr { (@ $e:expr) => { $crate::lang::tr($e) }; ($s:literal $(, $a:expr)* $(,)?) => { $crate::lang::fill($s, &[$($a.to_string()),*]) }; }
