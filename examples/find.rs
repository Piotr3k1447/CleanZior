//! Duże i zduplikowane pozycje na prawdziwych dyskach. Tylko odczyt. Podaj dyski, np. `find D:\\ F:\\`.
use cleaner_core::{finder::*, paths::AppPaths, win};
use std::sync::atomic::Ordering::Relaxed;
fn main() {
    let paths = AppPaths::real().unwrap();
    let roots: Vec<String> = std::env::args().skip(1).collect();
    let f = Finder { paths: &paths, limits: Limits::default(), own_dir: String::new() };
    let (t, pr) = (std::time::Instant::now(), Progress::default());
    let r = f.find(&roots, &pr);
    let gb = |n: u64| n as f64 / (1u64 << 30) as f64;
    let days = |u: i64| (win::now() - u) / 864_000_000_000;
    println!("{roots:?} talerzowe {:?} czas {:.1} s, plików {}, próbek {}", roots.iter().map(|r| win::spinning(r)).collect::<Vec<_>>(), t.elapsed().as_secs_f64(), pr.files.load(Relaxed), pr.done.load(Relaxed));
    let old: Vec<&Entry> = r.entries.iter().filter(|e| days(if e.unit { e.bulk } else { e.used }) >= 90 && e.size >= 1 << 30).collect();
    let top: Vec<&&Entry> = old.iter().filter(|e| !old.iter().any(|o| o.path != e.path && inside(&e.path, &o.path))).collect();
    println!("nieużywane 90 dni, od 1 GB: {} pozycji, {:.1} GB", top.len(), gb(top.iter().map(|e| e.size).sum()));
    for e in top.iter().take(45) { println!("  {:7.1} GB {:5} dni {} {}", gb(e.size), days(e.used), if e.unit { "GRA" } else if e.dir { "D" } else { "F" }, e.path); }
    println!("duplikaty: {} grup, nadmiar {:.1} GB", r.groups.len(), gb(r.groups.iter().map(|g| g.size * (g.copies.len() as u64 - 1)).sum()));
    for g in r.groups.iter().take(12) { println!("  {:7.2} GB x{} {} {}  ==  {}", gb(g.size), g.copies.len(), if g.dir { "D" } else { "F" }, g.copies[0].path, g.copies[1].path); }
}
