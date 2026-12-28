fn main() {
    let mut r = winresource::WindowsResource::new();
    r.set_icon("ui/cleaner.ico").set("ProductName", "CleanZior").set("FileDescription", "CleanZior");
    r.compile().expect("zasoby Windows");
    println!("cargo:rerun-if-changed=ui");
    // Każdy plik z folderu lang trafia do programu, więc nowy język to tylko nowy plik.
    println!("cargo:rerun-if-changed=lang");
    let mut f: Vec<_> = std::fs::read_dir("lang").expect("folder lang").flatten().map(|e| e.path()).filter(|p| p.extension().is_some_and(|e| e == "json")).collect(); f.sort();
    let list: String = f.iter().map(|p| format!("include_str!({:?}), ", std::fs::canonicalize(p).unwrap())).collect();
    std::fs::write(std::path::Path::new(&std::env::var("OUT_DIR").unwrap()).join("langs.rs"), format!("const BUILT: &[&str] = &[{list}];")).unwrap();
}
