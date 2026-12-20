//! Windows native shell backend using Win32 + WebView2 (zero external crates).
//! Dynamically loads `WebView2Loader.dll` (adjacent to the `.exe` or system Edge WebView2),
//! serves bundled web files over a loopback or virtual host origin, injects `globalThis.__moteDesktop`,
//! and handles native Win32 dialogs (`GetOpenFileNameW`, `GetSaveFileNameW`, `ShellExecuteW`).

use super::{mime_for, Config};
use crate::json::{self, json_str, Val};
use std::ffi::c_void;
use std::io::{BufRead, BufReader, Write};
use std::net::TcpListener;
use std::path::PathBuf;
use std::ptr;
use std::sync::OnceLock;

type Hwnd = *mut c_void;
type Hinstance = *mut c_void;
type Hresult = i32;
type Lresult = isize;
type Wparam = usize;
type Lparam = isize;

const WM_DESTROY: u32 = 0x0002;
const WM_SIZE: u32 = 0x0005;
const WS_OVERLAPPEDWINDOW: u32 = 0x00CF_0000;
const WS_VISIBLE: u32 = 0x1000_0000;
const CW_USEDEFAULT: i32 = -2147483648;
const SW_SHOW: i32 = 5;

#[repr(C)]
struct Rect {
    left: i32,
    top: i32,
    right: i32,
    bottom: i32,
}

#[repr(C)]
struct WndClassExW {
    cb_size: u32,
    style: u32,
    lpfn_wnd_proc: extern "system" fn(Hwnd, u32, Wparam, Lparam) -> Lresult,
    cb_cls_extra: i32,
    cb_wnd_extra: i32,
    h_instance: Hinstance,
    h_icon: *mut c_void,
    h_cursor: *mut c_void,
    hbr_background: *mut c_void,
    lpsz_menu_name: *const u16,
    lpsz_class_name: *const u16,
    h_icon_sm: *mut c_void,
}

#[repr(C)]
struct Msg {
    hwnd: Hwnd,
    message: u32,
    w_param: Wparam,
    l_param: Lparam,
    time: u32,
    pt_x: i32,
    pt_y: i32,
}

#[repr(C)]
struct OpenFileNameW {
    l_struct_size: u32,
    hwnd_owner: Hwnd,
    h_instance: Hinstance,
    lpstr_filter: *const u16,
    lpstr_custom_filter: *mut u16,
    n_max_cust_filter: u32,
    n_filter_index: u32,
    lpstr_file: *mut u16,
    n_max_file: u32,
    lpstr_file_title: *mut u16,
    n_max_file_title: u32,
    lpstr_initial_dir: *const u16,
    lpstr_title: *const u16,
    flags: u32,
    n_file_offset: u16,
    n_file_extension: u16,
    lpstr_def_ext: *const u16,
    l_cust_data: isize,
    lpfn_hook: *mut c_void,
    lp_template_name: *const u16,
    pv_reserved: *mut c_void,
    dw_reserved: u32,
    flags_ex: u32,
}

#[link(name = "user32")]
extern "system" {
    fn RegisterClassExW(wc: *const WndClassExW) -> u16;
    fn CreateWindowExW(
        ex: u32,
        cls: *const u16,
        title: *const u16,
        style: u32,
        x: i32,
        y: i32,
        w: i32,
        h: i32,
        parent: Hwnd,
        menu: *mut c_void,
        inst: Hinstance,
        param: *mut c_void,
    ) -> Hwnd;
    fn ShowWindow(hwnd: Hwnd, cmd: i32) -> i32;
    fn DefWindowProcW(hwnd: Hwnd, msg: u32, w: Wparam, l: Lparam) -> Lresult;
    fn GetMessageW(msg: *mut Msg, hwnd: Hwnd, min: u32, max: u32) -> i32;
    fn TranslateMessage(msg: *const Msg) -> i32;
    fn DispatchMessageW(msg: *const Msg) -> Lresult;
    fn PostQuitMessage(code: i32);
    fn SetWindowTextW(hwnd: Hwnd, text: *const u16) -> i32;
    fn GetClientRect(hwnd: Hwnd, rect: *mut Rect) -> i32;
}

#[link(name = "kernel32")]
extern "system" {
    fn GetModuleHandleW(name: *const u16) -> Hinstance;
    fn LoadLibraryW(name: *const u16) -> *mut c_void;
    fn GetProcAddress(module: *mut c_void, name: *const u8) -> *mut c_void;
}

#[link(name = "ole32")]
extern "system" {
    fn CoInitializeEx(reserved: *mut c_void, coinit: u32) -> Hresult;
    fn CoTaskMemFree(pv: *mut c_void);
}

#[link(name = "comdlg32")]
extern "system" {
    fn GetOpenFileNameW(ofn: *mut OpenFileNameW) -> i32;
    fn GetSaveFileNameW(ofn: *mut OpenFileNameW) -> i32;
}

#[link(name = "shell32")]
extern "system" {
    fn ShellExecuteW(
        hwnd: Hwnd,
        op: *const u16,
        file: *const u16,
        params: *const u16,
        dir: *const u16,
        show: i32,
    ) -> *mut c_void;
}

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

fn from_wide(buf: &[u16]) -> String {
    let end = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
    String::from_utf16_lossy(&buf[..end])
}

// Minimal COM vtable wrappers for ICoreWebView2Controller & ICoreWebView2.
struct WinState {
    config: Config,
    hwnd: usize,
    start_url: String,
    bootstrap_js: String,
    controller: std::sync::Mutex<usize>,
    webview: std::sync::Mutex<usize>,
}

static STATE: OnceLock<WinState> = OnceLock::new();

pub fn run(config: Config) -> Result<(), String> {
    let start_url = if let Some(dev) = &config.dev_url {
        dev.clone()
    } else if let Some(web_dir) = &config.web_dir {
        start_static_loopback(web_dir.clone())?
    } else {
        return Err("mote-desktop: missing web directory or dev URL".into());
    };

    let bootstrap_js = build_bootstrap_script(&config);
    unsafe {
        let _ = CoInitializeEx(ptr::null_mut(), 2); // COINIT_APARTMENTTHREADED

        // Load WebView2Loader.dll before creating window so missing WebView2 fails cleanly.
        let loader_name = wide("WebView2Loader.dll");
        let loader = LoadLibraryW(loader_name.as_ptr());
        if loader.is_null() {
            return Err(
                "mote-desktop: WebView2Loader.dll not found beside the executable (install Microsoft Edge WebView2 Runtime)"
                    .into(),
            );
        }
        let create_env_ptr = GetProcAddress(
            loader,
            b"CreateCoreWebView2EnvironmentWithOptions\0".as_ptr(),
        );
        if create_env_ptr.is_null() {
            return Err("mote-desktop: CreateCoreWebView2EnvironmentWithOptions missing in WebView2Loader.dll".into());
        }
        let create_env: extern "system" fn(
            *const u16,
            *const u16,
            *mut c_void,
            *mut c_void,
        ) -> Hresult = std::mem::transmute(create_env_ptr);

        let inst = GetModuleHandleW(ptr::null());
        let cls_name = wide("MoteDesktopWindow");
        let title_w = wide(&config.title);
        let wc = WndClassExW {
            cb_size: std::mem::size_of::<WndClassExW>() as u32,
            style: 0,
            lpfn_wnd_proc: wnd_proc,
            cb_cls_extra: 0,
            cb_wnd_extra: 0,
            h_instance: inst,
            h_icon: ptr::null_mut(),
            h_cursor: ptr::null_mut(),
            hbr_background: ptr::null_mut(),
            lpsz_menu_name: ptr::null(),
            lpsz_class_name: cls_name.as_ptr(),
            h_icon_sm: ptr::null_mut(),
        };
        RegisterClassExW(&wc);
        let hwnd = CreateWindowExW(
            0,
            cls_name.as_ptr(),
            title_w.as_ptr(),
            WS_OVERLAPPEDWINDOW | WS_VISIBLE,
            CW_USEDEFAULT,
            CW_USEDEFAULT,
            config.width as i32,
            config.height as i32,
            ptr::null_mut(),
            ptr::null_mut(),
            inst,
            ptr::null_mut(),
        );
        if hwnd.is_null() {
            return Err("mote-desktop: CreateWindowExW failed".into());
        }
        let _ = STATE.set(WinState {
            config,
            hwnd: hwnd as usize,
            start_url,
            bootstrap_js,
            controller: std::sync::Mutex::new(0),
            webview: std::sync::Mutex::new(0),
        });
        ShowWindow(hwnd, SW_SHOW);

        let env_handler = Box::into_raw(Box::new(ComHandler {
            vtable: &ENV_HANDLER_VTBL,
        }));
        let hr = create_env(
            ptr::null(),
            ptr::null(),
            ptr::null_mut(),
            env_handler as *mut c_void,
        );
        if hr < 0 {
            return Err(format!(
                "mote-desktop: CreateCoreWebView2EnvironmentWithOptions failed (0x{hr:08x})"
            ));
        }

        let mut msg: Msg = std::mem::zeroed();
        while GetMessageW(&mut msg, ptr::null_mut(), 0, 0) > 0 {
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
        crate::host::shutdown_active();
    }
    Ok(())
}

fn build_bootstrap_script(config: &Config) -> String {
    let url = config.host_url.as_deref().unwrap_or("");
    let tok = config.host_token.as_deref().unwrap_or("");
    let mut js = format!(
        "Object.defineProperty(globalThis,\"__moteDesktop\",{{value:Object.freeze({{url:{},token:{},platform:\"windows\"}}),enumerable:false,writable:false,configurable:false}});",
        json_str(url),
        json_str(tok)
    );
    if let Some(remote) = &config.remote_url {
        js.push_str(&format!(
            "Object.defineProperty(globalThis,\"__moteRemote\",{{value:{},enumerable:false,writable:false,configurable:false}});",
            json_str(remote)
        ));
    }
    js
}

/// Lightweight loopback static server on `127.0.0.1:0` serving bundled web assets for WebView2.
fn start_static_loopback(web_dir: PathBuf) -> Result<String, String> {
    let listener = TcpListener::bind(("127.0.0.1", 0))
        .map_err(|e| format!("mote-desktop: failed to bind loopback: {e}"))?;
    let port = listener
        .local_addr()
        .map_err(|e| format!("mote-desktop: local_addr failed: {e}"))?
        .port();
    std::thread::spawn(move || {
        for mut stream in listener.incoming().flatten() {
            let mut line = String::new();
            let mut reader = BufReader::new(&stream);
            if reader.read_line(&mut line).is_err() {
                continue;
            }
            let raw_path = line
                .split_whitespace()
                .nth(1)
                .unwrap_or("/")
                .split('?')
                .next()
                .unwrap_or("/");
            let trimmed = raw_path.trim_start_matches('/');
            let (status, mime, body) = if trimmed.split('/').any(|s| s == "..") {
                ("403 Forbidden", "text/plain", b"forbidden".to_vec())
            } else {
                let rel = if trimmed.is_empty() {
                    "index.html"
                } else {
                    trimmed
                };
                let cand = web_dir.join(rel);
                if cand.is_file() {
                    if let Ok(b) = std::fs::read(&cand) {
                        ("200 OK", mime_for(rel), b)
                    } else {
                        ("404 Not Found", "text/plain", b"not found".to_vec())
                    }
                } else if !rel.rsplit('/').next().unwrap_or("").contains('.') {
                    if let Ok(b) = std::fs::read(web_dir.join("index.html")) {
                        ("200 OK", "text/html; charset=utf-8", b)
                    } else {
                        ("404 Not Found", "text/plain", b"not found".to_vec())
                    }
                } else {
                    ("404 Not Found", "text/plain", b"not found".to_vec())
                }
            };
            let head = format!(
                "HTTP/1.1 {status}\r\nContent-Type: {mime}\r\nContent-Length: {}\r\nCache-Control: no-store\r\nConnection: close\r\n\r\n",
                body.len()
            );
            let _ = stream
                .write_all(head.as_bytes())
                .and_then(|_| stream.write_all(&body));
        }
    });
    Ok(format!("http://127.0.0.1:{port}/"))
}

extern "system" fn wnd_proc(hwnd: Hwnd, msg: u32, w: Wparam, l: Lparam) -> Lresult {
    unsafe {
        match msg {
            WM_SIZE => {
                if let Some(st) = STATE.get() {
                    let ctrl = *st.controller.lock().unwrap();
                    if ctrl != 0 {
                        resize_controller(hwnd, ctrl as *mut c_void);
                    }
                }
                0
            }
            WM_DESTROY => {
                crate::host::shutdown_active();
                PostQuitMessage(0);
                0
            }
            _ => DefWindowProcW(hwnd, msg, w, l),
        }
    }
}

unsafe fn resize_controller(hwnd: Hwnd, ctrl: *mut c_void) {
    let mut rc = Rect {
        left: 0,
        top: 0,
        right: 0,
        bottom: 0,
    };
    GetClientRect(hwnd, &mut rc);
    // ICoreWebView2Controller::put_Bounds is vtable slot 6.
    let vtbl = *(ctrl as *const *const *const c_void);
    let put_bounds: extern "system" fn(*mut c_void, Rect) -> Hresult =
        std::mem::transmute(*vtbl.add(6));
    let _ = put_bounds(ctrl, rc);
}

#[repr(C)]
struct ComVtable {
    qi: extern "system" fn(*mut c_void, *const c_void, *mut *mut c_void) -> Hresult,
    add_ref: extern "system" fn(*mut c_void) -> u32,
    release: extern "system" fn(*mut c_void) -> u32,
    invoke: extern "system" fn(*mut c_void, Hresult, *mut c_void) -> Hresult,
}

#[repr(C)]
struct ComHandler {
    vtable: *const ComVtable,
}

extern "system" fn com_qi(
    this: *mut c_void,
    _iid: *const c_void,
    out: *mut *mut c_void,
) -> Hresult {
    unsafe {
        *out = this;
    }
    0
}
extern "system" fn com_add_ref(_this: *mut c_void) -> u32 {
    2
}
extern "system" fn com_release(_this: *mut c_void) -> u32 {
    1
}

static ENV_HANDLER_VTBL: ComVtable = ComVtable {
    qi: com_qi,
    add_ref: com_add_ref,
    release: com_release,
    invoke: on_env_created,
};
static CTRL_HANDLER_VTBL: ComVtable = ComVtable {
    qi: com_qi,
    add_ref: com_add_ref,
    release: com_release,
    invoke: on_ctrl_created,
};
static MSG_HANDLER_VTBL: ComVtable = ComVtable {
    qi: com_qi,
    add_ref: com_add_ref,
    release: com_release,
    invoke: on_web_message,
};

extern "system" fn on_env_created(_this: *mut c_void, hr: Hresult, env: *mut c_void) -> Hresult {
    if hr < 0 || env.is_null() {
        return hr;
    }
    unsafe {
        let Some(st) = STATE.get() else { return 0 };
        let vtbl = *(env as *const *const *const c_void);
        // ICoreWebView2Environment::CreateCoreWebView2Controller is vtable slot 3.
        let create_ctrl: extern "system" fn(*mut c_void, Hwnd, *mut c_void) -> Hresult =
            std::mem::transmute(*vtbl.add(3));
        let handler = Box::into_raw(Box::new(ComHandler {
            vtable: &CTRL_HANDLER_VTBL,
        }));
        create_ctrl(env, st.hwnd as Hwnd, handler as *mut c_void)
    }
}

extern "system" fn on_ctrl_created(_this: *mut c_void, hr: Hresult, ctrl: *mut c_void) -> Hresult {
    if hr < 0 || ctrl.is_null() {
        return hr;
    }
    unsafe {
        let Some(st) = STATE.get() else { return 0 };
        *st.controller.lock().unwrap() = ctrl as usize;
        // Keep controller alive via AddRef (slot 1).
        let cvtbl = *(ctrl as *const *const *const c_void);
        let add_ref: extern "system" fn(*mut c_void) -> u32 = std::mem::transmute(*cvtbl.add(1));
        add_ref(ctrl);
        resize_controller(st.hwnd as Hwnd, ctrl);

        // ICoreWebView2Controller::get_CoreWebView2 is slot 25.
        let get_wv: extern "system" fn(*mut c_void, *mut *mut c_void) -> Hresult =
            std::mem::transmute(*cvtbl.add(25));
        let mut wv: *mut c_void = ptr::null_mut();
        if get_wv(ctrl, &mut wv) < 0 || wv.is_null() {
            return 0;
        }
        *st.webview.lock().unwrap() = wv as usize;
        let wvtbl = *(wv as *const *const *const c_void);
        let w_add_ref: extern "system" fn(*mut c_void) -> u32 = std::mem::transmute(*wvtbl.add(1));
        w_add_ref(wv);

        // AddScriptToExecuteOnDocumentCreated (slot 27)
        let add_script: extern "system" fn(*mut c_void, *const u16, *mut c_void) -> Hresult =
            std::mem::transmute(*wvtbl.add(27));
        let boot_w = wide(&st.bootstrap_js);
        let _ = add_script(wv, boot_w.as_ptr(), ptr::null_mut());

        // add_WebMessageReceived (slot 34)
        let add_msg: extern "system" fn(*mut c_void, *mut c_void, *mut i64) -> Hresult =
            std::mem::transmute(*wvtbl.add(34));
        let mut tok: i64 = 0;
        let mh = Box::into_raw(Box::new(ComHandler {
            vtable: &MSG_HANDLER_VTBL,
        }));
        let _ = add_msg(wv, mh as *mut c_void, &mut tok);

        // Navigate (slot 5)
        let nav: extern "system" fn(*mut c_void, *const u16) -> Hresult =
            std::mem::transmute(*wvtbl.add(5));
        let url_w = wide(&st.start_url);
        let _ = nav(wv, url_w.as_ptr());
    }
    0
}

extern "system" fn on_web_message(
    _this: *mut c_void,
    _sender_or_hr: Hresult,
    args: *mut c_void,
) -> Hresult {
    if args.is_null() {
        return 0;
    }
    unsafe {
        let Some(st) = STATE.get() else { return 0 };
        let avtbl = *(args as *const *const *const c_void);
        // ICoreWebView2WebMessageReceivedEventArgs::TryGetWebMessageAsString is slot 5.
        let get_str: extern "system" fn(*mut c_void, *mut *mut u16) -> Hresult =
            std::mem::transmute(*avtbl.add(5));
        let mut ptr_w: *mut u16 = ptr::null_mut();
        if get_str(args, &mut ptr_w) < 0 || ptr_w.is_null() {
            return 0;
        }
        let mut len = 0usize;
        while *ptr_w.add(len) != 0 {
            len += 1;
        }
        let raw = String::from_utf16_lossy(std::slice::from_raw_parts(ptr_w, len));
        CoTaskMemFree(ptr_w as *mut c_void);

        let Ok(val) = json::parse(&raw) else { return 0 };
        let id = val.get("id").and_then(|v| v.as_f64()).unwrap_or(0.0) as u64;
        let cmd = val.get("cmd").and_then(|v| v.as_str()).unwrap_or("");
        let payload = val.get("payload").cloned().unwrap_or(Val::Null);
        let reply = handle_win_cmd(st.hwnd as Hwnd, cmd, &payload);
        if id != 0 {
            let wv = *st.webview.lock().unwrap();
            if wv != 0 {
                let js = match reply {
                    Ok(v) => format!(
                        "window.__moteShellReply&&window.__moteShellReply({id},true,{})",
                        v.to_json()
                    ),
                    Err(e) => format!(
                        "window.__moteShellReply&&window.__moteShellReply({id},false,{})",
                        json_str(&e)
                    ),
                };
                let wvtbl = *(wv as *const *const *const c_void);
                // ExecuteScript is slot 29.
                let exec: extern "system" fn(*mut c_void, *const u16, *mut c_void) -> Hresult =
                    std::mem::transmute(*wvtbl.add(29));
                let js_w = wide(&js);
                let _ = exec(wv as *mut c_void, js_w.as_ptr(), ptr::null_mut());
            }
        }
    }
    0
}

unsafe fn handle_win_cmd(hwnd: Hwnd, cmd: &str, payload: &Val) -> Result<Val, String> {
    match cmd {
        "setTitle" => {
            if let Some(t) = payload
                .get("value")
                .or_else(|| payload.get("title"))
                .and_then(|v| v.as_str())
            {
                let tw = wide(t);
                SetWindowTextW(hwnd, tw.as_ptr());
            }
            Ok(Val::Null)
        }
        "setBadge" => Ok(Val::Null),
        "openFile" => {
            let mut file_buf = vec![0u16; 32768];
            let title_w = wide(
                payload
                    .get("title")
                    .and_then(|v| v.as_str())
                    .unwrap_or("Open File"),
            );
            let multiple = payload
                .get("multiple")
                .and_then(|v| v.as_bool())
                .unwrap_or(false);
            let mut ofn: OpenFileNameW = std::mem::zeroed();
            ofn.l_struct_size = std::mem::size_of::<OpenFileNameW>() as u32;
            ofn.hwnd_owner = hwnd;
            ofn.lpstr_file = file_buf.as_mut_ptr();
            ofn.n_max_file = file_buf.len() as u32;
            ofn.lpstr_title = title_w.as_ptr();
            // OFN_FILEMUSTEXIST (0x1000) | OFN_EXPLORER (0x80000) | optional OFN_ALLOWMULTISELECT (0x200)
            ofn.flags = 0x0008_1000 | if multiple { 0x0200 } else { 0 };
            if GetOpenFileNameW(&mut ofn) == 0 {
                return Ok(Val::Null);
            }
            let first = from_wide(&file_buf);
            Ok(Val::Arr(vec![Val::Str(first)]))
        }
        "saveFile" => {
            let mut file_buf = vec![0u16; 4096];
            if let Some(def) = payload.get("defaultName").and_then(|v| v.as_str()) {
                let dw = wide(def);
                let n = dw.len().min(file_buf.len());
                file_buf[..n].copy_from_slice(&dw[..n]);
            }
            let title_w = wide(
                payload
                    .get("title")
                    .and_then(|v| v.as_str())
                    .unwrap_or("Save File"),
            );
            let mut ofn: OpenFileNameW = std::mem::zeroed();
            ofn.l_struct_size = std::mem::size_of::<OpenFileNameW>() as u32;
            ofn.hwnd_owner = hwnd;
            ofn.lpstr_file = file_buf.as_mut_ptr();
            ofn.n_max_file = file_buf.len() as u32;
            ofn.lpstr_title = title_w.as_ptr();
            ofn.flags = 0x0008_0002; // OFN_OVERWRITEPROMPT | OFN_EXPLORER
            if GetSaveFileNameW(&mut ofn) == 0 {
                return Ok(Val::Null);
            }
            Ok(Val::Str(from_wide(&file_buf)))
        }
        "reveal" => {
            if let Some(p) = payload.get("path").and_then(|v| v.as_str()) {
                let op = wide("open");
                let exe = wide("explorer.exe");
                let arg = wide(&format!("/select,\"{p}\""));
                ShellExecuteW(
                    hwnd,
                    op.as_ptr(),
                    exe.as_ptr(),
                    arg.as_ptr(),
                    ptr::null(),
                    SW_SHOW,
                );
            }
            Ok(Val::Null)
        }
        "openExternal" => {
            let url = payload
                .get("value")
                .or_else(|| payload.get("url"))
                .and_then(|v| v.as_str())
                .unwrap_or("");
            if !(url.starts_with("https://")
                || url.starts_with("http://")
                || url.starts_with("mailto:"))
            {
                return Err(
                    "desktop.openExternal only allows http://, https://, or mailto: URLs".into(),
                );
            }
            let op = wide("open");
            let u = wide(url);
            ShellExecuteW(
                hwnd,
                op.as_ptr(),
                u.as_ptr(),
                ptr::null(),
                ptr::null(),
                SW_SHOW,
            );
            Ok(Val::Null)
        }
        "checkUpdate" => {
            let st = STATE
                .get()
                .ok_or_else(|| "window state unavailable".to_string())?;
            let url = st.config.update_url.as_deref().unwrap_or("");
            let pk = st.config.update_pubkey.as_deref().unwrap_or("");
            match crate::updater::check_update(&st.config.version, url, pk)? {
                Some(m) => Ok(crate::updater::manifest_to_val(&m)),
                None => Ok(Val::Null),
            }
        }
        "installUpdate" => Ok(Val::Bool(crate::updater::install_pending_update()?)),
        _ => Err(format!("desktop.{cmd} not supported on this platform yet")),
    }
}
