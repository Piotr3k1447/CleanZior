//! Prawdziwy pulpit Windows: odczyt i ustawianie położenia ikon, tapeta, obrazki ikon.
use crate::tr;
use crate::desktop::{Raw, Screen, View};
use std::{ffi::c_void, mem, path::{Path, PathBuf}};
use windows::{core::{Interface, HSTRING, PWSTR}, Win32::{Foundation::*, Graphics::Gdi::*, System::{Com::*, Variant::VARIANT}, Foundation::PROPERTYKEY, UI::{Shell::{Common::ITEMIDLIST, *}, WindowsAndMessaging::*}}};

type R<T> = windows::core::Result<T>;
fn take(p: PWSTR) -> String { unsafe { let s = p.to_string().unwrap_or_default(); CoTaskMemFree(Some(p.0 as _)); s } }
pub(crate) fn com<T>(f: impl FnOnce() -> R<T>) -> Result<T, String> {
    unsafe {
        let init = CoInitializeEx(None, COINIT_APARTMENTTHREADED).is_ok();
        let r = f().map_err(|e| e.message());
        if init { CoUninitialize(); }
        r
    }
}
fn view() -> R<IFolderView2> {
    unsafe {
        let ws: IShellWindows = CoCreateInstance(&ShellWindows, None, CLSCTX_ALL)?;
        let mut h = 0;
        let d = ws.FindWindowSW(&VARIANT::from(CSIDL_DESKTOP as i32), &VARIANT::default(), SWC_DESKTOP, &mut h, SWFO_NEEDDISPATCH)?;
        let b: IShellBrowser = d.cast::<IServiceProvider>()?.QueryService(&SID_STopLevelBrowser)?;
        b.QueryActiveShellView()?.cast()
    }
}
struct Pidl(*mut ITEMIDLIST);
impl Drop for Pidl { fn drop(&mut self) { unsafe { CoTaskMemFree(Some(self.0 as *const c_void)); } } }

fn each(v: &IFolderView2, mut f: impl FnMut(String, String, Pidl) -> R<()>) -> R<()> {
    unsafe {
        for i in 0..v.ItemCount(SVGIO_ALLVIEW)? {
            // Ikona mogła zniknąć w trakcie odczytu.
            let (Ok(it), Ok(p)) = (v.GetItem::<IShellItem>(i), v.Item(i)) else { continue };
            let p = Pidl(p);
            let (Ok(path), Ok(name)) = (it.GetDisplayName(SIGDN_DESKTOPABSOLUTEPARSING), it.GetDisplayName(SIGDN_NORMALDISPLAY)) else { continue };
            f(take(path), take(name), p)?;
        }
        Ok(())
    }
}

pub struct Real;
impl View for Real {
    fn list(&self) -> Result<Vec<Raw>, String> {
        com(|| { let v = view()?; let mut o = vec![]; each(&v, |path, name, p| { let q = unsafe { v.GetItemPosition(p.0)? }; o.push(Raw { path, name, x: q.x, y: q.y }); Ok(()) })?; Ok(o) })
    }
    fn place(&self, at: &[(String, i32, i32)]) -> Result<(), String> {
        com(|| unsafe {
            let v = view()?;
            let (mut ids, mut pts) = (vec![], vec![]);
            each(&v, |path, _, p| { if let Some(a) = at.iter().find(|a| a.0.eq_ignore_ascii_case(&path)) { ids.push(p); pts.push(POINT { x: a.1, y: a.2 }); } Ok(()) })?;
            let raw: Vec<*const ITEMIDLIST> = ids.iter().map(|p| p.0 as *const _).collect();
            if raw.is_empty() { return Ok(()); }
            v.SelectAndPositionItems(raw.len() as u32, raw.as_ptr(), Some(pts.as_ptr()), SVSI_POSITIONITEM.0 as u32)
        })
    }
    fn auto(&self, set: Option<bool>) -> Result<bool, String> {
        com(|| unsafe {
            let v = view()?; let was = v.GetCurrentFolderFlags()? & FWF_AUTOARRANGE.0 as u32 != 0;
            if let Some(on) = set { if on != was { v.SetCurrentFolderFlags(FWF_AUTOARRANGE.0 as u32, if on { FWF_AUTOARRANGE.0 as u32 } else { 0 })?; } }
            Ok(was)
        })
    }
    fn changed(&self, dir: &Path) { unsafe { SHChangeNotify(SHCNE_UPDATEDIR, SHCNF_PATHW | SHCNF_FLUSH, Some(HSTRING::from(dir).as_ptr() as _), None); } }
}

/// Ekran, na którym jest najwięcej ikon. Współrzędne liczone od lewego górnego rogu wszystkich ekranów, tak jak położenie ikon.
pub fn screen(icons: &[Raw]) -> Result<Screen, String> {
    unsafe extern "system" fn add(m: HMONITOR, _: HDC, _: *mut RECT, p: LPARAM) -> windows::core::BOOL {
        let mut i = MONITORINFO { cbSize: mem::size_of::<MONITORINFO>() as u32, ..Default::default() };
        unsafe { if GetMonitorInfoW(m, &mut i).as_bool() { (*(p.0 as *mut Vec<MONITORINFO>)).push(i); } }
        true.into()
    }
    let mut ms: Vec<MONITORINFO> = vec![];
    unsafe {
        let _ = EnumDisplayMonitors(None, None, Some(add), LPARAM(&mut ms as *mut _ as isize));
        let (ox, oy) = (GetSystemMetrics(SM_XVIRTUALSCREEN), GetSystemMetrics(SM_YVIRTUALSCREEN));
        let has = |m: &MONITORINFO| icons.iter().filter(|i| { let (x, y, r) = (i.x + ox, i.y + oy, m.rcMonitor); x >= r.left && x < r.right && y >= r.top && y < r.bottom }).count() * 2 + (m.dwFlags & 1) as usize;
        let m = ms.iter().max_by_key(|m| has(m)).ok_or(tr!("Nie znalazłem ekranu."))?;
        let (sp, icon, flags) = com(|| { let v = view()?; let mut p = POINT::default(); v.GetSpacing(&mut p)?; let (mut mode, mut n) = (FVM_ICON, 0); v.GetViewModeAndIconSize(&mut mode, &mut n)?; Ok((p, n, v.GetCurrentFolderFlags()?)) })?;
        let (f, w) = (m.rcMonitor, m.rcWork);
        Ok(Screen { x: f.left - ox, y: f.top - oy, w: f.right - f.left, h: f.bottom - f.top, wx: w.left - ox, wy: w.top - oy, ww: w.right - w.left, wh: w.bottom - w.top,
            sx: sp.x.max(32), sy: sp.y.max(32), icon, hidden: flags & FWF_NOICONS.0 as u32 != 0, screens: ms.len() })
    }
}

pub struct Wall { pub file: Option<PathBuf>, pub color: u32, /** 0 środek, 1 kafelki, 2 rozciągnij, 3 dopasuj, 4 wypełnij, 5 wiele ekranów */ pub fit: i32 }
pub fn wallpaper() -> Wall {
    com(|| unsafe {
        let d: IDesktopWallpaper = CoCreateInstance(&DesktopWallpaper, None, CLSCTX_ALL)?;
        let mut file = None;
        for i in 0..d.GetMonitorDevicePathCount()? {
            let Ok(id) = d.GetMonitorDevicePathAt(i) else { continue };
            let r = d.GetMonitorRECT(id); let w = d.GetWallpaper(id); CoTaskMemFree(Some(id.0 as _));
            if let (Ok(r), Ok(w)) = (r, w) { let p = PathBuf::from(take(w)); if p.is_file() && (file.is_none() || r.left == 0 && r.top == 0) { file = Some(p); } }
        }
        Ok(Wall { file, color: d.GetBackgroundColor()?.0, fit: d.GetPosition()?.0 })
    }).unwrap_or(Wall { file: None, color: 0, fit: 4 })
}

/// Obrazek ikony jako BMP z przezroczystością. Woła się w wątku z włączonym COM.
pub fn icon_bmp(path: &str, size: i32) -> Option<Vec<u8>> {
    unsafe {
        let f: IShellItemImageFactory = SHCreateItemFromParsingName(&HSTRING::from(path), None).ok()?;
        let b = f.GetImage(SIZE { cx: size, cy: size }, SIIGBF_RESIZETOFIT).ok()?;
        let mut bm = BITMAP::default();
        GetObjectW(b.into(), mem::size_of::<BITMAP>() as i32, Some(&mut bm as *mut _ as _));
        let (w, h) = (bm.bmWidth, bm.bmHeight);
        let mut bi = BITMAPINFO { bmiHeader: BITMAPINFOHEADER { biSize: 40, biWidth: w, biHeight: -h, biPlanes: 1, biBitCount: 32, ..Default::default() }, ..Default::default() };
        let mut px = vec![0u8; (w * h * 4).max(0) as usize];
        let dc = CreateCompatibleDC(None);
        let ok = GetDIBits(dc, b, 0, h as u32, Some(px.as_mut_ptr() as _), &mut bi, DIB_RGB_COLORS) != 0;
        let _ = DeleteDC(dc); let _ = DeleteObject(b.into());
        if !ok || w <= 0 { return None; }
        let opaque = px.chunks_exact(4).all(|p| p[3] == 0);
        for p in px.chunks_exact_mut(4) {
            if opaque { p[3] = 255 } else if p[3] > 0 { let a = p[3] as u32; for c in &mut p[..3] { *c = (*c as u32 * 255 / a).min(255) as u8; } }
        }
        let mut o = Vec::with_capacity(px.len() + 122);
        let u = |o: &mut Vec<u8>, v: u32| o.extend(v.to_le_bytes());
        o.extend(b"BM"); u(&mut o, px.len() as u32 + 122); u(&mut o, 0); u(&mut o, 122);
        u(&mut o, 108); u(&mut o, w as u32); u(&mut o, (-h) as u32); u(&mut o, 1 | 32 << 16); u(&mut o, 3); u(&mut o, px.len() as u32);
        for _ in 0..4 { u(&mut o, 0); }
        for m in [0xff0000, 0xff00, 0xff, 0xff000000, 0x73524742] { u(&mut o, m); }
        o.resize(122, 0); o.extend(px);
        Some(o)
    }
}

/// Programy z menu Start razem z aplikacjami ze Sklepu: nazwa i identyfikator.
pub fn apps() -> Vec<(String, String)> {
    unsafe {
        let go = || -> R<Vec<(String, String)>> {
            let dir: IShellItem = SHGetKnownFolderItem(&FOLDERID_AppsFolder, KF_FLAG_DEFAULT, None)?;
            let list: IEnumShellItems = dir.BindToHandler(None, &BHID_EnumItems)?;
            let mut out = vec![];
            loop {
                let mut one = [None]; let mut n = 0;
                if list.Next(&mut one, Some(&mut n)).is_err() || n == 0 { break; }
                let Some(i) = one[0].take() else { break };
                if let (Ok(a), Ok(b)) = (i.GetDisplayName(SIGDN_NORMALDISPLAY), i.GetDisplayName(SIGDN_PARENTRELATIVEPARSING)) { out.push((take(a), take(b))); }
            }
            Ok(out)
        };
        go().unwrap_or_default()
    }
}
/// Ikona programu o tej nazwie, wzięta z tego komputera. Najpierw dokładna nazwa, potem taka, która ma ją w środku jako słowo.
pub fn app_icon(apps: &[(String, String)], name: &str, size: i32) -> Option<Vec<u8>> {
    let n = name.to_lowercase();
    let id = apps.iter().find(|a| a.0.to_lowercase() == n).or_else(|| apps.iter().filter(|a| format!(" {} ", a.0.to_lowercase()).contains(&format!(" {n} "))).min_by_key(|a| a.0.len()))?;
    icon_bmp(&format!("shell:AppsFolder\\{}", id.1), size)
}

pub fn user_dir() -> Option<PathBuf> { unsafe { SHGetKnownFolderPath(&FOLDERID_Desktop, KF_FLAG_DEFAULT, None).ok().map(|p| PathBuf::from(take(p))) } }
pub fn public_dir() -> Option<PathBuf> { unsafe { SHGetKnownFolderPath(&FOLDERID_PublicDesktop, KF_FLAG_DEFAULT, None).ok().map(|p| PathBuf::from(take(p))) } }

fn prop(path: &str, set: u128, pid: u32) -> Option<String> {
    unsafe { let i: IShellItem2 = SHCreateItemFromParsingName(&HSTRING::from(path), None).ok()?; Some(take(i.GetString(&PROPERTYKEY { fmtid: windows::core::GUID::from_u128(set), pid }).ok()?)) }
}
/// Cel skrótu .lnk lub .url. Nie uruchamia go i niczego nie szuka.
pub fn link(path: &str) -> Option<crate::desktop::Link> { read_link(path, true) }
fn read_link(path: &str, about: bool) -> Option<crate::desktop::Link> {
    use crate::desktop::Link;
    if path.to_lowercase().ends_with(".url") {
        let t = std::fs::read(path).ok()?;
        let target = String::from_utf8_lossy(&t).lines().find_map(|l| l.strip_prefix("URL=").map(|u| u.trim().to_owned()))?;
        return Some(Link { target, ..Default::default() });
    }
    com(|| unsafe {
        let l: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER)?;
        l.cast::<IPersistFile>()?.Load(&HSTRING::from(path), STGM_READ)?;
        let text = |b: &[u16]| String::from_utf16_lossy(&b[..b.iter().position(|c| *c == 0).unwrap_or(0)]);
        let (mut t, mut a) = ([0u16; 1024], [0u16; 2048]);
        let _ = l.GetPath(&mut t, std::ptr::null_mut(), 0); let _ = l.GetArguments(&mut a);
        let target = text(&t);
        let about = if !about { String::new() } else { [prop(&target, 0x0CEF7D53_FA64_11D1_A203_0000F81FEDEE, 3), prop(&target, 0xD5CDD502_2E9C_101B_9397_08002B2CF9AE, 15)].into_iter().flatten().collect::<Vec<_>>().join(" ") };
        Ok(Link { target, args: text(&a), about })
    }).ok()
}
/// Skróty z menu Start i autostartu: nazwa i cel. Tylko odczyt.
pub fn menu_links() -> Vec<(String, crate::desktop::Link)> {
    fn go(d: &std::path::Path, depth: u8, o: &mut Vec<PathBuf>) { for e in std::fs::read_dir(d).into_iter().flatten().flatten() { let p = e.path(); if p.is_dir() { if depth > 0 { go(&p, depth - 1, o) } } else if p.extension().is_some_and(|e| e.eq_ignore_ascii_case("lnk")) { o.push(p) } } }
    let mut v = vec![];
    for b in ["APPDATA", "ProgramData"] { if let Some(b) = std::env::var_os(b) { go(&PathBuf::from(b).join(r"Microsoft\Windows\Start Menu"), 5, &mut v); } }
    v.into_iter().filter_map(|p| Some((p.file_stem()?.to_string_lossy().into_owned(), read_link(&p.to_string_lossy(), false)?))).collect()
}
/// Ścieżki działających programów.
pub fn running() -> Vec<String> { crate::win::process_list().into_iter().filter_map(|p| crate::win::process_path(p.1)).collect() }
/// Pliki exe, które Windows sam rozpoznał jako gry.
pub fn games() -> std::collections::HashSet<String> { crate::win::games() }
