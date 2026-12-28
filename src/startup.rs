//! Autostart: lista wpisów uruchamianych przy logowaniu, wyłączanie i włączanie.
//! Nic nie jest usuwane: stan zapisujemy tam, gdzie robi to Menedżer zadań Windows.
use std::ptr;
use windows::{
    core::{BSTR, Interface},
    Win32::{
        Foundation::VARIANT_BOOL,
        System::{
            Com::{CoCreateInstance, CoInitializeEx, CoUninitialize, CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED},
            TaskScheduler::{
                IExecAction, IRegisteredTask, ITaskFolder, ITaskService, TaskScheduler,
                TASK_ACTION_EXEC, TASK_ACTION_TYPE, TASK_ENUM_HIDDEN, TASK_TRIGGER_LOGON, TASK_TRIGGER_TYPE2,
            },
            Variant::VARIANT,
        },
    },
};
use windows_sys::Win32::{
    Foundation::{ERROR_FILE_NOT_FOUND, ERROR_MORE_DATA, ERROR_SUCCESS},
    System::Registry::*,
};
use serde_json::{json, Value};
use std::path::PathBuf;
use crate::{install::known, tr};
use windows::Win32::UI::Shell::{FOLDERID_CommonStartup, FOLDERID_Startup};

pub const STARTUP_APPROVED: &str = r"Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved";
pub const RUN_USER: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
pub const RUN_MACHINE: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
pub const RUN32_MACHINE: &str = r"Software\WOW6432Node\Microsoft\Windows\CurrentVersion\Run";
const UWP_BASE: &str = r"Software\Classes\Local Settings\Software\Microsoft\Windows\CurrentVersion\AppModel\SystemAppData";

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Hive { User, Machine }

#[derive(Clone, Debug, PartialEq)]
pub struct TaskInfo { pub name: String, pub path: String, pub action: String, pub enabled: bool }

#[derive(Clone, Debug, PartialEq)]
pub enum Kind {
    Run { hive: Hive, approval_key: &'static str, name: String },
    Folder { common: bool, file: String },
    Uwp { family: String, task: String },
    Task { path: String },
}

#[derive(Clone, Debug, PartialEq)]
pub struct Entry {
    pub id: String,
    pub name: String,
    pub detail: String,
    pub source: String,
    pub enabled: bool,
    pub admin: bool,
    pub readonly: bool,
    pub note: Option<String>,
    pub kind: Kind,
}

pub trait Backend {
    fn run_values(&mut self, hive: Hive, key: &str) -> Vec<(String, String)>;
    fn approval(&mut self, hive: Hive, key: &str, name: &str) -> Option<Vec<u8>>;
    fn write_approval(&mut self, hive: Hive, key: &str, name: &str, data: Option<&[u8]>) -> Result<(), String>;
    fn subkeys(&mut self, hive: Hive, key: &str) -> Vec<String>;
    fn dword(&mut self, hive: Hive, key: &str, name: &str) -> Option<u32>;
    fn write_dword(&mut self, hive: Hive, key: &str, name: &str, value: u32) -> Result<(), String>;
    fn write_qword(&mut self, hive: Hive, key: &str, name: &str, value: u64) -> Result<(), String>;
    fn folder_files(&mut self, common: bool) -> Vec<String>;
    fn tasks(&mut self) -> Vec<TaskInfo>;
    fn set_task(&mut self, path: &str, enabled: bool) -> Result<(), String>;
    fn now_filetime(&mut self) -> i64;
    fn now_unix(&mut self) -> u64;
}

/// Brak wartości = włączone. Parzysty pierwszy bajt = włączone, nieparzysty = wyłączone.
pub fn approval_state(data: Option<&[u8]>) -> bool {
    match data {
        Some(b) if !b.is_empty() => b[0] & 1 == 0,
        _ => true,
    }
}

/// Nowa zawartość wartości StartupApproved. None = usuń wartość (brak wpisu znaczy włączone).
pub fn approval_set(old: Option<&[u8]>, enabled: bool, filetime: i64) -> Option<Vec<u8>> {
    if enabled {
        match old {
            None => None,
            Some(b) if b.len() == 12 => {
                let mut v = b.to_vec();
                let base = v[0] & !1;
                v[0] = if base == 0 { 0x02 } else { base };
                v[4..12].fill(0);
                Some(v)
            }
            Some(_) => Some(vec![0x02, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0]),
        }
    } else {
        let first = old.filter(|b| !b.is_empty()).map_or(0x03, |b| b[0] | 1);
        let mut v = vec![0u8; 12];
        v[0] = first;
        v[4..12].copy_from_slice(&(filetime as u64).to_le_bytes());
        Some(v)
    }
}

pub fn list<B: Backend>(b: &mut B) -> Vec<Entry> {
    let mut out = Vec::new();
    list_run(b, &mut out);
    list_folders(b, &mut out);
    list_uwp(b, &mut out);
    list_tasks(b, &mut out);
    out.sort_by(|x, y| x.name.to_lowercase().cmp(&y.name.to_lowercase()).then(x.id.cmp(&y.id)));
    out
}

fn list_run<B: Backend>(b: &mut B, out: &mut Vec<Entry>) {
    for (hive, key, approval_key, admin, prefix, source) in [
        (Hive::User, RUN_USER, "Run", false, "run-hkcu", tr!("Rejestr (Twoje konto)")),
        (Hive::Machine, RUN_MACHINE, "Run", true, "run-hklm", tr!("Rejestr (wszyscy użytkownicy)")),
        (Hive::Machine, RUN32_MACHINE, "Run32", true, "run32-hklm", tr!("Rejestr (wszyscy użytkownicy, programy 32-bitowe)")),
    ] {
        let appr = format!("{STARTUP_APPROVED}\\{approval_key}");
        let mut vals = b.run_values(hive, key);
        vals.sort_by_key(|a| a.0.to_lowercase());
        for (name, cmd) in vals {
            let data = b.approval(hive, &appr, &name);
            out.push(Entry {
                id: format!("{prefix}:{name}"),
                name: name.clone(),
                detail: if cmd.is_empty() { tr!("(puste polecenie)") } else { cmd },
                source: source.clone(),
                enabled: approval_state(data.as_deref()),
                admin,
                readonly: false,
                note: None,
                kind: Kind::Run { hive, approval_key, name },
            });
        }
    }
}

fn list_folders<B: Backend>(b: &mut B, out: &mut Vec<Entry>) {
    for common in [false, true] {
        let hive = if common { Hive::Machine } else { Hive::User };
        let appr = format!("{STARTUP_APPROVED}\\StartupFolder");
        let mut files = b.folder_files(common);
        files.sort_by_key(|s| s.to_lowercase());
        for file in files {
            let data = b.approval(hive, &appr, &file);
            let nice = PathBuf::from(&file).file_stem().map_or_else(|| file.clone(), |s| s.to_string_lossy().into_owned());
            out.push(Entry {
                id: format!("{}:{}", if common { "folder-common" } else { "folder-user" }, file),
                name: nice,
                detail: file.clone(),
                source: if common { tr!("Folder Autostart (wszyscy użytkownicy)") } else { tr!("Folder Autostart (Twoje konto)") },
                enabled: approval_state(data.as_deref()),
                admin: common,
                readonly: false,
                note: None,
                kind: Kind::Folder { common, file },
            });
        }
    }
}

fn list_uwp<B: Backend>(b: &mut B, out: &mut Vec<Entry>) {
    let mut families = b.subkeys(Hive::User, UWP_BASE);
    families.sort_by_key(|s| s.to_lowercase());
    for family in families {
        let root = format!("{UWP_BASE}\\{family}");
        let mut tasks = b.subkeys(Hive::User, &root);
        tasks.sort_by_key(|s| s.to_lowercase());
        for task in tasks {
            let key = format!("{root}\\{task}");
            let Some(state) = b.dword(Hive::User, &key, "State") else { continue };
            let (enabled, readonly, note) = match state {
                2 => (true, false, None),
                0 | 1 => (false, false, None),
                3 => (false, true, Some(tr!("Wyłączone przez zasady grupy"))),
                4 => (true, true, Some(tr!("Włączone przez zasady grupy"))),
                _ => continue,
            };
            let app = family.split('_').next().unwrap_or(&family).rsplit('.').next().unwrap_or(&family).to_string();
            out.push(Entry {
                id: format!("uwp:{family}|{task}"),
                name: format!("{app} ({task})"),
                detail: format!("{family}!{task}"),
                source: tr!("Aplikacje ze Sklepu"),
                enabled,
                admin: false,
                readonly,
                note,
                kind: Kind::Uwp { family: family.clone(), task },
            });
        }
    }
}

pub fn candidate_task(path: &str) -> bool {
    let p = path.to_lowercase();
    p.starts_with('\\') && !p.starts_with(r"\microsoft\") && p.len() > 1
}

fn list_tasks<B: Backend>(b: &mut B, out: &mut Vec<Entry>) {
    let mut tasks = b.tasks();
    tasks.sort_by(|a, c| a.path.to_lowercase().cmp(&c.path.to_lowercase()));
    for t in tasks {
        if !candidate_task(&t.path) {
            continue;
        }
        out.push(Entry {
            id: format!("task:{}", t.path),
            name: t.name.clone(),
            detail: if t.action.is_empty() { t.path.clone() } else { format!("{} · {}", t.path, t.action) },
            source: tr!("Zadania harmonogramu"),
            enabled: t.enabled,
            admin: true,
            readonly: false,
            note: None,
            kind: Kind::Task { path: t.path },
        });
    }
}

pub fn set_enabled<B: Backend>(b: &mut B, id: &str, enabled: bool) -> Result<(), String> {
    let entry = list(b).into_iter().find(|e| e.id == id).ok_or_else(|| tr!("Ta pozycja już nie istnieje. Odśwież listę."))?;
    if entry.readonly {
        return Err(entry.note.unwrap_or_default());
    }
    if entry.enabled == enabled {
        return Ok(());
    }
    match &entry.kind {
        Kind::Run { hive, approval_key, name } => {
            let key = format!("{STARTUP_APPROVED}\\{approval_key}");
            let old = b.approval(*hive, &key, name);
            let data = approval_set(old.as_deref(), enabled, b.now_filetime());
            b.write_approval(*hive, &key, name, data.as_deref())?;
        }
        Kind::Folder { common, file } => {
            let hive = if *common { Hive::Machine } else { Hive::User };
            let key = format!("{STARTUP_APPROVED}\\StartupFolder");
            let old = b.approval(hive, &key, file);
            let data = approval_set(old.as_deref(), enabled, b.now_filetime());
            b.write_approval(hive, &key, file, data.as_deref())?;
        }
        Kind::Uwp { family, task } => {
            let key = format!("{UWP_BASE}\\{family}\\{task}");
            if enabled {
                b.write_dword(Hive::User, &key, "State", 2)?;
            } else {
                let now = b.now_unix();
                b.write_qword(Hive::User, &key, "LastDisabledTime", now)?;
                b.write_dword(Hive::User, &key, "State", 1)?;
            }
        }
        Kind::Task { path } => b.set_task(path, enabled)?,
    }
    let now = list(b).into_iter().find(|e| e.id == id).map(|e| e.enabled);
    match now {
        Some(v) if v == enabled => Ok(()),
        Some(_) => Err(tr!("Windows nie przyjął zmiany.")),
        None => Err(tr!("Ta pozycja już nie istnieje. Odśwież listę.")),
    }
}

pub fn json<B: Backend>(b: &mut B) -> Value { to_json(&list(b)) }
pub fn to_json(l: &[Entry]) -> Value {
    json!({
        "type": "startup",
        "items": l.iter().map(|e| json!({
            "id": e.id,
            "name": e.name,
            "detail": e.detail,
            "source": e.source,
            "enabled": e.enabled,
            "admin": e.admin,
            "readonly": e.readonly,
            "note": e.note,
        })).collect::<Vec<_>>()
    })
}

/// Prawdziwy autostart. W testach okna rejestr i foldery są podmienione, a zadań nie ma.
#[derive(Default)]
pub struct Real { test: Option<(String, PathBuf)> }

impl Real {
    pub fn new() -> Self { Self::default() }
    pub fn fake(key: &str, folders: PathBuf) -> Self { Self { test: Some((key.into(), folders)) } }
    fn folder(&self, common: bool) -> Option<PathBuf> {
        match &self.test {
            Some((_, d)) => Some(d.join(if common { "common" } else { "user" })),
            None => known(if common { &FOLDERID_CommonStartup } else { &FOLDERID_Startup }),
        }
    }
    /// Skąd wziąć ikonę: plik programu, skrót albo `!rodzina` aplikacji ze Sklepu.
    pub fn icon(&self, e: &Entry) -> Option<String> {
        match &e.kind {
            Kind::Folder { common, file } => Some(self.folder(*common)?.join(file).to_string_lossy().into_owned()),
            Kind::Uwp { family, .. } => Some(format!("!{family}")),
            Kind::Run { .. } => program(&e.detail),
            Kind::Task { path } => program(e.detail.strip_prefix(path.as_str())?.trim_start_matches(" · ")),
        }
    }
    fn at(&self, hive: Hive, key: &str) -> (Hive, String) {
        match &self.test {
            Some((base, _)) => (Hive::User, format!("{base}\\{}\\{key}", if hive == Hive::User { "user" } else { "machine" })),
            None => (hive, key.into()),
        }
    }
}

/// Plik programu z polecenia. Ścieżki sieciowe pomijamy, żeby samo pokazanie listy nie łączyło się z innym komputerem.
pub fn program(cmd: &str) -> Option<String> {
    let c = cmd.trim();
    let p = match c.strip_prefix('"') {
        Some(q) => q.split('"').next()?.to_owned(),
        None => match c.to_ascii_lowercase().find(".exe") { Some(i) => c[..i + 4].to_owned(), None => return None },
    };
    let mut out = String::new();
    for (i, part) in p.split('%').enumerate() { if i % 2 == 1 { out += &std::env::var(part).ok()?; } else { out += part; } }
    (out.as_bytes().get(1) == Some(&b':')).then_some(out)
}

fn failed(code: u32) -> String { tr!("Nie udało się zapisać zmiany (błąd {1}).", code) }

impl Backend for Real {
    fn run_values(&mut self, hive: Hive, key: &str) -> Vec<(String, String)> {
        let (hive, key) = self.at(hive, key);
        reg_strings(hive, &key)
    }
    fn approval(&mut self, hive: Hive, key: &str, name: &str) -> Option<Vec<u8>> {
        let (hive, key) = self.at(hive, key);
        query_value(hive, &key, name).and_then(|(kind, data)| (kind == REG_BINARY).then_some(data))
    }
    fn write_approval(&mut self, hive: Hive, key: &str, name: &str, data: Option<&[u8]>) -> Result<(), String> {
        let (hive, key) = self.at(hive, key);
        unsafe {
            let k = crate::win::wide(&key);
            let n = crate::win::wide(name);
            match data {
                Some(b) => {
                    let r = RegSetKeyValueW(root(hive), k.as_ptr(), n.as_ptr(), REG_BINARY, b.as_ptr() as _, b.len() as u32);
                    if r == ERROR_SUCCESS { Ok(()) } else { Err(failed(r)) }
                }
                None => {
                    let r = RegDeleteKeyValueW(root(hive), k.as_ptr(), n.as_ptr());
                    if r == ERROR_SUCCESS || r == ERROR_FILE_NOT_FOUND { Ok(()) } else { Err(failed(r)) }
                }
            }
        }
    }
    fn subkeys(&mut self, hive: Hive, key: &str) -> Vec<String> {
        let (hive, key) = self.at(hive, key);
        reg_keys(hive, &key)
    }
    fn dword(&mut self, hive: Hive, key: &str, name: &str) -> Option<u32> {
        let (hive, key) = self.at(hive, key);
        query_value(hive, &key, name).and_then(|(kind, d)| {
            (kind == REG_DWORD && d.len() >= 4).then(|| u32::from_le_bytes([d[0], d[1], d[2], d[3]]))
        })
    }
    fn write_dword(&mut self, hive: Hive, key: &str, name: &str, value: u32) -> Result<(), String> {
        let (hive, key) = self.at(hive, key);
        write_number(hive, &key, name, REG_DWORD, &value.to_le_bytes())
    }
    fn write_qword(&mut self, hive: Hive, key: &str, name: &str, value: u64) -> Result<(), String> {
        let (hive, key) = self.at(hive, key);
        write_number(hive, &key, name, REG_QWORD, &value.to_le_bytes())
    }
    fn folder_files(&mut self, common: bool) -> Vec<String> {
        let Some(dir) = self.folder(common) else { return Vec::new() };
        std::fs::read_dir(dir).into_iter().flatten().flatten().filter_map(|e| {
            let name = e.file_name().to_string_lossy().into_owned();
            if name.eq_ignore_ascii_case("desktop.ini") || !e.file_type().ok()?.is_file() {
                return None;
            }
            Some(name)
        }).collect()
    }
    fn tasks(&mut self) -> Vec<TaskInfo> {
        if self.test.is_some() { return Vec::new(); }
        tasks_real().unwrap_or_default()
    }
    fn set_task(&mut self, path: &str, enabled: bool) -> Result<(), String> {
        if self.test.is_some() { return Err(String::new()); }
        set_task_real(path, enabled)
    }
    fn now_filetime(&mut self) -> i64 {
        crate::win::now()
    }
    fn now_unix(&mut self) -> u64 {
        crate::win::now_unix() as u64
    }
}

fn root(hive: Hive) -> HKEY {
    match hive {
        Hive::User => HKEY_CURRENT_USER,
        Hive::Machine => HKEY_LOCAL_MACHINE,
    }
}

fn query_value(hive: Hive, key: &str, name: &str) -> Option<(u32, Vec<u8>)> {
    unsafe {
        let mut h = ptr::null_mut();
        let k = crate::win::wide(key);
        if RegOpenKeyExW(root(hive), k.as_ptr(), 0, KEY_READ, &mut h) != ERROR_SUCCESS {
            return None;
        }
        let n = crate::win::wide(name);
        let (mut kind, mut len) = (0u32, 0u32);
        let mut r = RegQueryValueExW(h, n.as_ptr(), ptr::null(), &mut kind, ptr::null_mut(), &mut len);
        if r != ERROR_SUCCESS && r != ERROR_MORE_DATA {
            RegCloseKey(h);
            return None;
        }
        let mut data = vec![0u8; len as usize];
        r = RegQueryValueExW(
            h,
            n.as_ptr(),
            ptr::null(),
            &mut kind,
            if data.is_empty() { ptr::null_mut() } else { data.as_mut_ptr() },
            &mut len,
        );
        RegCloseKey(h);
        data.truncate(len as usize);
        (r == ERROR_SUCCESS).then(|| (kind, data))
    }
}

fn reg_strings(hive: Hive, key: &str) -> Vec<(String, String)> {
    unsafe {
        let mut h = ptr::null_mut();
        let k = crate::win::wide(key);
        if RegOpenKeyExW(root(hive), k.as_ptr(), 0, KEY_READ, &mut h) != ERROR_SUCCESS {
            return Vec::new();
        }
        let mut out = Vec::new();
        let (mut names, mut data) = (vec![0u16; 16_384], vec![0u8; 65_536]);
        for i in 0.. {
            let (mut nlen, mut dlen, mut kind) = (names.len() as u32, data.len() as u32, 0u32);
            let r = RegEnumValueW(h, i, names.as_mut_ptr(), &mut nlen, ptr::null(), &mut kind, data.as_mut_ptr(), &mut dlen);
            if r == ERROR_MORE_DATA { continue; }
            if r != ERROR_SUCCESS {
                break;
            }
            if kind == REG_SZ || kind == REG_EXPAND_SZ {
                let name = String::from_utf16_lossy(&names[..nlen as usize]);
                let utf16: Vec<u16> = data[..dlen as usize].chunks_exact(2).map(|b| u16::from_le_bytes([b[0], b[1]])).collect();
                let value = String::from_utf16_lossy(&utf16).trim_end_matches('\0').to_string();
                out.push((name, value));
            }
        }
        RegCloseKey(h);
        out
    }
}

fn reg_keys(hive: Hive, key: &str) -> Vec<String> {
    unsafe {
        let mut h = ptr::null_mut();
        let k = crate::win::wide(key);
        if RegOpenKeyExW(root(hive), k.as_ptr(), 0, KEY_READ, &mut h) != ERROR_SUCCESS {
            return Vec::new();
        }
        let mut out = Vec::new();
        let mut buf = vec![0u16; 512];
        for i in 0.. {
            let mut len = buf.len() as u32;
            let r = RegEnumKeyExW(h, i, buf.as_mut_ptr(), &mut len, ptr::null(), ptr::null_mut(), ptr::null_mut(), ptr::null_mut());
            if r != ERROR_SUCCESS {
                break;
            }
            out.push(String::from_utf16_lossy(&buf[..len as usize]));
        }
        RegCloseKey(h);
        out
    }
}

fn write_number(hive: Hive, key: &str, name: &str, kind: u32, data: &[u8]) -> Result<(), String> {
    unsafe {
        let mut h = ptr::null_mut();
        let k = crate::win::wide(key);
        let r = RegOpenKeyExW(root(hive), k.as_ptr(), 0, KEY_SET_VALUE, &mut h);
        if r != ERROR_SUCCESS {
            return Err(failed(r));
        }
        let n = crate::win::wide(name);
        let r = RegSetValueExW(h, n.as_ptr(), 0, kind, data.as_ptr(), data.len() as u32);
        RegCloseKey(h);
        if r == ERROR_SUCCESS { Ok(()) } else { Err(failed(r)) }
    }
}

fn with_com<T>(f: impl FnOnce() -> windows::core::Result<T>) -> Result<T, String> {
    unsafe {
        let init = CoInitializeEx(None, COINIT_APARTMENTTHREADED).is_ok();
        let r = f().map_err(|e| e.message());
        if init {
            CoUninitialize();
        }
        r
    }
}

fn tasks_real() -> Result<Vec<TaskInfo>, String> {
    with_com(|| unsafe {
        let svc: ITaskService = CoCreateInstance(&TaskScheduler, None, CLSCTX_INPROC_SERVER)?;
        let empty = VARIANT::default();
        svc.Connect(&empty, &empty, &empty, &empty)?;
        let root = svc.GetFolder(&BSTR::from("\\"))?;
        let mut out = Vec::new();
        collect_tasks(&root, &mut out)?;
        Ok(out)
    })
}

fn collect_tasks(folder: &ITaskFolder, out: &mut Vec<TaskInfo>) -> windows::core::Result<()> {
    unsafe {
        let tasks = folder.GetTasks(TASK_ENUM_HIDDEN.0)?;
        for i in 1..=tasks.Count()? {
            let Ok(t) = tasks.get_Item(&VARIANT::from(i)) else { continue };
            let Ok(path) = t.Path().map(|p| p.to_string()) else { continue };
            if !candidate_task(&path) {
                continue;
            }
            if !has_logon(&t).unwrap_or(false) {
                continue;
            }
            let name = t.Name().map(|n| n.to_string()).unwrap_or_else(|_| path.rsplit('\\').next().unwrap_or(&path).to_string());
            let action = task_action(&t).unwrap_or_default();
            let enabled = t.Enabled().map(|e| e.as_bool()).unwrap_or(false);
            out.push(TaskInfo { name, path, action, enabled });
        }
        let folders = folder.GetFolders(0)?;
        for i in 1..=folders.Count()? {
            let Ok(f) = folders.get_Item(&VARIANT::from(i)) else { continue };
            let _ = collect_tasks(&f, out);
        }
        Ok(())
    }
}

fn has_logon(t: &IRegisteredTask) -> windows::core::Result<bool> {
    unsafe {
        let def = t.Definition()?;
        let col = def.Triggers()?;
        let mut n = 0;
        col.Count(&mut n)?;
        for i in 1..=n {
            let tr = col.get_Item(i)?;
            let mut ty = TASK_TRIGGER_TYPE2(0);
            tr.Type(&mut ty)?;
            let mut on = VARIANT_BOOL::default();
            tr.Enabled(&mut on)?;
            if ty == TASK_TRIGGER_LOGON && on.as_bool() {
                return Ok(true);
            }
        }
        Ok(false)
    }
}

fn task_action(t: &IRegisteredTask) -> windows::core::Result<String> {
    unsafe {
        let def = t.Definition()?;
        let col = def.Actions()?;
        let mut n = 0;
        let mut parts = Vec::new();
        col.Count(&mut n)?;
        for i in 1..=n {
            let a = col.get_Item(i)?;
            let mut ty = TASK_ACTION_TYPE(0);
            a.Type(&mut ty)?;
            if ty == TASK_ACTION_EXEC {
                let ex: IExecAction = a.cast()?;
                let (mut p, mut args) = (BSTR::new(), BSTR::new());
                let _ = ex.Path(&mut p);
                let _ = ex.Arguments(&mut args);
                let (p, args) = (p.to_string(), args.to_string());
                parts.push(if args.trim().is_empty() { p } else { format!("{p} {args}") });
            }
        }
        Ok(parts.join("; "))
    }
}

fn set_task_real(path: &str, enabled: bool) -> Result<(), String> {
    with_com(|| unsafe {
        let svc: ITaskService = CoCreateInstance(&TaskScheduler, None, CLSCTX_INPROC_SERVER)?;
        let empty = VARIANT::default();
        svc.Connect(&empty, &empty, &empty, &empty)?;
        let (folder_path, name) = match path.rfind('\\') {
            Some(i) if i > 0 => (&path[..i], &path[i + 1..]),
            _ => ("\\", path.trim_start_matches('\\')),
        };
        let folder = svc.GetFolder(&BSTR::from(folder_path))?;
        let task = folder.GetTask(&BSTR::from(name))?;
        task.SetEnabled(VARIANT_BOOL::from(enabled))?;
        Ok(())
    })
    .map_err(|e| tr!("Nie udało się zmienić zadania: {1}", e.trim()))
}
