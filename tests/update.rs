//! Aktualizacje sprawdzamy na lokalnym serwerze i sztucznych plikach.
use cleaner_core::update::*;
use std::{fs, io::{Read, Write}, net::TcpListener, path::PathBuf, sync::atomic::{AtomicBool, AtomicU64, Ordering::SeqCst}};
fn dir(n: &str) -> PathBuf { let d = std::env::temp_dir().join(format!("cleaner-akt-{}-{n}", std::process::id())); let _ = fs::remove_dir_all(&d); fs::create_dir_all(&d).unwrap(); d }
/// Odpowiada na jedno zapytanie. `cut`: zrywa połączenie w połowie.
fn serve(code: &'static str, body: Vec<u8>, cut: bool) -> String {
    let l = TcpListener::bind("127.0.0.1:0").unwrap(); let port = l.local_addr().unwrap().port();
    std::thread::spawn(move || { let (mut s, _) = l.accept().unwrap(); let _ = s.read(&mut [0; 4096]);
        let _ = write!(s, "HTTP/1.1 {code}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", body.len()); let _ = s.write_all(if cut { &body[..body.len() / 2] } else { &body }); });
    format!("http://127.0.0.1:{port}/plik")
}
fn json(tag: &str, url: &str, digest: &str) -> Vec<u8> { format!(r#"{{"tag_name":"{tag}","body":"- nowości","assets":[{{"name":"CleanZior-instalator.exe","size":1,"digest":"x","browser_download_url":"y"}},{{"name":"CleanZior-portable.exe","size":7,"digest":"{digest}","browser_download_url":"{url}"}}]}}"#).into_bytes() }

#[test]
fn wybiera_tylko_nowsze_i_pewne_wydanie() {
    assert!(newer("v1.10.0", "1.9.9") && newer("2.0.0", "1.9.9") && !newer("1.2.0", "1.2.0") && !newer("1.1.9", "1.2.0") && !newer("1.3", "1.2.0") && !newer("1.3.0-beta", "1.2.0"));
    let sha = format!("sha256:{}", sha256(b"MZ nowa")); let p = "https://dobry/"; let ok = json("v1.3.0", "https://dobry/a.exe", &sha);
    let r = parse(&ok, "1.2.0", p).unwrap(); assert!(r.version == "1.3.0" && r.size == 7 && r.notes == "- nowości");
    assert!(parse(&ok, "1.3.0", p).is_none() && parse(&json("v1.3.0", "https://obcy/a.exe", &sha), "1.2.0", p).is_none() && parse(&json("v1.3.0", "https://dobry/a.exe", ""), "1.2.0", p).is_none() && parse(b"<html>", "1.2.0", p).is_none());
    assert_eq!(sha256(b"abc"), "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad");
}

#[test]
fn odrzuca_zly_plik() {
    let (d, s) = (AtomicU64::new(0), AtomicBool::new(false)); let good = b"MZ nowa".to_vec();
    let rel = |url: String| Release { version: "9.0.0".into(), notes: String::new(), url, size: 7, sha: sha256(b"MZ nowa") };
    assert_eq!(download(&rel(serve("200 OK", good.clone(), false)), &d, &s).unwrap(), good); assert_eq!(d.load(SeqCst), 7);
    assert!(download(&rel(serve("200 OK", b"MZ zlaa".to_vec(), false)), &d, &s).unwrap_err().contains("uszkodzony"));
    assert!(download(&rel(serve("200 OK", good.clone(), true)), &d, &s).is_err() && download(&rel(serve("404 Not Found", good.clone(), false)), &d, &s).unwrap_err().contains("404"));
    assert!(download(&rel(serve("200 OK", vec![b'M'; 5000], false)), &d, &s).is_err() && download(&rel("http://example.com/x".into()), &d, &s).is_err());
}

#[test]
fn nieudana_aktualizacja_zostawia_stara_wersje() {
    let d = dir("a"); let exe = d.join("Mój program.exe"); let only = || fs::read_dir(&d).unwrap().count();
    // Nowy plik nie jest programem, więc się nie uruchomi.
    fs::write(&exe, "stara").unwrap();
    let e = install(&exe, b"MZ to nie program", 3000).unwrap_err(); assert!(!e.is_empty() && !e.contains("Dotychczasowa"), "{e}");
    assert!(fs::read(&exe).unwrap() == b"stara" && only() == 1);
    // Nowy program uruchamia się, ale od razu się zamyka i nie zgłasza gotowości.
    let ping = fs::read(PathBuf::from(std::env::var_os("SystemRoot").unwrap()).join(r"System32\PING.EXE")).unwrap();
    assert!(install(&exe, &ping, 5000).is_err() && fs::read(&exe).unwrap() == b"stara" && only() == 1);
    // Podmiana działa także wtedy, gdy stary program jest uruchomiony.
    fs::write(&exe, &ping).unwrap();
    let mut run = std::process::Command::new(&exe).args(["-n", "20", "127.0.0.1"]).stdout(std::process::Stdio::null()).spawn().unwrap();
    swap(&exe, b"nowa").unwrap(); assert!(fs::read(&exe).unwrap() == b"nowa" && old_file(&exe).exists());
    rollback(&exe).unwrap(); assert!(fs::read(&exe).unwrap() == ping && only() == 1);
    run.kill().unwrap(); run.wait().unwrap(); fs::remove_dir_all(&d).unwrap();
}
