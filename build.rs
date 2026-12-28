fn main() {
    let mut r = winresource::WindowsResource::new();
    r.set_icon("ui/cleaner.ico").set("ProductName", "CleanZior").set("FileDescription", "CleanZior");
    r.compile().expect("zasoby Windows");
    println!("cargo:rerun-if-changed=ui");
}
