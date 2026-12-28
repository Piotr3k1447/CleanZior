//! Pokazuje proponowany porządek na pulpicie. Niczego nie zmienia.
use cleaner_core::{desktop::*, deskview::*};
use std::collections::HashSet;
fn main() {
    unsafe { let _ = windows::Win32::UI::HiDpi::SetProcessDpiAwarenessContext(windows::Win32::UI::HiDpi::DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2); }
    let t = std::time::Instant::now();
    let l = Real.list().unwrap(); let s = screen(&l).unwrap(); let d = Dirs { user: user_dir().unwrap(), public: public_dir().unwrap(), store: "brak".into() };
    let pr = d.prefs(); let mut ic = d.icons(l, link, &games(), &pr);
    let mut links = menu_links(); links.extend(ic.iter().filter_map(|i| Some((i.name.clone(), i.link.clone()?)))); let run = running();
    for i in ic.iter_mut().filter(|i| i.dir) { i.hold = hold(&i.path, &run, &links); if let Some(h) = &i.hold { println!("zostaje {}: {h}", i.name); } }
    println!("{} ikon w {} ms", ic.len(), t.elapsed().as_millis());
    for c in CATS { let v: Vec<_> = ic.iter().filter(|i| i.cat == c.0).map(|i| i.name.as_str()).collect(); if !v.is_empty() { println!("== {} ({}){}\n   {}", c.0, v.len(), if pr.modes[c.0] { " -> folder" } else { "" }, v[..v.len().min(60)].join(" | ")); } }
    for i in ic.iter().filter(|i| i.broken || i.dup.is_some()) { println!("!! {} {:?} {:?}", i.name, i.broken, i.dup); }
    let p = plan(&ic, &pr.modes, &HashSet::new(), &pr.layout, &s, &d.folders());
    for c in CATS { let v: Vec<_> = p.cells.iter().filter(|x| x.cat == c.0).map(|x| x.col).collect(); if !v.is_empty() { println!("{} kolumny {}-{}", c.0, v.iter().min().unwrap(), v.iter().max().unwrap()); } }
    println!("po: {} ikon, {} do folderów, nadmiar {}", p.cells.len(), p.moves.len(), p.over);
}
