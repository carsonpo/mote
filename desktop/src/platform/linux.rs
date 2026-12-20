//! Linux native shell backend using GTK3 + WebKit2GTK via dynamic `dlopen` (zero external crates).
//! Automatically tries `libwebkit2gtk-4.1.so.0` (modern Ubuntu/Fedora/Arch) then `libwebkit2gtk-4.0.so.0`.

use super::{mime_for, Config};
use crate::json::{self, json_str, Val};
use std::ffi::{c_char, c_int, c_void, CStr, CString};
use std::path::Path;
use std::ptr;
use std::sync::OnceLock;

const RTLD_LAZY: c_int = 1;
const RTLD_GLOBAL: c_int = 0x100;

extern "C" {
    fn dlopen(filename: *const c_char, flags: c_int) -> *mut c_void;
    fn dlsym(handle: *mut c_void, symbol: *const c_char) -> *mut c_void;
}

unsafe fn load_lib(names: &[&str]) -> Result<*mut c_void, String> {
    for name in names {
        let c = CString::new(*name).unwrap();
        let h = dlopen(c.as_ptr(), RTLD_LAZY | RTLD_GLOBAL);
        if !h.is_null() {
            return Ok(h);
        }
    }
    Err(format!(
        "mote-desktop: could not load any of {} (install libwebkit2gtk-4.1-0 / webkit2gtk)",
        names.join(", ")
    ))
}

unsafe fn sym<T>(lib: *mut c_void, name: &str) -> Result<T, String> {
    let c = CString::new(name).unwrap();
    let p = dlsym(lib, c.as_ptr());
    if p.is_null() {
        return Err(format!("mote-desktop: missing symbol `{name}`"));
    }
    Ok(std::mem::transmute_copy(&p))
}

struct LinuxState {
    config: Config,
    window: usize,
    webview: usize,
    gtk_window_set_title: extern "C" fn(*mut c_void, *const c_char),
    gtk_main_quit: extern "C" fn(),
    webkit_eval: extern "C" fn(*mut c_void, *const c_char, *mut c_void, *mut c_void, *mut c_void),
    webkit_uri_scheme_request_get_uri: extern "C" fn(*mut c_void) -> *const c_char,
    webkit_uri_scheme_request_finish: extern "C" fn(*mut c_void, *mut c_void, i64, *const c_char),
    g_memory_input_stream_new_from_data:
        extern "C" fn(*const c_void, isize, *mut c_void) -> *mut c_void,
    gtk_file_chooser_dialog_new: extern "C" fn(
        *const c_char,
        *mut c_void,
        c_int,
        *const c_char,
        c_int,
        *const c_char,
        c_int,
        *mut c_void,
    ) -> *mut c_void,
    gtk_file_chooser_set_select_multiple: extern "C" fn(*mut c_void, c_int),
    gtk_file_chooser_set_current_name: extern "C" fn(*mut c_void, *const c_char),
    gtk_file_chooser_get_filename: extern "C" fn(*mut c_void) -> *mut c_char,
    gtk_file_chooser_get_filenames: extern "C" fn(*mut c_void) -> *mut GSList,
    gtk_dialog_run: extern "C" fn(*mut c_void) -> c_int,
    gtk_widget_destroy: extern "C" fn(*mut c_void),
    g_free: extern "C" fn(*mut c_void),
    g_slist_free: extern "C" fn(*mut GSList),
    jsc_value_to_string: Option<extern "C" fn(*mut c_void) -> *mut c_char>,
    webkit_js_result_get_js_value: Option<extern "C" fn(*mut c_void) -> *mut c_void>,
}

#[repr(C)]
struct GSList {
    data: *mut c_void,
    next: *mut GSList,
}

static STATE: OnceLock<LinuxState> = OnceLock::new();

pub fn run(config: Config) -> Result<(), String> {
    unsafe {
        let gtk = load_lib(&["libgtk-3.so.0"])?;
        let wk = load_lib(&["libwebkit2gtk-4.1.so.0", "libwebkit2gtk-4.0.so.0"])?;
        let gobj = load_lib(&["libgobject-2.0.so.0"])?;
        let gio = load_lib(&["libgio-2.0.so.0"])?;
        let glib = load_lib(&["libglib-2.0.so.0"])?;
        let jsc = load_lib(&[
            "libjavascriptcoregtk-4.1.so.0",
            "libjavascriptcoregtk-4.0.so.0",
        ])
        .ok();

        let gtk_init: extern "C" fn(*mut c_int, *mut *mut *mut c_char) = sym(gtk, "gtk_init")?;
        let gtk_window_new: extern "C" fn(c_int) -> *mut c_void = sym(gtk, "gtk_window_new")?;
        let gtk_window_set_title: extern "C" fn(*mut c_void, *const c_char) =
            sym(gtk, "gtk_window_set_title")?;
        let gtk_window_set_default_size: extern "C" fn(*mut c_void, c_int, c_int) =
            sym(gtk, "gtk_window_set_default_size")?;
        let gtk_container_add: extern "C" fn(*mut c_void, *mut c_void) =
            sym(gtk, "gtk_container_add")?;
        let gtk_widget_show_all: extern "C" fn(*mut c_void) = sym(gtk, "gtk_widget_show_all")?;
        let gtk_main: extern "C" fn() = sym(gtk, "gtk_main")?;
        let gtk_main_quit: extern "C" fn() = sym(gtk, "gtk_main_quit")?;
        let g_signal_connect_data: extern "C" fn(
            *mut c_void,
            *const c_char,
            *const c_void,
            *mut c_void,
            *mut c_void,
            c_int,
        ) -> u64 = sym(gobj, "g_signal_connect_data")?;

        let wk_ctx_default: extern "C" fn() -> *mut c_void =
            sym(wk, "webkit_web_context_get_default")?;
        let wk_ctx_register_scheme: extern "C" fn(
            *mut c_void,
            *const c_char,
            *const c_void,
            *mut c_void,
            *mut c_void,
        ) = sym(wk, "webkit_web_context_register_uri_scheme")?;
        let wk_ucm_new: extern "C" fn() -> *mut c_void =
            sym(wk, "webkit_user_content_manager_new")?;
        let wk_ucm_add_script: extern "C" fn(*mut c_void, *mut c_void) =
            sym(wk, "webkit_user_content_manager_add_script")?;
        let wk_ucm_reg_handler: extern "C" fn(*mut c_void, *const c_char) -> c_int = sym(
            wk,
            "webkit_user_content_manager_register_script_message_handler",
        )?;
        let wk_user_script_new: extern "C" fn(
            *const c_char,
            c_int,
            c_int,
            *const *const c_char,
            *const *const c_char,
        ) -> *mut c_void = sym(wk, "webkit_user_script_new")?;
        let wk_view_new_with_ucm: extern "C" fn(*mut c_void) -> *mut c_void =
            sym(wk, "webkit_web_view_new_with_user_content_manager")?;
        let wk_view_load_uri: extern "C" fn(*mut c_void, *const c_char) =
            sym(wk, "webkit_web_view_load_uri")?;
        let wk_view_get_settings: extern "C" fn(*mut c_void) -> *mut c_void =
            sym(wk, "webkit_web_view_get_settings")?;
        let wk_settings_dev: extern "C" fn(*mut c_void, c_int) =
            sym(wk, "webkit_settings_set_enable_developer_extras")?;

        gtk_init(ptr::null_mut(), ptr::null_mut());

        if config.web_dir.is_some() {
            let ctx = wk_ctx_default();
            let scheme = CString::new("mote").unwrap();
            wk_ctx_register_scheme(
                ctx,
                scheme.as_ptr(),
                on_uri_scheme as *const c_void,
                ptr::null_mut(),
                ptr::null_mut(),
            );
        }

        let ucm = wk_ucm_new();
        let boot = CString::new(build_bootstrap_script(&config)).unwrap();
        // WEBKIT_USER_CONTENT_INJECT_TOP_FRAME = 1, WEBKIT_USER_SCRIPT_INJECT_AT_DOCUMENT_START = 0
        let script = wk_user_script_new(boot.as_ptr(), 1, 0, ptr::null(), ptr::null());
        wk_ucm_add_script(ucm, script);
        let handler_name = CString::new("moteShell").unwrap();
        wk_ucm_reg_handler(ucm, handler_name.as_ptr());
        let sig_msg = CString::new("script-message-received::moteShell").unwrap();
        g_signal_connect_data(
            ucm,
            sig_msg.as_ptr(),
            on_script_message as *const c_void,
            ptr::null_mut(),
            ptr::null_mut(),
            0,
        );

        let window = gtk_window_new(0);
        let title_c =
            CString::new(config.title.as_str()).unwrap_or_else(|_| CString::new("Mote").unwrap());
        gtk_window_set_title(window, title_c.as_ptr());
        gtk_window_set_default_size(window, config.width as c_int, config.height as c_int);
        let sig_destroy = CString::new("destroy").unwrap();
        g_signal_connect_data(
            window,
            sig_destroy.as_ptr(),
            on_destroy as *const c_void,
            ptr::null_mut(),
            ptr::null_mut(),
            0,
        );

        let webview = wk_view_new_with_ucm(ucm);
        if config.inspector {
            let settings = wk_view_get_settings(webview);
            wk_settings_dev(settings, 1);
        }
        gtk_container_add(window, webview);

        let _ = STATE.set(LinuxState {
            config: config.clone(),
            window: window as usize,
            webview: webview as usize,
            gtk_window_set_title,
            gtk_main_quit,
            webkit_eval: sym(wk, "webkit_web_view_run_javascript")?,
            webkit_uri_scheme_request_get_uri: sym(wk, "webkit_uri_scheme_request_get_uri")?,
            webkit_uri_scheme_request_finish: sym(wk, "webkit_uri_scheme_request_finish")?,
            g_memory_input_stream_new_from_data: sym(gio, "g_memory_input_stream_new_from_data")?,
            gtk_file_chooser_dialog_new: sym(gtk, "gtk_file_chooser_dialog_new")?,
            gtk_file_chooser_set_select_multiple: sym(gtk, "gtk_file_chooser_set_select_multiple")?,
            gtk_file_chooser_set_current_name: sym(gtk, "gtk_file_chooser_set_current_name")?,
            gtk_file_chooser_get_filename: sym(gtk, "gtk_file_chooser_get_filename")?,
            gtk_file_chooser_get_filenames: sym(gtk, "gtk_file_chooser_get_filenames")?,
            gtk_dialog_run: sym(gtk, "gtk_dialog_run")?,
            gtk_widget_destroy: sym(gtk, "gtk_widget_destroy")?,
            g_free: sym(glib, "g_free")?,
            g_slist_free: sym(glib, "g_slist_free")?,
            jsc_value_to_string: jsc.and_then(|h| sym(h, "jsc_value_to_string").ok()),
            webkit_js_result_get_js_value: sym(wk, "webkit_javascript_result_get_js_value").ok(),
        });

        let start_url = CString::new(config.dev_url.as_deref().unwrap_or("mote://app/")).unwrap();
        wk_view_load_uri(webview, start_url.as_ptr());
        gtk_widget_show_all(window);
        gtk_main();
        crate::host::shutdown_active();
    }
    Ok(())
}

fn build_bootstrap_script(config: &Config) -> String {
    let url = config.host_url.as_deref().unwrap_or("");
    let tok = config.host_token.as_deref().unwrap_or("");
    let mut js = format!(
        "Object.defineProperty(globalThis,\"__moteDesktop\",{{value:Object.freeze({{url:{},token:{},platform:\"linux\"}}),enumerable:false,writable:false,configurable:false}});",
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

extern "C" fn on_destroy(_widget: *mut c_void, _data: *mut c_void) {
    crate::host::shutdown_active();
    if let Some(st) = STATE.get() {
        (st.gtk_main_quit)();
    }
}

extern "C" fn on_uri_scheme(req: *mut c_void, _data: *mut c_void) {
    unsafe {
        let Some(st) = STATE.get() else { return };
        let Some(web_dir) = st.config.web_dir.as_ref() else {
            return;
        };
        let uri_ptr = (st.webkit_uri_scheme_request_get_uri)(req);
        if uri_ptr.is_null() {
            return;
        }
        let uri = CStr::from_ptr(uri_ptr).to_string_lossy();
        let path = uri
            .strip_prefix("mote://app")
            .unwrap_or("/")
            .split('?')
            .next()
            .unwrap_or("/");
        let (mime, bytes) = resolve_asset(web_dir, path);
        let len = bytes.len();
        let boxed = bytes.into_boxed_slice();
        let ptr = Box::into_raw(boxed) as *const c_void;
        let stream = (st.g_memory_input_stream_new_from_data)(ptr, len as isize, ptr::null_mut());
        let mime_c = CString::new(mime).unwrap();
        (st.webkit_uri_scheme_request_finish)(req, stream, len as i64, mime_c.as_ptr());
    }
}

fn resolve_asset(web_dir: &Path, raw_path: &str) -> (&'static str, Vec<u8>) {
    let trimmed = raw_path.trim_start_matches('/');
    if trimmed.split('/').any(|seg| seg == "..") {
        return ("text/plain; charset=utf-8", b"forbidden".to_vec());
    }
    let rel = if trimmed.is_empty() {
        "index.html"
    } else {
        trimmed
    };
    let cand = web_dir.join(rel);
    if cand.is_file() {
        if let Ok(b) = std::fs::read(&cand) {
            return (mime_for(rel), b);
        }
    }
    let last = rel.rsplit('/').next().unwrap_or("");
    if !last.contains('.') {
        if let Ok(b) = std::fs::read(web_dir.join("index.html")) {
            return ("text/html; charset=utf-8", b);
        }
    }
    ("text/plain; charset=utf-8", b"not found".to_vec())
}

extern "C" fn on_script_message(_ucm: *mut c_void, js_result: *mut c_void, _data: *mut c_void) {
    unsafe {
        let Some(st) = STATE.get() else { return };
        let (Some(get_val), Some(to_str)) =
            (st.webkit_js_result_get_js_value, st.jsc_value_to_string)
        else {
            return;
        };
        let jv = get_val(js_result);
        if jv.is_null() {
            return;
        }
        let s_ptr = to_str(jv);
        if s_ptr.is_null() {
            return;
        }
        let raw = CStr::from_ptr(s_ptr).to_string_lossy().into_owned();
        (st.g_free)(s_ptr as *mut c_void);

        let Ok(val) = json::parse(&raw) else { return };
        let id = val.get("id").and_then(|v| v.as_f64()).unwrap_or(0.0) as u64;
        let cmd = val.get("cmd").and_then(|v| v.as_str()).unwrap_or("");
        let payload = val.get("payload").cloned().unwrap_or(Val::Null);
        let reply = handle_cmd(st, cmd, &payload);
        if id != 0 {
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
            if let Ok(c) = CString::new(js) {
                (st.webkit_eval)(
                    st.webview as *mut c_void,
                    c.as_ptr(),
                    ptr::null_mut(),
                    ptr::null_mut(),
                    ptr::null_mut(),
                );
            }
        }
    }
}

unsafe fn handle_cmd(st: &LinuxState, cmd: &str, payload: &Val) -> Result<Val, String> {
    const GTK_RESPONSE_ACCEPT: c_int = -3;
    const GTK_RESPONSE_CANCEL: c_int = -6;
    match cmd {
        "setTitle" => {
            if let Some(t) = payload
                .get("value")
                .or_else(|| payload.get("title"))
                .and_then(|v| v.as_str())
            {
                if let Ok(c) = CString::new(t) {
                    (st.gtk_window_set_title)(st.window as *mut c_void, c.as_ptr());
                }
            }
            Ok(Val::Null)
        }
        "setBadge" => Ok(Val::Null),
        "openFile" => {
            let title = CString::new(
                payload
                    .get("title")
                    .and_then(|v| v.as_str())
                    .unwrap_or("Open File"),
            )
            .unwrap();
            let cancel = CString::new("Cancel").unwrap();
            let open = CString::new("Open").unwrap();
            let dlg = (st.gtk_file_chooser_dialog_new)(
                title.as_ptr(),
                st.window as *mut c_void,
                0, // GTK_FILE_CHOOSER_ACTION_OPEN
                cancel.as_ptr(),
                GTK_RESPONSE_CANCEL,
                open.as_ptr(),
                GTK_RESPONSE_ACCEPT,
                ptr::null_mut(),
            );
            let multiple = payload
                .get("multiple")
                .and_then(|v| v.as_bool())
                .unwrap_or(false);
            (st.gtk_file_chooser_set_select_multiple)(dlg, if multiple { 1 } else { 0 });
            let resp = (st.gtk_dialog_run)(dlg);
            let out = if resp == GTK_RESPONSE_ACCEPT {
                let list = (st.gtk_file_chooser_get_filenames)(dlg);
                let mut paths = Vec::new();
                let mut cur = list;
                while !cur.is_null() {
                    let p = (*cur).data as *mut c_char;
                    if !p.is_null() {
                        paths.push(Val::Str(CStr::from_ptr(p).to_string_lossy().into_owned()));
                        (st.g_free)(p as *mut c_void);
                    }
                    cur = (*cur).next;
                }
                if !list.is_null() {
                    (st.g_slist_free)(list);
                }
                Val::Arr(paths)
            } else {
                Val::Null
            };
            (st.gtk_widget_destroy)(dlg);
            Ok(out)
        }
        "openFolder" => {
            let title = CString::new(
                payload
                    .get("title")
                    .and_then(|v| v.as_str())
                    .unwrap_or("Open Folder"),
            )
            .unwrap();
            let cancel = CString::new("Cancel").unwrap();
            let open = CString::new("Select").unwrap();
            let dlg = (st.gtk_file_chooser_dialog_new)(
                title.as_ptr(),
                st.window as *mut c_void,
                2, // GTK_FILE_CHOOSER_ACTION_SELECT_FOLDER
                cancel.as_ptr(),
                GTK_RESPONSE_CANCEL,
                open.as_ptr(),
                GTK_RESPONSE_ACCEPT,
                ptr::null_mut(),
            );
            let resp = (st.gtk_dialog_run)(dlg);
            let out = if resp == GTK_RESPONSE_ACCEPT {
                let p = (st.gtk_file_chooser_get_filename)(dlg);
                if !p.is_null() {
                    let s = CStr::from_ptr(p).to_string_lossy().into_owned();
                    (st.g_free)(p as *mut c_void);
                    Val::Str(s)
                } else {
                    Val::Null
                }
            } else {
                Val::Null
            };
            (st.gtk_widget_destroy)(dlg);
            Ok(out)
        }
        "saveFile" => {
            let title = CString::new(
                payload
                    .get("title")
                    .and_then(|v| v.as_str())
                    .unwrap_or("Save File"),
            )
            .unwrap();
            let cancel = CString::new("Cancel").unwrap();
            let save = CString::new("Save").unwrap();
            let dlg = (st.gtk_file_chooser_dialog_new)(
                title.as_ptr(),
                st.window as *mut c_void,
                1, // GTK_FILE_CHOOSER_ACTION_SAVE
                cancel.as_ptr(),
                GTK_RESPONSE_CANCEL,
                save.as_ptr(),
                GTK_RESPONSE_ACCEPT,
                ptr::null_mut(),
            );
            if let Some(name) = payload.get("defaultName").and_then(|v| v.as_str()) {
                if let Ok(c) = CString::new(name) {
                    (st.gtk_file_chooser_set_current_name)(dlg, c.as_ptr());
                }
            }
            let resp = (st.gtk_dialog_run)(dlg);
            let out = if resp == GTK_RESPONSE_ACCEPT {
                let p = (st.gtk_file_chooser_get_filename)(dlg);
                if !p.is_null() {
                    let s = CStr::from_ptr(p).to_string_lossy().into_owned();
                    (st.g_free)(p as *mut c_void);
                    Val::Str(s)
                } else {
                    Val::Null
                }
            } else {
                Val::Null
            };
            (st.gtk_widget_destroy)(dlg);
            Ok(out)
        }
        "reveal" => {
            if let Some(path) = payload
                .get("value")
                .or_else(|| payload.get("path"))
                .and_then(|v| v.as_str())
            {
                let target = Path::new(path).parent().unwrap_or(Path::new(path));
                let _ = std::process::Command::new("xdg-open").arg(target).spawn();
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
            let _ = std::process::Command::new("xdg-open").arg(url).spawn();
            Ok(Val::Null)
        }
        "secretGet" => {
            let key = payload.get("key").and_then(|v| v.as_str()).unwrap_or("");
            let out = std::process::Command::new("secret-tool")
                .args(["lookup", "service", &st.config.app_id, "account", key])
                .output()
                .map_err(|e| format!("secret-tool failed: {e}"))?;
            if !out.status.success() {
                return Ok(Val::Null);
            }
            Ok(Val::Str(String::from_utf8_lossy(&out.stdout).into_owned()))
        }
        "secretSet" => {
            use std::io::Write;
            let key = payload.get("key").and_then(|v| v.as_str()).unwrap_or("");
            let value = payload.get("value").and_then(|v| v.as_str()).unwrap_or("");
            let mut child = std::process::Command::new("secret-tool")
                .args([
                    "store",
                    "--label",
                    &format!("{} ({key})", st.config.title),
                    "service",
                    &st.config.app_id,
                    "account",
                    key,
                ])
                .stdin(std::process::Stdio::piped())
                .spawn()
                .map_err(|e| format!("secret-tool failed: {e}"))?;
            if let Some(mut stdin) = child.stdin.take() {
                let _ = stdin.write_all(value.as_bytes());
            }
            let ok = child.wait().map(|s| s.success()).unwrap_or(false);
            Ok(Val::Bool(ok))
        }
        "secretDel" => {
            let key = payload.get("key").and_then(|v| v.as_str()).unwrap_or("");
            let status = std::process::Command::new("secret-tool")
                .args(["clear", "service", &st.config.app_id, "account", key])
                .status()
                .map_err(|e| format!("secret-tool failed: {e}"))?;
            Ok(Val::Bool(status.success()))
        }
        "checkUpdate" => {
            let url = st.config.update_url.as_deref().unwrap_or("");
            let pk = st.config.update_pubkey.as_deref().unwrap_or("");
            match crate::updater::check_update(&st.config.version, url, pk)? {
                Some(m) => Ok(crate::updater::manifest_to_val(&m)),
                None => Ok(Val::Null),
            }
        }
        "installUpdate" => Ok(Val::Bool(crate::updater::install_pending_update()?)),
        _ => Err(format!("unknown desktop command `{cmd}`")),
    }
}
