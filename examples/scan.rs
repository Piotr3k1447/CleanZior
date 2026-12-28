//! Analiza prawdziwego dysku w konsoli. Tylko odczyt.
use cleaner_core::{engine::Engine, paths::AppPaths, win};
fn main() {
    let t = std::time::Instant::now();
    let v = Engine { paths: AppPaths::real().unwrap() }.analyze();
    let s = t.elapsed(); let pr = win::processes(); let gb = |n: u64| n as f64 / (1u64 << 30) as f64;
    for i in &v { println!("{}{} {:7.2} GB {:8} {} {}", if i.safe { "[x]" } else { "[ ]" }, if i.admin { "A" } else { " " }, gb(i.size), i.files, i.name, Engine::running(i, &pr).join(",")); }
    println!("czas {:.2} s, zalecane {:.1} GB, wszystko {:.1} GB", s.as_secs_f64(), gb(v.iter().filter(|i| i.safe).map(|i| i.size).sum()), gb(v.iter().map(|i| i.size).sum()));
}
