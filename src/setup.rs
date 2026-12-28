#![windows_subsystem = "windows"]
//! Instalator. Zawiera w sobie gotowy CleanZior.exe, dlatego buduje się go po głównym programie (`build.ps1`).
use cleaner_core::{lang, tr, install::{Place, QUIET}, win, NAME};
use serde_json::{json, Value};
use std::process::Command;
use tao::{dpi::LogicalSize, event::{Event, WindowEvent}, event_loop::{ControlFlow, EventLoopBuilder}, platform::windows::{IconExtWindows, WindowExtWindows}, window::{Icon, Theme, WindowBuilder}};
use wry::{WebContext, WebViewBuilder};

static EXE: &[u8] = include_bytes!("../target/release/CleanZior.exe");
enum Msg { Js(Value), Exit }

/// Bez WebView2 zostają zwykłe okienka Windows.
fn plain(p: &Place) {
    if !win::message(&tr!("Zainstalować {1}?", NAME), true) { return; }
    let desk = win::message(&tr!("Dodać skrót na pulpicie?"), true);
    match p.install(EXE, desk) { Ok(()) => { win::message(&tr!("Gotowe. {1} znajdziesz w menu Start.", NAME), false); } Err(e) => { win::message(&e, false); } }
}

fn main() {
    let Some(place) = Place::real() else { return };
    lang::init(&place.data);
    if std::env::args().any(|a| a == QUIET) { std::process::exit(place.install(EXE, false).is_err() as i32); }
    let el = EventLoopBuilder::<Msg>::with_user_event().build();
    let mut wb = WindowBuilder::new().with_title(tr!("Instalator {1}", NAME)).with_theme(Some(Theme::Dark)).with_resizable(false).with_maximizable(false)
        .with_inner_size(LogicalSize::new(480.0, 340.0)).with_background_color((16, 26, 34, 255));
    if let Ok(i) = Icon::from_resource(1, None) { wb = wb.with_window_icon(Some(i)); }
    let Ok(window) = wb.build(&el) else { return plain(&place) };
    win::title_color(window.hwnd() as isize, 0x121b22);
    let out = el.create_proxy();
    let p = Place::real().unwrap_or(place);
    let mut ctx = WebContext::new(Some(std::env::temp_dir().join("CleanZior-instalator")));
    let view = WebViewBuilder::new_with_web_context(&mut ctx).with_background_color((16, 26, 34, 255)).with_focused(false).with_initialization_script(format!("window.__lang={}", lang::js())).with_html(include_str!("../ui/setup.html"))
        .with_navigation_handler(|u| u.starts_with("about:") || u.starts_with("data:text/html"))
        .with_ipc_handler(move |r| {
            let v: Value = serde_json::from_str(r.body()).unwrap_or_default();
            let send = |m| { let _ = out.send_event(m); };
            match v["cmd"].as_str().unwrap_or("") {
                "ready" => send(Msg::Js(json!({"type": "start", "version": env!("CARGO_PKG_VERSION"), "dir": p.dir, "update": p.installed()}))),
                "install" => send(Msg::Js(json!({"type": "done", "error": p.install(EXE, v["desktop"] == true).err()}))),
                "run" => { let _ = Command::new(p.exe()).spawn(); send(Msg::Exit) }
                "close" => send(Msg::Exit),
                _ => {}
            }
        }).build(&window);
    let Ok(view) = view else { window.set_visible(false); if let Some(p) = Place::real() { plain(&p) } return };
    let _ = view.focus();
    el.run(move |ev, _, flow| {
        *flow = ControlFlow::Wait;
        match ev {
            Event::UserEvent(Msg::Js(v)) => { let _ = view.evaluate_script(&format!("window.__on({v})")); }
            Event::UserEvent(Msg::Exit) | Event::WindowEvent { event: WindowEvent::CloseRequested, .. } => *flow = ControlFlow::Exit,
            _ => {}
        }
    });
}
