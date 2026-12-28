//! Lista autostartu w konsoli, bez zmian. `cargo run --example startup`
use cleaner_core::startup::{list, Real};
fn main() { for e in list(&mut Real::new()) { println!("{} {} | {} | {}", if e.enabled { "+" } else { "-" }, e.name, e.source, e.detail); } }
