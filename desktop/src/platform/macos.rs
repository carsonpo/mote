//! macOS native shell backend using AppKit + WebKit (`WKWebView`) via direct Objective-C runtime FFI.
//! Zero external crates; ABI-safe typed `objc_msgSend` casts on both arm64 and x86_64.

use super::{mime_for, Config};
use crate::json::{self, json_str, Val};
use crate::updater;
use std::collections::{BTreeMap, HashMap};
use std::ffi::{c_char, c_void, CStr, CString};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::ptr;
use std::sync::{Mutex, OnceLock};

type Id = *mut c_void;
type Class = *mut c_void;
type Sel = *mut c_void;
type Bool = i8;
const YES: Bool = 1;
const NO: Bool = 0;

#[repr(C)]
#[derive(Copy, Clone)]
struct NSPoint {
    x: f64,
    y: f64,
}

#[repr(C)]
#[derive(Copy, Clone)]
struct NSSize {
    width: f64,
    height: f64,
}

#[repr(C)]
#[derive(Copy, Clone)]
struct NSRect {
    origin: NSPoint,
    size: NSSize,
}

extern "C" {
    fn objc_getClass(name: *const c_char) -> Class;
    fn sel_registerName(name: *const c_char) -> Sel;
    fn objc_allocateClassPair(superclass: Class, name: *const c_char, extra_bytes: usize) -> Class;
    fn objc_registerClassPair(cls: Class);
    fn class_addMethod(cls: Class, name: Sel, imp: *const c_void, types: *const c_char) -> Bool;
    fn class_addProtocol(cls: Class, protocol: *mut c_void) -> Bool;
    fn objc_getProtocol(name: *const c_char) -> *mut c_void;
    fn objc_msgSend();
}

#[inline]
unsafe fn cls(name: &str) -> Class {
    let c = CString::new(name).unwrap();
    objc_getClass(c.as_ptr())
}

#[inline]
unsafe fn sel(name: &str) -> Sel {
    let c = CString::new(name).unwrap();
    sel_registerName(c.as_ptr())
}

// Typed `objc_msgSend` trampolines (required for arm64 ABI correctness).
#[inline]
unsafe fn msg_id_0(obj: Id, s: Sel) -> Id {
    let f: extern "C" fn(Id, Sel) -> Id = std::mem::transmute(objc_msgSend as *const c_void);
    f(obj, s)
}

#[inline]
unsafe fn msg_id_1(obj: Id, s: Sel, a1: Id) -> Id {
    let f: extern "C" fn(Id, Sel, Id) -> Id = std::mem::transmute(objc_msgSend as *const c_void);
    f(obj, s, a1)
}

#[inline]
unsafe fn msg_id_ptr_usize(obj: Id, s: Sel, p: *const u8, n: usize) -> Id {
    let f: extern "C" fn(Id, Sel, *const u8, usize) -> Id =
        std::mem::transmute(objc_msgSend as *const c_void);
    f(obj, s, p, n)
}

#[inline]
unsafe fn msg_id_cstr(obj: Id, s: Sel, p: *const c_char) -> Id {
    let f: extern "C" fn(Id, Sel, *const c_char) -> Id =
        std::mem::transmute(objc_msgSend as *const c_void);
    f(obj, s, p)
}

#[inline]
unsafe fn msg_cstr_0(obj: Id, s: Sel) -> *const c_char {
    let f: extern "C" fn(Id, Sel) -> *const c_char =
        std::mem::transmute(objc_msgSend as *const c_void);
    f(obj, s)
}

#[inline]
unsafe fn msg_void_0(obj: Id, s: Sel) {
    let f: extern "C" fn(Id, Sel) = std::mem::transmute(objc_msgSend as *const c_void);
    f(obj, s);
}

#[inline]
unsafe fn msg_void_1(obj: Id, s: Sel, a1: Id) {
    let f: extern "C" fn(Id, Sel, Id) = std::mem::transmute(objc_msgSend as *const c_void);
    f(obj, s, a1);
}

#[inline]
unsafe fn msg_void_2(obj: Id, s: Sel, a1: Id, a2: Id) {
    let f: extern "C" fn(Id, Sel, Id, Id) = std::mem::transmute(objc_msgSend as *const c_void);
    f(obj, s, a1, a2);
}

#[inline]
unsafe fn msg_void_bool(obj: Id, s: Sel, a1: Bool) {
    let f: extern "C" fn(Id, Sel, Bool) = std::mem::transmute(objc_msgSend as *const c_void);
    f(obj, s, a1);
}

#[inline]
unsafe fn msg_bool_isize(obj: Id, s: Sel, a1: isize) -> Bool {
    let f: extern "C" fn(Id, Sel, isize) -> Bool =
        std::mem::transmute(objc_msgSend as *const c_void);
    f(obj, s, a1)
}

#[inline]
unsafe fn msg_bool_sel(obj: Id, s: Sel, a1: Sel) -> Bool {
    let f: extern "C" fn(Id, Sel, Sel) -> Bool = std::mem::transmute(objc_msgSend as *const c_void);
    f(obj, s, a1)
}

#[inline]
unsafe fn msg_bool_id(obj: Id, s: Sel, a1: Id) -> Bool {
    let f: extern "C" fn(Id, Sel, Id) -> Bool = std::mem::transmute(objc_msgSend as *const c_void);
    f(obj, s, a1)
}

#[inline]
unsafe fn msg_isize_0(obj: Id, s: Sel) -> isize {
    let f: extern "C" fn(Id, Sel) -> isize = std::mem::transmute(objc_msgSend as *const c_void);
    f(obj, s)
}

#[inline]
unsafe fn msg_usize_0(obj: Id, s: Sel) -> usize {
    let f: extern "C" fn(Id, Sel) -> usize = std::mem::transmute(objc_msgSend as *const c_void);
    f(obj, s)
}

#[inline]
unsafe fn msg_id_usize(obj: Id, s: Sel, a1: usize) -> Id {
    let f: extern "C" fn(Id, Sel, usize) -> Id = std::mem::transmute(objc_msgSend as *const c_void);
    f(obj, s, a1)
}

#[inline]
unsafe fn msg_rect_0(obj: Id, s: Sel) -> NSRect {
    #[cfg(target_arch = "aarch64")]
    {
        let f: extern "C" fn(Id, Sel) -> NSRect = std::mem::transmute(objc_msgSend as *const c_void);
        f(obj, s)
    }
    #[cfg(target_arch = "x86_64")]
    {
        extern "C" {
            fn objc_msgSend_stret();
        }
        let f: extern "C" fn(*mut NSRect, Id, Sel) =
            std::mem::transmute(objc_msgSend_stret as *const c_void);
        let mut out = NSRect {
            origin: NSPoint { x: 0.0, y: 0.0 },
            size: NSSize {
                width: 0.0,
                height: 0.0,
            },
        };
        f(&mut out, obj, s);
        out
    }
}

#[inline]
unsafe fn msg_void_rect(obj: Id, s: Sel, r: NSRect) {
    let f: extern "C" fn(Id, Sel, NSRect) = std::mem::transmute(objc_msgSend as *const c_void);
    f(obj, s, r);
}

#[inline]
unsafe fn ns_string(s: &str) -> Id {
    let c = CString::new(s).unwrap_or_else(|_| CString::new("").unwrap());
    msg_id_cstr(cls("NSString"), sel("stringWithUTF8String:"), c.as_ptr())
}

#[inline]
unsafe fn from_ns_string(ns: Id) -> String {
    if ns.is_null() {
        return String::new();
    }
    let ptr = msg_cstr_0(ns, sel("UTF8String"));
    if ptr.is_null() {
        return String::new();
    }
    CStr::from_ptr(ptr).to_string_lossy().into_owned()
}

struct ShellState {
    config: Config,
    window_ptr: usize,
    webview_ptr: usize,
    wk_cfg_ptr: usize,
    nav_delegate_ptr: usize,
    app_delegate_ptr: usize,
    embed_wk_cfg_ptr: usize,
    embed_nav_delegate_ptr: usize,
    embed_ui_delegate_ptr: usize,
}

static STATE: OnceLock<ShellState> = OnceLock::new();
static TRAY_ITEM: Mutex<usize> = Mutex::new(0);
static CONTEXT_PICKED: Mutex<Option<String>> = Mutex::new(None);
static HOTKEYS: OnceLock<Mutex<HotkeyRegistry>> = OnceLock::new();
static EMBED_VIEWS: OnceLock<Mutex<HashMap<String, usize>>> = OnceLock::new();
static EMBED_IDS: OnceLock<Mutex<HashMap<usize, String>>> = OnceLock::new();
static POPUP_WINDOWS: OnceLock<Mutex<HashMap<usize, usize>>> = OnceLock::new();

#[derive(Default)]
struct HotkeyRegistry {
    installed: bool,
    next_num: u32,
    by_name: HashMap<String, (u32, usize)>,
    by_num: HashMap<u32, String>,
}

#[repr(C)]
#[derive(Copy, Clone)]
struct EventTypeSpec {
    event_class: u32,
    event_kind: u32,
}

#[repr(C)]
#[derive(Copy, Clone)]
struct EventHotKeyID {
    signature: u32,
    id: u32,
}

extern "C" {
    fn GetApplicationEventTarget() -> *mut c_void;
    fn InstallEventHandler(
        target: *mut c_void,
        handler: extern "C" fn(*mut c_void, *mut c_void, *mut c_void) -> i32,
        num_types: u32,
        list: *const EventTypeSpec,
        user_data: *mut c_void,
        out_ref: *mut *mut c_void,
    ) -> i32;
    fn RegisterEventHotKey(
        key_code: u32,
        modifiers: u32,
        hotkey_id: EventHotKeyID,
        target: *mut c_void,
        options: u32,
        out_ref: *mut *mut c_void,
    ) -> i32;
    fn UnregisterEventHotKey(hotkey_ref: *mut c_void) -> i32;
    fn GetEventParameter(
        event: *mut c_void,
        name: u32,
        desired_type: u32,
        actual_type: *mut u32,
        buffer_size: usize,
        actual_size: *mut usize,
        data: *mut c_void,
    ) -> i32;
}

pub fn run(config: Config) -> Result<(), String> {
    unsafe {
        let pool = msg_id_0(
            msg_id_0(cls("NSAutoreleasePool"), sel("alloc")),
            sel("init"),
        );

        let app = msg_id_0(cls("NSApplication"), sel("sharedApplication"));
        // NSApplicationActivationPolicyRegular = 0
        msg_bool_isize(app, sel("setActivationPolicy:"), 0);

        setup_menu_bar(app, &config.title);

        let app_delegate_cls = register_app_delegate();
        let app_delegate = msg_id_0(msg_id_0(app_delegate_cls, sel("alloc")), sel("init"));
        msg_void_1(app, sel("setDelegate:"), app_delegate);

        // Configure WKWebView: custom scheme `mote://`, bootstrap user script, message handler `moteShell`.
        let wk_cfg = msg_id_0(
            msg_id_0(cls("WKWebViewConfiguration"), sel("alloc")),
            sel("init"),
        );
        let ucc = msg_id_0(wk_cfg, sel("userContentController"));

        if config.web_dir.is_some() {
            let scheme_cls = register_scheme_handler();
            let scheme_handler = msg_id_0(msg_id_0(scheme_cls, sel("alloc")), sel("init"));
            let set_handler: extern "C" fn(Id, Sel, Id, Id) =
                std::mem::transmute(objc_msgSend as *const c_void);
            set_handler(
                wk_cfg,
                sel("setURLSchemeHandler:forURLScheme:"),
                scheme_handler,
                ns_string("mote"),
            );
        }

        let msg_cls = register_message_handler();
        let msg_handler = msg_id_0(msg_id_0(msg_cls, sel("alloc")), sel("init"));
        let add_handler: extern "C" fn(Id, Sel, Id, Id) =
            std::mem::transmute(objc_msgSend as *const c_void);
        add_handler(
            ucc,
            sel("addScriptMessageHandler:name:"),
            msg_handler,
            ns_string("moteShell"),
        );

        // Inject non-enumerable, frozen `globalThis.__moteDesktop` (and optional `__moteRemote`) at document start.
        let bootstrap_js = build_bootstrap_script(&config);
        let init_script: extern "C" fn(Id, Sel, Id, isize, Bool) -> Id =
            std::mem::transmute(objc_msgSend as *const c_void);
        let user_script = init_script(
            msg_id_0(cls("WKUserScript"), sel("alloc")),
            sel("initWithSource:injectionTime:forMainFrameOnly:"),
            ns_string(&bootstrap_js),
            0, // WKUserScriptInjectionTimeAtDocumentStart
            YES,
        );
        msg_void_1(ucc, sel("addUserScript:"), user_script);

        if config.inspector {
            let prefs = msg_id_0(wk_cfg, sel("preferences"));
            let num_yes: extern "C" fn(Id, Sel, Bool) -> Id =
                std::mem::transmute(objc_msgSend as *const c_void);
            let yes_obj = num_yes(cls("NSNumber"), sel("numberWithBool:"), YES);
            msg_void_2(
                prefs,
                sel("setValue:forKey:"),
                yes_obj,
                ns_string("developerExtrasEnabled"),
            );
        }

        let nav_cls = register_nav_delegate();
        let nav_delegate = msg_id_0(msg_id_0(nav_cls, sel("alloc")), sel("init"));

        // Separate clean WKWebViewConfiguration for embedded/remote web apps (no `moteShell` or desktop token).
        let embed_wk_cfg = msg_id_0(
            msg_id_0(cls("WKWebViewConfiguration"), sel("alloc")),
            sel("init"),
        );
        let embed_store = msg_id_0(cls("WKWebsiteDataStore"), sel("defaultDataStore"));
        msg_void_1(embed_wk_cfg, sel("setWebsiteDataStore:"), embed_store);
        let embed_prefs = msg_id_0(embed_wk_cfg, sel("preferences"));
        msg_void_bool(embed_prefs, sel("setJavaScriptCanOpenWindowsAutomatically:"), YES);
        if config.inspector {
            let num_yes: extern "C" fn(Id, Sel, Bool) -> Id =
                std::mem::transmute(objc_msgSend as *const c_void);
            let yes_obj = num_yes(cls("NSNumber"), sel("numberWithBool:"), YES);
            msg_void_2(
                embed_prefs,
                sel("setValue:forKey:"),
                yes_obj,
                ns_string("developerExtrasEnabled"),
            );
        }
        let embed_nav_cls = register_embed_nav_delegate();
        let embed_nav_delegate = msg_id_0(msg_id_0(embed_nav_cls, sel("alloc")), sel("init"));
        let embed_ui_cls = register_embed_ui_delegate();
        let embed_ui_delegate = msg_id_0(msg_id_0(embed_ui_cls, sel("alloc")), sel("init"));

        let (window, webview) = create_window(
            &config,
            &config.title,
            config.width,
            config.height,
            wk_cfg,
            nav_delegate,
            config.smoke_ms.is_none() && !config.app_id.is_empty(),
        );
        msg_void_1(webview, sel("setUIDelegate:"), embed_ui_delegate);

        let _ = STATE.set(ShellState {
            config: config.clone(),
            window_ptr: window as usize,
            webview_ptr: webview as usize,
            wk_cfg_ptr: wk_cfg as usize,
            nav_delegate_ptr: nav_delegate as usize,
            app_delegate_ptr: app_delegate as usize,
            embed_wk_cfg_ptr: embed_wk_cfg as usize,
            embed_nav_delegate_ptr: embed_nav_delegate as usize,
            embed_ui_delegate_ptr: embed_ui_delegate as usize,
        });

        // Navigate to dev URL or `mote://app/`.
        let start_url = config.dev_url.as_deref().unwrap_or("mote://app/");
        let ns_url = msg_id_1(cls("NSURL"), sel("URLWithString:"), ns_string(start_url));
        let req = msg_id_1(cls("NSURLRequest"), sel("requestWithURL:"), ns_url);
        let _ = msg_id_1(webview, sel("loadRequest:"), req);

        if config.smoke_ms.is_none() {
            msg_void_1(window, sel("makeKeyAndOrderFront:"), ptr::null_mut());
            msg_void_bool(app, sel("activateIgnoringOtherApps:"), YES);
        } else {
            // In automated smoke-test mode, keep window ordered back so tests stay unobtrusive,
            // and fail cleanly if the timeout elapses before the page signals `smokeDone`.
            let ms = config.smoke_ms.unwrap_or(15_000);
            std::thread::spawn(move || {
                std::thread::sleep(std::time::Duration::from_millis(ms));
                eprintln!("mote-desktop: smoke test timed out after {ms}ms");
                std::process::exit(124);
            });
        }

        msg_void_0(app, sel("run"));
        msg_void_0(pool, sel("drain"));
    }
    Ok(())
}

fn build_bootstrap_script(config: &Config) -> String {
    let mut js = String::new();
    let url = config.host_url.as_deref().unwrap_or("");
    let tok = config.host_token.as_deref().unwrap_or("");
    js.push_str(&format!(
        "Object.defineProperty(globalThis,\"__moteDesktop\",{{value:Object.freeze({{url:{},token:{},platform:\"macos\"}}),enumerable:false,writable:false,configurable:false}});",
        json_str(url),
        json_str(tok)
    ));
    if let Some(remote) = &config.remote_url {
        js.push_str(&format!(
            "Object.defineProperty(globalThis,\"__moteRemote\",{{value:{},enumerable:false,writable:false,configurable:false}});",
            json_str(remote)
        ));
    }
    // Native frameless drag-region + transparent vibrancy base styles + sleek translucent overlay scrollbars.
    js.push_str(
        r#"(()=>{
const post=cmd=>window.webkit?.messageHandlers?.moteShell?.postMessage(JSON.stringify({id:0,cmd}));
const interactive="button,a,input,textarea,select,option,[contenteditable],[role='button'],[data-no-drag]";
addEventListener("mousedown",e=>{
  if(e.button!==0)return;
  const t=e.target;
  if(!(t instanceof Element))return;
  if(t.closest(interactive))return;
  if(t.closest("[data-mote-drag],.mote-drag")||e.clientY<52)post("windowDrag");
},true);
addEventListener("dblclick",e=>{
  const t=e.target;
  if(!(t instanceof Element))return;
  if(t.closest(interactive))return;
  if(t.closest("[data-mote-drag],.mote-drag")||e.clientY<52)post("windowZoom");
},true);
const style=document.createElement("style");
style.textContent="html,body{background:transparent!important;margin:0;padding:0;overscroll-behavior:none;}button{-webkit-appearance:none;appearance:none;}*{scrollbar-width:thin;scrollbar-color:rgba(128,128,140,0.32) transparent;}::-webkit-scrollbar{width:7px;height:7px;}::-webkit-scrollbar-track{background:transparent;}::-webkit-scrollbar-thumb{background:rgba(128,128,140,0.32);border-radius:999px;}::-webkit-scrollbar-thumb:hover{background:rgba(128,128,140,0.52);}";
(document.head||document.documentElement).appendChild(style);
})();"#,
    );
    js
}

unsafe fn setup_menu_bar(app: Id, title: &str) {
    let menubar = msg_id_0(msg_id_0(cls("NSMenu"), sel("alloc")), sel("init"));

    // Application menu
    let app_menu_item = msg_id_0(msg_id_0(cls("NSMenuItem"), sel("alloc")), sel("init"));
    let app_menu = msg_id_0(msg_id_0(cls("NSMenu"), sel("alloc")), sel("init"));
    add_menu_item(
        app_menu,
        &format!("About {title}"),
        sel("orderFrontStandardAboutPanel:"),
        "",
    );
    add_separator(app_menu);
    add_menu_item(app_menu, &format!("Hide {title}"), sel("hide:"), "h");
    let hide_others = add_menu_item(app_menu, "Hide Others", sel("hideOtherApplications:"), "h");
    // NSEventModifierFlagOption (1 << 19) | NSEventModifierFlagCommand (1 << 20)
    let set_mask: extern "C" fn(Id, Sel, usize) =
        std::mem::transmute(objc_msgSend as *const c_void);
    set_mask(
        hide_others,
        sel("setKeyEquivalentModifierMask:"),
        (1 << 19) | (1 << 20),
    );
    add_menu_item(app_menu, "Show All", sel("unhideAllApplications:"), "");
    add_separator(app_menu);
    add_menu_item(app_menu, &format!("Quit {title}"), sel("terminate:"), "q");
    msg_void_1(app_menu_item, sel("setSubmenu:"), app_menu);
    msg_void_1(menubar, sel("addItem:"), app_menu_item);

    // Edit menu (Cmd+Z/X/C/V/A so standard editing shortcuts work inside WKWebView)
    let edit_menu_item = msg_id_0(msg_id_0(cls("NSMenuItem"), sel("alloc")), sel("init"));
    let edit_menu = msg_id_1(
        msg_id_0(cls("NSMenu"), sel("alloc")),
        sel("initWithTitle:"),
        ns_string("Edit"),
    );
    add_menu_item(edit_menu, "Undo", sel("undo:"), "z");
    add_menu_item(edit_menu, "Redo", sel("redo:"), "Z");
    add_separator(edit_menu);
    add_menu_item(edit_menu, "Cut", sel("cut:"), "x");
    add_menu_item(edit_menu, "Copy", sel("copy:"), "c");
    add_menu_item(edit_menu, "Paste", sel("paste:"), "v");
    add_menu_item(edit_menu, "Select All", sel("selectAll:"), "a");
    msg_void_1(edit_menu_item, sel("setSubmenu:"), edit_menu);
    msg_void_1(menubar, sel("addItem:"), edit_menu_item);

    // View menu (Reload Cmd+R, Full Screen Ctrl+Cmd+F)
    let view_menu_item = msg_id_0(msg_id_0(cls("NSMenuItem"), sel("alloc")), sel("init"));
    let view_menu = msg_id_1(
        msg_id_0(cls("NSMenu"), sel("alloc")),
        sel("initWithTitle:"),
        ns_string("View"),
    );
    add_menu_item(view_menu, "Reload", sel("moteReload:"), "r");
    add_separator(view_menu);
    let fs = add_menu_item(
        view_menu,
        "Enter Full Screen",
        sel("toggleFullScreen:"),
        "f",
    );
    // NSEventModifierFlagControl (1 << 18) | NSEventModifierFlagCommand (1 << 20)
    set_mask(
        fs,
        sel("setKeyEquivalentModifierMask:"),
        (1 << 18) | (1 << 20),
    );
    msg_void_1(view_menu_item, sel("setSubmenu:"), view_menu);
    msg_void_1(menubar, sel("addItem:"), view_menu_item);

    // Window menu (Minimize Cmd+M, Zoom, Close Cmd+W)
    let win_menu_item = msg_id_0(msg_id_0(cls("NSMenuItem"), sel("alloc")), sel("init"));
    let win_menu = msg_id_1(
        msg_id_0(cls("NSMenu"), sel("alloc")),
        sel("initWithTitle:"),
        ns_string("Window"),
    );
    add_menu_item(win_menu, "Minimize", sel("performMiniaturize:"), "m");
    add_menu_item(win_menu, "Zoom", sel("performZoom:"), "");
    add_separator(win_menu);
    add_menu_item(win_menu, "Close", sel("performClose:"), "w");
    msg_void_1(win_menu_item, sel("setSubmenu:"), win_menu);
    msg_void_1(menubar, sel("addItem:"), win_menu_item);
    msg_void_1(app, sel("setWindowsMenu:"), win_menu);

    msg_void_1(app, sel("setMainMenu:"), menubar);
}

unsafe fn add_separator(menu: Id) {
    let sep = msg_id_0(cls("NSMenuItem"), sel("separatorItem"));
    msg_void_1(menu, sel("addItem:"), sep);
}

unsafe fn add_menu_item(menu: Id, title: &str, action: Sel, key: &str) -> Id {
    let init_item: extern "C" fn(Id, Sel, Id, Sel, Id) -> Id =
        std::mem::transmute(objc_msgSend as *const c_void);
    let item = init_item(
        msg_id_0(cls("NSMenuItem"), sel("alloc")),
        sel("initWithTitle:action:keyEquivalent:"),
        ns_string(title),
        action,
        ns_string(key),
    );
    msg_void_1(menu, sel("addItem:"), item);
    item
}

// --- NSApplicationDelegate ---

extern "C" fn app_should_terminate_after_last_window_closed(
    _this: Id,
    _cmd: Sel,
    _sender: Id,
) -> Bool {
    YES
}

extern "C" fn app_will_terminate(_this: Id, _cmd: Sel, _note: Id) {
    crate::host::shutdown_active();
}

extern "C" fn app_reload(_this: Id, _cmd: Sel, _sender: Id) {
    unsafe {
        if let Some(state) = STATE.get() {
            let _ = msg_id_0(state.webview_ptr as Id, sel("reload"));
        }
    }
}

extern "C" fn app_open_urls(_this: Id, _cmd: Sel, _app: Id, urls: Id) {
    unsafe {
        let count = msg_usize_0(urls, sel("count"));
        for i in 0..count {
            let u = msg_id_usize(urls, sel("objectAtIndex:"), i);
            let s = from_ns_string(msg_id_0(u, sel("absoluteString")));
            if !s.is_empty() {
                emit_shell_event(
                    "deepLink",
                    &Val::Obj(BTreeMap::from([("url".into(), Val::Str(s))])),
                );
            }
        }
    }
}

extern "C" fn app_tray_pick(_this: Id, _cmd: Sel, sender: Id) {
    unsafe {
        let rep = msg_id_0(sender, sel("representedObject"));
        if !rep.is_null() {
            let id = from_ns_string(rep);
            emit_shell_event(
                "tray",
                &Val::Obj(BTreeMap::from([("id".into(), Val::Str(id))])),
            );
        }
    }
}

extern "C" fn app_ctx_pick(_this: Id, _cmd: Sel, sender: Id) {
    unsafe {
        let rep = msg_id_0(sender, sel("representedObject"));
        if !rep.is_null() {
            let id = from_ns_string(rep);
            if let Ok(mut g) = CONTEXT_PICKED.lock() {
                *g = Some(id);
            }
        }
    }
}

unsafe fn register_app_delegate() -> Class {
    let name = CString::new("MoteAppDelegate").unwrap();
    let existing = objc_getClass(name.as_ptr());
    if !existing.is_null() {
        return existing;
    }
    let c = objc_allocateClassPair(cls("NSObject"), name.as_ptr(), 0);
    let enc = CString::new("c@:@").unwrap();
    class_addMethod(
        c,
        sel("applicationShouldTerminateAfterLastWindowClosed:"),
        app_should_terminate_after_last_window_closed as *const c_void,
        enc.as_ptr(),
    );
    let enc_void = CString::new("v@:@").unwrap();
    let enc_void2 = CString::new("v@:@@").unwrap();
    class_addMethod(
        c,
        sel("applicationWillTerminate:"),
        app_will_terminate as *const c_void,
        enc_void.as_ptr(),
    );
    class_addMethod(
        c,
        sel("application:openURLs:"),
        app_open_urls as *const c_void,
        enc_void2.as_ptr(),
    );
    class_addMethod(
        c,
        sel("moteReload:"),
        app_reload as *const c_void,
        enc_void.as_ptr(),
    );
    class_addMethod(
        c,
        sel("moteTrayPick:"),
        app_tray_pick as *const c_void,
        enc_void.as_ptr(),
    );
    class_addMethod(
        c,
        sel("moteCtxPick:"),
        app_ctx_pick as *const c_void,
        enc_void.as_ptr(),
    );
    objc_registerClassPair(c);
    c
}

// --- Native Window + Vibrancy + File-Drop Container ---

extern "C" fn drop_dragging_entered(_this: Id, _cmd: Sel, _sender: Id) -> usize {
    1 // NSDragOperationCopy
}

extern "C" fn drop_perform_drag(_this: Id, _cmd: Sel, sender: Id) -> Bool {
    unsafe {
        let pb = msg_id_0(sender, sel("draggingPasteboard"));
        let urls = msg_id_2_class(
            pb,
            sel("readObjectsForClasses:options:"),
            msg_id_1(cls("NSArray"), sel("arrayWithObject:"), cls("NSURL")),
            ptr::null_mut(),
        );
        if urls.is_null() {
            return NO;
        }
        let count = msg_usize_0(urls, sel("count"));
        let mut paths = Vec::new();
        for i in 0..count {
            let u = msg_id_usize(urls, sel("objectAtIndex:"), i);
            if msg_bool_0(u, sel("isFileURL")) == YES {
                let p = from_ns_string(msg_id_0(u, sel("path")));
                if !p.is_empty() {
                    paths.push(Val::Str(p));
                }
            }
        }
        if !paths.is_empty() {
            emit_shell_event(
                "drop",
                &Val::Obj(BTreeMap::from([("paths".into(), Val::Arr(paths))])),
            );
            return YES;
        }
        NO
    }
}

#[inline]
unsafe fn msg_bool_0(obj: Id, s: Sel) -> Bool {
    let f: extern "C" fn(Id, Sel) -> Bool = std::mem::transmute(objc_msgSend as *const c_void);
    f(obj, s)
}

#[inline]
unsafe fn msg_id_2_class(obj: Id, s: Sel, a1: Id, a2: Id) -> Id {
    let f: extern "C" fn(Id, Sel, Id, Id) -> Id =
        std::mem::transmute(objc_msgSend as *const c_void);
    f(obj, s, a1, a2)
}

unsafe fn register_drop_vfx_class() -> Class {
    let name = CString::new("MoteVibrancyView").unwrap();
    let existing = objc_getClass(name.as_ptr());
    if !existing.is_null() {
        return existing;
    }
    let c = objc_allocateClassPair(cls("NSVisualEffectView"), name.as_ptr(), 0);
    let enc_u = CString::new("Q@:@").unwrap();
    let enc_b = CString::new("c@:@").unwrap();
    class_addMethod(
        c,
        sel("draggingEntered:"),
        drop_dragging_entered as *const c_void,
        enc_u.as_ptr(),
    );
    class_addMethod(
        c,
        sel("performDragOperation:"),
        drop_perform_drag as *const c_void,
        enc_b.as_ptr(),
    );
    objc_registerClassPair(c);
    c
}

unsafe fn create_window(
    config: &Config,
    title: &str,
    width: f64,
    height: f64,
    wk_cfg: Id,
    nav_delegate: Id,
    autosave: bool,
) -> (Id, Id) {
    let rect = NSRect {
        origin: NSPoint { x: 0.0, y: 0.0 },
        size: NSSize { width, height },
    };
    let init_win: extern "C" fn(Id, Sel, NSRect, usize, usize, Bool) -> Id =
        std::mem::transmute(objc_msgSend as *const c_void);
    let unified = config.titlebar != "standard";
    let style_mask: usize = if unified {
        1 | 2 | 4 | 8 | (1 << 15)
    } else {
        1 | 2 | 4 | 8
    };
    let window = init_win(
        msg_id_0(cls("NSWindow"), sel("alloc")),
        sel("initWithContentRect:styleMask:backing:defer:"),
        rect,
        style_mask,
        2,
        NO,
    );
    msg_void_1(window, sel("setTitle:"), ns_string(title));
    let set_isize: extern "C" fn(Id, Sel, isize) =
        std::mem::transmute(objc_msgSend as *const c_void);
    let set_usize: extern "C" fn(Id, Sel, usize) =
        std::mem::transmute(objc_msgSend as *const c_void);

    if unified {
        msg_void_bool(window, sel("setTitlebarAppearsTransparent:"), YES);
        set_isize(window, sel("setTitleVisibility:"), 1);
        let toolbar = msg_id_1(
            msg_id_0(cls("NSToolbar"), sel("alloc")),
            sel("initWithIdentifier:"),
            ns_string("MoteUnifiedToolbar"),
        );
        msg_void_bool(toolbar, sel("setShowsBaselineSeparator:"), NO);
        msg_void_1(window, sel("setToolbar:"), toolbar);
        if msg_bool_sel(window, sel("respondsToSelector:"), sel("setToolbarStyle:")) == YES {
            set_isize(window, sel("setToolbarStyle:"), 3);
        }
    }

    let use_vibrancy = config.vibrancy != "none";
    if use_vibrancy {
        msg_void_bool(window, sel("setOpaque:"), NO);
        msg_void_bool(window, sel("setHasShadow:"), YES);
        let clear_bg = msg_id_0(cls("NSColor"), sel("clearColor"));
        msg_void_1(window, sel("setBackgroundColor:"), clear_bg);
    } else {
        let bg = msg_id_0(cls("NSColor"), sel("windowBackgroundColor"));
        msg_void_1(window, sel("setBackgroundColor:"), bg);
    }

    let set_min: extern "C" fn(Id, Sel, NSSize) =
        std::mem::transmute(objc_msgSend as *const c_void);
    set_min(
        window,
        sel("setMinSize:"),
        NSSize {
            width: config.min_width.max(320.0),
            height: config.min_height.max(240.0),
        },
    );
    set_usize(window, sel("setCollectionBehavior:"), 1 << 7);
    msg_void_0(window, sel("center"));
    if autosave {
        let save_name = format!("mote.window.{}", config.app_id);
        let set_save: extern "C" fn(Id, Sel, Id) -> Bool =
            std::mem::transmute(objc_msgSend as *const c_void);
        let _ = set_save(window, sel("setFrameAutosaveName:"), ns_string(&save_name));
    }

    let init_wv: extern "C" fn(Id, Sel, NSRect, Id) -> Id =
        std::mem::transmute(objc_msgSend as *const c_void);
    let webview = init_wv(
        msg_id_0(cls("WKWebView"), sel("alloc")),
        sel("initWithFrame:configuration:"),
        rect,
        wk_cfg,
    );
    if use_vibrancy {
        let num_bool: extern "C" fn(Id, Sel, Bool) -> Id =
            std::mem::transmute(objc_msgSend as *const c_void);
        let no_obj = num_bool(cls("NSNumber"), sel("numberWithBool:"), NO);
        msg_void_2(
            webview,
            sel("setValue:forKey:"),
            no_obj,
            ns_string("drawsBackground"),
        );
    }
    set_usize(webview, sel("setAutoresizingMask:"), 18);
    if config.inspector
        && msg_bool_sel(webview, sel("respondsToSelector:"), sel("setInspectable:")) == YES
    {
        msg_void_bool(webview, sel("setInspectable:"), YES);
    }
    msg_void_1(webview, sel("setNavigationDelegate:"), nav_delegate);

    if use_vibrancy {
        let vfx_cls = register_drop_vfx_class();
        let init_vfx: extern "C" fn(Id, Sel, NSRect) -> Id =
            std::mem::transmute(objc_msgSend as *const c_void);
        let vfx = init_vfx(msg_id_0(vfx_cls, sel("alloc")), sel("initWithFrame:"), rect);
        let material: isize = match config.vibrancy.as_str() {
            "hud" => 13,
            "sidebar" => 7,
            _ => 21, // NSVisualEffectMaterialUnderWindowBackground
        };
        set_isize(vfx, sel("setMaterial:"), material);
        set_isize(vfx, sel("setBlendingMode:"), 0);
        set_isize(vfx, sel("setState:"), 1);
        set_usize(vfx, sel("setAutoresizingMask:"), 18);
        let drag_types = msg_id_1(
            cls("NSArray"),
            sel("arrayWithObject:"),
            ns_string("public.file-url"),
        );
        msg_void_1(vfx, sel("registerForDraggedTypes:"), drag_types);
        msg_void_1(vfx, sel("addSubview:"), webview);
        msg_void_1(window, sel("setContentView:"), vfx);
    } else {
        msg_void_1(window, sel("setContentView:"), webview);
    }

    (window, webview)
}

unsafe fn emit_shell_event(event: &str, data: &Val) {
    let Some(state) = STATE.get() else { return };
    let js = format!(
        "window.__moteShellEvent&&window.__moteShellEvent({},{})",
        json_str(event),
        data.to_json()
    );
    let eval: extern "C" fn(Id, Sel, Id, Id) = std::mem::transmute(objc_msgSend as *const c_void);
    eval(
        state.webview_ptr as Id,
        sel("evaluateJavaScript:completionHandler:"),
        ns_string(&js),
        ptr::null_mut(),
    );
}

// --- WKURLSchemeHandler (`mote://app/...`) ---

extern "C" fn scheme_start_task(_this: Id, _cmd: Sel, _webview: Id, task: Id) {
    unsafe {
        let Some(state) = STATE.get() else { return };
        let Some(web_dir) = state.config.web_dir.as_ref() else {
            return;
        };

        let req = msg_id_0(task, sel("request"));
        let url = msg_id_0(req, sel("URL"));
        let path_ns = msg_id_0(url, sel("path"));
        let raw_path = from_ns_string(path_ns);

        let (status, mime, bytes) = resolve_web_asset(web_dir, &raw_path);

        let headers = msg_id_0(cls("NSMutableDictionary"), sel("dictionary"));
        msg_void_2(
            headers,
            sel("setObject:forKey:"),
            ns_string(mime),
            ns_string("Content-Type"),
        );
        msg_void_2(
            headers,
            sel("setObject:forKey:"),
            ns_string(&bytes.len().to_string()),
            ns_string("Content-Length"),
        );
        msg_void_2(
            headers,
            sel("setObject:forKey:"),
            ns_string("no-store"),
            ns_string("Cache-Control"),
        );

        let init_resp: extern "C" fn(Id, Sel, Id, isize, Id, Id) -> Id =
            std::mem::transmute(objc_msgSend as *const c_void);
        let resp = init_resp(
            msg_id_0(cls("NSHTTPURLResponse"), sel("alloc")),
            sel("initWithURL:statusCode:HTTPVersion:headerFields:"),
            url,
            status,
            ns_string("HTTP/1.1"),
            headers,
        );
        let data = msg_id_ptr_usize(
            cls("NSData"),
            sel("dataWithBytes:length:"),
            bytes.as_ptr(),
            bytes.len(),
        );
        msg_void_1(task, sel("didReceiveResponse:"), resp);
        msg_void_1(task, sel("didReceiveData:"), data);
        msg_void_0(task, sel("didFinish"));
    }
}

extern "C" fn scheme_stop_task(_this: Id, _cmd: Sel, _webview: Id, _task: Id) {}

fn resolve_web_asset(web_dir: &Path, raw_path: &str) -> (isize, &'static str, Vec<u8>) {
    let trimmed = raw_path.trim_start_matches('/');
    // Reject path traversal cleanly.
    if trimmed.split('/').any(|seg| seg == "..") {
        return (403, "text/plain; charset=utf-8", b"forbidden".to_vec());
    }
    let rel = if trimmed.is_empty() {
        "index.html"
    } else {
        trimmed
    };
    let candidate = web_dir.join(rel);
    if candidate.is_file() {
        if let Ok(bytes) = std::fs::read(&candidate) {
            return (200, mime_for(rel), bytes);
        }
    }
    // SPA path routing fallback: extensionless routes serve `index.html`.
    let last = rel.rsplit('/').next().unwrap_or("");
    if !last.contains('.') {
        let index = web_dir.join("index.html");
        if let Ok(bytes) = std::fs::read(&index) {
            return (200, "text/html; charset=utf-8", bytes);
        }
    }
    (404, "text/plain; charset=utf-8", b"not found".to_vec())
}

unsafe fn register_scheme_handler() -> Class {
    let name = CString::new("MoteSchemeHandler").unwrap();
    let existing = objc_getClass(name.as_ptr());
    if !existing.is_null() {
        return existing;
    }
    let c = objc_allocateClassPair(cls("NSObject"), name.as_ptr(), 0);
    let proto = objc_getProtocol(CString::new("WKURLSchemeHandler").unwrap().as_ptr());
    if !proto.is_null() {
        class_addProtocol(c, proto);
    }
    let enc = CString::new("v@:@@").unwrap();
    class_addMethod(
        c,
        sel("webView:startURLSchemeTask:"),
        scheme_start_task as *const c_void,
        enc.as_ptr(),
    );
    class_addMethod(
        c,
        sel("webView:stopURLSchemeTask:"),
        scheme_stop_task as *const c_void,
        enc.as_ptr(),
    );
    objc_registerClassPair(c);
    c
}

// --- WKScriptMessageHandler (`moteShell`) ---

extern "C" fn message_received(_this: Id, _cmd: Sel, _ucc: Id, message: Id) {
    unsafe {
        let Some(state) = STATE.get() else { return };
        let body = msg_id_0(message, sel("body"));
        if body.is_null() {
            return;
        }
        let raw = if msg_bool_id(body, sel("isKindOfClass:"), cls("NSString")) == YES {
            from_ns_string(body)
        } else {
            return;
        };
        let Ok(val) = json::parse(&raw) else { return };
        let id = val.get("id").and_then(|v| v.as_f64()).unwrap_or(0.0) as u64;
        let cmd = val.get("cmd").and_then(|v| v.as_str()).unwrap_or("");
        let payload = val.get("payload").cloned().unwrap_or(Val::Null);

        let reply = handle_shell_command(state, cmd, &payload);
        if id != 0 {
            send_shell_reply(state.webview_ptr as Id, id, reply);
        }
    }
}

unsafe fn send_shell_reply(webview: Id, id: u64, reply: Result<Val, String>) {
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
    let eval: extern "C" fn(Id, Sel, Id, Id) = std::mem::transmute(objc_msgSend as *const c_void);
    eval(
        webview,
        sel("evaluateJavaScript:completionHandler:"),
        ns_string(&js),
        ptr::null_mut(),
    );
}

unsafe fn handle_shell_command(
    state: &ShellState,
    cmd: &str,
    payload: &Val,
) -> Result<Val, String> {
    match cmd {
        "windowDrag" => {
            let app = msg_id_0(cls("NSApplication"), sel("sharedApplication"));
            let ev = msg_id_0(app, sel("currentEvent"));
            if !ev.is_null() {
                msg_void_1(
                    state.window_ptr as Id,
                    sel("performWindowDragWithEvent:"),
                    ev,
                );
            }
            Ok(Val::Null)
        }
        "windowZoom" => {
            msg_void_1(state.window_ptr as Id, sel("performZoom:"), ptr::null_mut());
            Ok(Val::Null)
        }
        "setTitle" => {
            if let Some(title) = payload
                .get("value")
                .or_else(|| payload.get("title"))
                .and_then(|v| v.as_str())
            {
                msg_void_1(state.window_ptr as Id, sel("setTitle:"), ns_string(title));
            }
            Ok(Val::Null)
        }
        "setBadge" => {
            let text = payload
                .get("value")
                .or_else(|| payload.get("text"))
                .and_then(|v| v.as_str())
                .unwrap_or("");
            let app = msg_id_0(cls("NSApplication"), sel("sharedApplication"));
            let dock = msg_id_0(app, sel("dockTile"));
            msg_void_1(dock, sel("setBadgeLabel:"), ns_string(text));
            Ok(Val::Null)
        }
        "openFile" => {
            let panel = msg_id_0(cls("NSOpenPanel"), sel("openPanel"));
            msg_void_bool(panel, sel("setCanChooseFiles:"), YES);
            msg_void_bool(panel, sel("setCanChooseDirectories:"), NO);
            let multiple = payload
                .get("multiple")
                .and_then(|v| v.as_bool())
                .unwrap_or(false);
            msg_void_bool(
                panel,
                sel("setAllowsMultipleSelection:"),
                if multiple { YES } else { NO },
            );
            if let Some(title) = payload.get("title").and_then(|v| v.as_str()) {
                msg_void_1(panel, sel("setMessage:"), ns_string(title));
            }
            if let Some(dir) = payload.get("dir").and_then(|v| v.as_str()) {
                let url = msg_id_1(cls("NSURL"), sel("fileURLWithPath:"), ns_string(dir));
                msg_void_1(panel, sel("setDirectoryURL:"), url);
            }
            // NSModalResponseOK == 1
            if msg_isize_0(panel, sel("runModal")) != 1 {
                return Ok(Val::Null);
            }
            let urls = msg_id_0(panel, sel("URLs"));
            let count = msg_usize_0(urls, sel("count"));
            let mut paths = Vec::with_capacity(count);
            for i in 0..count {
                let u = msg_id_usize(urls, sel("objectAtIndex:"), i);
                let p = from_ns_string(msg_id_0(u, sel("path")));
                if !p.is_empty() {
                    paths.push(Val::Str(p));
                }
            }
            Ok(Val::Arr(paths))
        }
        "openFolder" => {
            let panel = msg_id_0(cls("NSOpenPanel"), sel("openPanel"));
            msg_void_bool(panel, sel("setCanChooseFiles:"), NO);
            msg_void_bool(panel, sel("setCanChooseDirectories:"), YES);
            msg_void_bool(panel, sel("setAllowsMultipleSelection:"), NO);
            if let Some(title) = payload.get("title").and_then(|v| v.as_str()) {
                msg_void_1(panel, sel("setMessage:"), ns_string(title));
            }
            if msg_isize_0(panel, sel("runModal")) != 1 {
                return Ok(Val::Null);
            }
            let u = msg_id_0(panel, sel("URL"));
            let p = from_ns_string(msg_id_0(u, sel("path")));
            Ok(if p.is_empty() { Val::Null } else { Val::Str(p) })
        }
        "saveFile" => {
            let panel = msg_id_0(cls("NSSavePanel"), sel("savePanel"));
            if let Some(title) = payload.get("title").and_then(|v| v.as_str()) {
                msg_void_1(panel, sel("setMessage:"), ns_string(title));
            }
            if let Some(default_name) = payload.get("defaultName").and_then(|v| v.as_str()) {
                msg_void_1(
                    panel,
                    sel("setNameFieldStringValue:"),
                    ns_string(default_name),
                );
            }
            if msg_isize_0(panel, sel("runModal")) != 1 {
                return Ok(Val::Null);
            }
            let u = msg_id_0(panel, sel("URL"));
            let p = from_ns_string(msg_id_0(u, sel("path")));
            Ok(if p.is_empty() { Val::Null } else { Val::Str(p) })
        }
        "reveal" => {
            if let Some(path) = payload
                .get("value")
                .or_else(|| payload.get("path"))
                .and_then(|v| v.as_str())
            {
                let p = PathBuf::from(path);
                let url = msg_id_1(
                    cls("NSURL"),
                    sel("fileURLWithPath:"),
                    ns_string(&p.to_string_lossy()),
                );
                let arr = msg_id_1(cls("NSArray"), sel("arrayWithObject:"), url);
                let ws = msg_id_0(cls("NSWorkspace"), sel("sharedWorkspace"));
                msg_void_1(ws, sel("activateFileViewerSelectingURLs:"), arr);
            }
            Ok(Val::Null)
        }
        "openExternal" => {
            let url_str = payload
                .get("value")
                .or_else(|| payload.get("url"))
                .and_then(|v| v.as_str())
                .unwrap_or("");
            if !(url_str.starts_with("https://")
                || url_str.starts_with("http://")
                || url_str.starts_with("mailto:"))
            {
                return Err(
                    "desktop.openExternal only allows http://, https://, or mailto: URLs".into(),
                );
            }
            let url = msg_id_1(cls("NSURL"), sel("URLWithString:"), ns_string(url_str));
            let ws = msg_id_0(cls("NSWorkspace"), sel("sharedWorkspace"));
            let _ = msg_bool_id(ws, sel("openURL:"), url);
            Ok(Val::Null)
        }
        "secretGet" => {
            let key = payload.get("key").and_then(|v| v.as_str()).unwrap_or("");
            if key.is_empty() {
                return Err("desktop.secretGet requires a non-empty key".into());
            }
            let out = Command::new("/usr/bin/security")
                .args([
                    "find-generic-password",
                    "-s",
                    &state.config.app_id,
                    "-a",
                    key,
                    "-w",
                ])
                .output()
                .map_err(|e| format!("keychain lookup failed: {e}"))?;
            if !out.status.success() {
                return Ok(Val::Null);
            }
            let val = String::from_utf8_lossy(&out.stdout)
                .trim_end_matches('\n')
                .to_string();
            Ok(Val::Str(val))
        }
        "secretSet" => {
            let key = payload.get("key").and_then(|v| v.as_str()).unwrap_or("");
            let value = payload.get("value").and_then(|v| v.as_str()).unwrap_or("");
            if key.is_empty() {
                return Err("desktop.secretSet requires a non-empty key".into());
            }
            let status = Command::new("/usr/bin/security")
                .args([
                    "add-generic-password",
                    "-U",
                    "-s",
                    &state.config.app_id,
                    "-a",
                    key,
                    "-w",
                    value,
                ])
                .status()
                .map_err(|e| format!("keychain write failed: {e}"))?;
            if !status.success() {
                return Err("macOS Keychain refused writing secret".into());
            }
            Ok(Val::Bool(true))
        }
        "secretDel" => {
            let key = payload.get("key").and_then(|v| v.as_str()).unwrap_or("");
            if key.is_empty() {
                return Err("desktop.secretDel requires a non-empty key".into());
            }
            let status = Command::new("/usr/bin/security")
                .args([
                    "delete-generic-password",
                    "-s",
                    &state.config.app_id,
                    "-a",
                    key,
                ])
                .status()
                .map_err(|e| format!("keychain delete failed: {e}"))?;
            Ok(Val::Bool(status.success()))
        }
        "tray" => {
            let clear = payload
                .get("clear")
                .and_then(|v| v.as_bool())
                .unwrap_or(false);
            let bar = msg_id_0(cls("NSStatusBar"), sel("systemStatusBar"));
            let mut slot = TRAY_ITEM.lock().unwrap();
            if clear {
                if *slot != 0 {
                    msg_void_1(bar, sel("removeStatusItem:"), *slot as Id);
                    *slot = 0;
                }
                return Ok(Val::Null);
            }
            let item = if *slot != 0 {
                *slot as Id
            } else {
                let make_item: extern "C" fn(Id, Sel, f64) -> Id =
                    std::mem::transmute(objc_msgSend as *const c_void);
                // NSVariableStatusItemLength = -1.0
                let it = make_item(bar, sel("statusItemWithLength:"), -1.0);
                let _ = msg_id_0(it, sel("retain"));
                *slot = it as usize;
                it
            };
            let btn = msg_id_0(item, sel("button"));
            if !btn.is_null() {
                if let Some(t) = payload.get("title").and_then(|v| v.as_str()) {
                    msg_void_1(btn, sel("setTitle:"), ns_string(t));
                }
                if let Some(tip) = payload.get("tooltip").and_then(|v| v.as_str()) {
                    msg_void_1(btn, sel("setToolTip:"), ns_string(tip));
                }
            }
            if let Some(Val::Arr(items)) = payload.get("items") {
                let menu = msg_id_0(msg_id_0(cls("NSMenu"), sel("alloc")), sel("init"));
                for entry in items {
                    if entry
                        .get("separator")
                        .and_then(|v| v.as_bool())
                        .unwrap_or(false)
                    {
                        add_separator(menu);
                        continue;
                    }
                    let label = entry.get("label").and_then(|v| v.as_str()).unwrap_or("");
                    let id = entry.get("id").and_then(|v| v.as_str()).unwrap_or(label);
                    let mi = add_menu_item(menu, label, sel("moteTrayPick:"), "");
                    msg_void_1(mi, sel("setTarget:"), state.app_delegate_ptr as Id);
                    msg_void_1(mi, sel("setRepresentedObject:"), ns_string(id));
                }
                msg_void_1(item, sel("setMenu:"), menu);
            }
            Ok(Val::Null)
        }
        "menu" => {
            if let Ok(mut g) = CONTEXT_PICKED.lock() {
                *g = None;
            }
            let menu = msg_id_0(msg_id_0(cls("NSMenu"), sel("alloc")), sel("init"));
            if let Some(Val::Arr(items)) = payload.get("items") {
                for entry in items {
                    if entry
                        .get("separator")
                        .and_then(|v| v.as_bool())
                        .unwrap_or(false)
                    {
                        add_separator(menu);
                        continue;
                    }
                    let label = entry.get("label").and_then(|v| v.as_str()).unwrap_or("");
                    let id = entry.get("id").and_then(|v| v.as_str()).unwrap_or(label);
                    let mi = add_menu_item(menu, label, sel("moteCtxPick:"), "");
                    msg_void_1(mi, sel("setTarget:"), state.app_delegate_ptr as Id);
                    msg_void_1(mi, sel("setRepresentedObject:"), ns_string(id));
                }
            }
            let mouse_loc: extern "C" fn(Id, Sel) -> NSPoint =
                std::mem::transmute(objc_msgSend as *const c_void);
            let pt = mouse_loc(cls("NSEvent"), sel("mouseLocation"));
            let popup: extern "C" fn(Id, Sel, Id, NSPoint, Id) -> Bool =
                std::mem::transmute(objc_msgSend as *const c_void);
            let _ = popup(
                menu,
                sel("popUpMenuPositioningItem:atLocation:inView:"),
                ptr::null_mut(),
                pt,
                ptr::null_mut(),
            );
            let picked = CONTEXT_PICKED.lock().ok().and_then(|mut g| g.take());
            Ok(match picked {
                Some(id) => Val::Str(id),
                None => Val::Null,
            })
        }
        "hotkey" => {
            let id = payload.get("id").and_then(|v| v.as_str()).unwrap_or("");
            let acc = payload
                .get("accelerator")
                .and_then(|v| v.as_str())
                .unwrap_or("");
            if id.is_empty() {
                return Err("desktop.hotkey requires an id".into());
            }
            let ok = register_global_hotkey(id, acc)?;
            Ok(Val::Bool(ok))
        }
        "openWindow" => {
            let title = payload
                .get("title")
                .and_then(|v| v.as_str())
                .unwrap_or(&state.config.title);
            let url_opt = payload.get("url").and_then(|v| v.as_str()).unwrap_or("");
            let path = payload.get("path").and_then(|v| v.as_str()).unwrap_or("/");
            let width = payload
                .get("width")
                .and_then(|v| v.as_f64())
                .unwrap_or(1140.0);
            let height = payload
                .get("height")
                .and_then(|v| v.as_f64())
                .unwrap_or(760.0);
            if url_opt.starts_with("https://") || url_opt.starts_with("http://") {
                let mut child_cfg = state.config.clone();
                child_cfg.titlebar = "standard".into();
                child_cfg.vibrancy = "none".into();
                let (win, wv) = create_window(
                    &child_cfg,
                    title,
                    width,
                    height,
                    state.embed_wk_cfg_ptr as Id,
                    state.embed_nav_delegate_ptr as Id,
                    false,
                );
                msg_void_1(wv, sel("setUIDelegate:"), state.embed_ui_delegate_ptr as Id);
                let ns_url = msg_id_1(cls("NSURL"), sel("URLWithString:"), ns_string(url_opt));
                let req = msg_id_1(cls("NSURLRequest"), sel("requestWithURL:"), ns_url);
                let _ = msg_id_1(wv, sel("loadRequest:"), req);
                msg_void_1(win, sel("makeKeyAndOrderFront:"), ptr::null_mut());
                return Ok(Val::Bool(true));
            }
            let (win, wv) = create_window(
                &state.config,
                title,
                width,
                height,
                state.wk_cfg_ptr as Id,
                state.nav_delegate_ptr as Id,
                false,
            );
            let base = state.config.dev_url.as_deref().unwrap_or("mote://app");
            let base = base.trim_end_matches('/');
            let rel = if path.starts_with('/') {
                path.to_string()
            } else {
                format!("/{path}")
            };
            let full = format!("{base}{rel}");
            let ns_url = msg_id_1(cls("NSURL"), sel("URLWithString:"), ns_string(&full));
            let req = msg_id_1(cls("NSURLRequest"), sel("requestWithURL:"), ns_url);
            let _ = msg_id_1(wv, sel("loadRequest:"), req);
            msg_void_1(win, sel("makeKeyAndOrderFront:"), ptr::null_mut());
            Ok(Val::Bool(true))
        }
        "webView" => {
            let hide = payload.get("hide").and_then(|v| v.as_bool()).unwrap_or(false);
            let close = payload.get("close").and_then(|v| v.as_bool()).unwrap_or(false);
            let id = payload.get("id").and_then(|v| v.as_str()).unwrap_or("");
            if let Some(sel_str) = payload.get("hideSelector").and_then(|v| v.as_str()) {
                if !sel_str.is_empty() {
                    let embed_ucc = msg_id_0(
                        state.embed_wk_cfg_ptr as Id,
                        sel("userContentController"),
                    );
                    let js = format!(
                        "(()=>{{try{{document.documentElement.dataset.moteEmbed='1';const q={};const h=()=>{{for(const n of document.querySelectorAll(q)){{if(n.style.display!=='none')n.style.setProperty('display','none','important');}}}};h();new MutationObserver(h).observe(document.documentElement,{{childList:true,subtree:true}});}}catch{{}}}})();",
                        json_str(sel_str)
                    );
                    let init_script: extern "C" fn(Id, Sel, Id, isize, Bool) -> Id =
                        std::mem::transmute(objc_msgSend as *const c_void);
                    let user_script = init_script(
                        msg_id_0(cls("WKUserScript"), sel("alloc")),
                        sel("initWithSource:injectionTime:forMainFrameOnly:"),
                        ns_string(&js),
                        1, // WKUserScriptInjectionTimeAtDocumentEnd
                        YES,
                    );
                    msg_void_1(embed_ucc, sel("addUserScript:"), user_script);
                }
                if id.is_empty() && !hide && !close {
                    return Ok(Val::Bool(true));
                }
            }
            if let Some(app_mode) = payload.get("appearance").and_then(|v| v.as_str()) {
                let app = msg_id_0(cls("NSApplication"), sel("sharedApplication"));
                let ns_app = match app_mode {
                    "dark" => msg_id_1(
                        cls("NSAppearance"),
                        sel("appearanceNamed:"),
                        ns_string("NSAppearanceNameDarkAqua"),
                    ),
                    "light" => msg_id_1(
                        cls("NSAppearance"),
                        sel("appearanceNamed:"),
                        ns_string("NSAppearanceNameAqua"),
                    ),
                    _ => ptr::null_mut(),
                };
                msg_void_1(app, sel("setAppearance:"), ns_app);
                if id.is_empty() && !hide && !close {
                    return Ok(Val::Bool(true));
                }
            }
            let url = payload.get("url").and_then(|v| v.as_str()).unwrap_or("");
            let navigate = payload.get("navigate").and_then(|v| v.as_bool()).unwrap_or(false);
            let reload = payload.get("reload").and_then(|v| v.as_bool()).unwrap_or(false);
            let back = payload.get("back").and_then(|v| v.as_bool()).unwrap_or(false);
            let forward = payload.get("forward").and_then(|v| v.as_bool()).unwrap_or(false);
            let left = payload.get("left").and_then(|v| v.as_f64()).unwrap_or(0.0);
            let top = payload.get("top").and_then(|v| v.as_f64()).unwrap_or(0.0);
            let right = payload.get("right").and_then(|v| v.as_f64()).unwrap_or(0.0);
            let bottom = payload.get("bottom").and_then(|v| v.as_f64()).unwrap_or(0.0);

            let views_lock = EMBED_VIEWS.get_or_init(|| Mutex::new(HashMap::new()));
            let ids_lock = EMBED_IDS.get_or_init(|| Mutex::new(HashMap::new()));

            if hide || id.is_empty() {
                if let Ok(views) = views_lock.lock() {
                    for &ptr in views.values() {
                        msg_void_bool(ptr as Id, sel("setHidden:"), YES);
                    }
                }
                let _ = msg_bool_id(
                    state.window_ptr as Id,
                    sel("makeFirstResponder:"),
                    state.webview_ptr as Id,
                );
                return Ok(Val::Bool(true));
            }

            if close {
                let removed = views_lock.lock().ok().and_then(|mut m| m.remove(id));
                if let Some(ptr) = removed {
                    if let Ok(mut im) = ids_lock.lock() {
                        im.remove(&ptr);
                    }
                    let wv = ptr as Id;
                    msg_void_1(wv, sel("setNavigationDelegate:"), ptr::null_mut());
                    msg_void_1(wv, sel("setUIDelegate:"), ptr::null_mut());
                    msg_void_0(wv, sel("removeFromSuperview"));
                    msg_void_0(wv, sel("release"));
                }
                return Ok(Val::Bool(true));
            }

            let content_view = msg_id_0(state.window_ptr as Id, sel("contentView"));
            let bounds = msg_rect_0(content_view, sel("bounds"));
            let frame = NSRect {
                origin: NSPoint { x: left, y: bottom },
                size: NSSize {
                    width: (bounds.size.width - left - right).max(160.0),
                    height: (bounds.size.height - top - bottom).max(120.0),
                },
            };

            let existing = views_lock.lock().ok().and_then(|m| m.get(id).copied());
            let (wv, created) = if let Some(ptr) = existing {
                (ptr as Id, false)
            } else {
                let init_wv: extern "C" fn(Id, Sel, NSRect, Id) -> Id =
                    std::mem::transmute(objc_msgSend as *const c_void);
                let created_wv = init_wv(
                    msg_id_0(cls("WKWebView"), sel("alloc")),
                    sel("initWithFrame:configuration:"),
                    frame,
                    state.embed_wk_cfg_ptr as Id,
                );
                let set_usize: extern "C" fn(Id, Sel, usize) =
                    std::mem::transmute(objc_msgSend as *const c_void);
                set_usize(created_wv, sel("setAutoresizingMask:"), 18);
                if state.config.inspector
                    && msg_bool_sel(created_wv, sel("respondsToSelector:"), sel("setInspectable:"))
                        == YES
                {
                    msg_void_bool(created_wv, sel("setInspectable:"), YES);
                }
                msg_void_1(
                    created_wv,
                    sel("setNavigationDelegate:"),
                    state.embed_nav_delegate_ptr as Id,
                );
                msg_void_1(
                    created_wv,
                    sel("setUIDelegate:"),
                    state.embed_ui_delegate_ptr as Id,
                );
                msg_void_1(content_view, sel("addSubview:"), created_wv);
                let ptr = created_wv as usize;
                if let Ok(mut m) = views_lock.lock() {
                    m.insert(id.to_string(), ptr);
                }
                if let Ok(mut im) = ids_lock.lock() {
                    im.insert(ptr, id.to_string());
                }
                (created_wv, true)
            };

            if let Ok(views) = views_lock.lock() {
                for (k, &ptr) in views.iter() {
                    if k != id {
                        msg_void_bool(ptr as Id, sel("setHidden:"), YES);
                    }
                }
            }

            msg_void_rect(wv, sel("setFrame:"), frame);
            msg_void_bool(wv, sel("setHidden:"), NO);

            if (created || navigate) && (url.starts_with("https://") || url.starts_with("http://"))
            {
                let ns_url = msg_id_1(cls("NSURL"), sel("URLWithString:"), ns_string(url));
                let req = msg_id_1(cls("NSURLRequest"), sel("requestWithURL:"), ns_url);
                let _ = msg_id_1(wv, sel("loadRequest:"), req);
            } else if reload {
                let _ = msg_id_0(wv, sel("reload"));
            } else if back {
                let _ = msg_id_0(wv, sel("goBack"));
            } else if forward {
                let _ = msg_id_0(wv, sel("goForward"));
            }

            let _ = msg_bool_id(state.window_ptr as Id, sel("makeFirstResponder:"), wv);
            emit_embed_webview_state(wv, created);
            Ok(Val::Bool(true))
        }
        "checkUpdate" => {
            let url = state.config.update_url.as_deref().unwrap_or("");
            let pk = state.config.update_pubkey.as_deref().unwrap_or("");
            match updater::check_update(&state.config.version, url, pk)? {
                Some(m) => {
                    let v = updater::manifest_to_val(&m);
                    emit_shell_event("update", &v);
                    Ok(v)
                }
                None => Ok(Val::Null),
            }
        }
        "installUpdate" => {
            let ok = updater::install_pending_update()?;
            if ok {
                let app = msg_id_0(cls("NSApplication"), sel("sharedApplication"));
                msg_void_1(app, sel("terminate:"), ptr::null_mut());
            }
            Ok(Val::Bool(ok))
        }
        "smokeDone" if state.config.smoke_ms.is_some() => {
            println!("SMOKE_RESULT:{}", payload.to_json());
            let app = msg_id_0(cls("NSApplication"), sel("sharedApplication"));
            msg_void_1(app, sel("terminate:"), ptr::null_mut());
            Ok(Val::Null)
        }
        _ => Err(format!("unknown desktop command `{cmd}`")),
    }
}

unsafe fn register_message_handler() -> Class {
    let name = CString::new("MoteMessageHandler").unwrap();
    let existing = objc_getClass(name.as_ptr());
    if !existing.is_null() {
        return existing;
    }
    let c = objc_allocateClassPair(cls("NSObject"), name.as_ptr(), 0);
    let proto = objc_getProtocol(CString::new("WKScriptMessageHandler").unwrap().as_ptr());
    if !proto.is_null() {
        class_addProtocol(c, proto);
    }
    let enc = CString::new("v@:@@").unwrap();
    class_addMethod(
        c,
        sel("userContentController:didReceiveScriptMessage:"),
        message_received as *const c_void,
        enc.as_ptr(),
    );
    objc_registerClassPair(c);
    c
}

// --- WKNavigationDelegate (open external links in default browser) ---

#[repr(C)]
struct ObjCBlock {
    isa: *const c_void,
    flags: i32,
    reserved: i32,
    invoke: extern "C" fn(*mut c_void, isize),
}

extern "C" fn nav_decide_policy(
    _this: Id,
    _cmd: Sel,
    _webview: Id,
    action: Id,
    decision_handler: *mut ObjCBlock,
) {
    unsafe {
        let req = msg_id_0(action, sel("request"));
        let url = msg_id_0(req, sel("URL"));
        let url_str = from_ns_string(msg_id_0(url, sel("absoluteString")));

        let allowed = url_str.starts_with("mote://")
            || url_str == "about:blank"
            || STATE
                .get()
                .and_then(|s| s.config.dev_url.as_deref())
                .is_some_and(|dev| url_str.starts_with(dev));

        let invoke = (*decision_handler).invoke;
        if allowed {
            // WKNavigationActionPolicyAllow = 1
            invoke(decision_handler as *mut c_void, 1);
        } else {
            if url_str.starts_with("https://")
                || url_str.starts_with("http://")
                || url_str.starts_with("mailto:")
            {
                let ws = msg_id_0(cls("NSWorkspace"), sel("sharedWorkspace"));
                let _ = msg_bool_id(ws, sel("openURL:"), url);
            }
            // WKNavigationActionPolicyCancel = 0
            invoke(decision_handler as *mut c_void, 0);
        }
    }
}

unsafe fn register_nav_delegate() -> Class {
    let name = CString::new("MoteNavDelegate").unwrap();
    let existing = objc_getClass(name.as_ptr());
    if !existing.is_null() {
        return existing;
    }
    let c = objc_allocateClassPair(cls("NSObject"), name.as_ptr(), 0);
    let proto = objc_getProtocol(CString::new("WKNavigationDelegate").unwrap().as_ptr());
    if !proto.is_null() {
        class_addProtocol(c, proto);
    }
    let enc = CString::new("v@:@@@?").unwrap();
    class_addMethod(
        c,
        sel("webView:decidePolicyForNavigationAction:decisionHandler:"),
        nav_decide_policy as *const c_void,
        enc.as_ptr(),
    );
    objc_registerClassPair(c);
    c
}

// --- Embedded Child WKWebView Delegates (multi-app workspace + auth popups) ---

#[repr(C)]
struct ObjCBlockVoid {
    isa: *const c_void,
    flags: i32,
    reserved: i32,
    invoke: extern "C" fn(*mut c_void),
}

#[repr(C)]
struct ObjCBlockBool {
    isa: *const c_void,
    flags: i32,
    reserved: i32,
    invoke: extern "C" fn(*mut c_void, Bool),
}

#[repr(C)]
struct ObjCBlockId {
    isa: *const c_void,
    flags: i32,
    reserved: i32,
    invoke: extern "C" fn(*mut c_void, Id),
}

unsafe fn emit_embed_webview_state(wv: Id, loading: bool) {
    let id = EMBED_IDS
        .get()
        .and_then(|m| m.lock().ok())
        .and_then(|m| m.get(&(wv as usize)).cloned());
    let Some(id) = id else { return };
    let ns_url = msg_id_0(wv, sel("URL"));
    let url = if ns_url.is_null() {
        String::new()
    } else {
        from_ns_string(msg_id_0(ns_url, sel("absoluteString")))
    };
    let title = from_ns_string(msg_id_0(wv, sel("title")));
    let can_back = msg_bool_0(wv, sel("canGoBack")) == YES;
    let can_fwd = msg_bool_0(wv, sel("canGoForward")) == YES;
    let payload = Val::Obj(BTreeMap::from([
        ("id".into(), Val::Str(id)),
        ("url".into(), Val::Str(url)),
        ("title".into(), Val::Str(title)),
        ("loading".into(), Val::Bool(loading)),
        ("canGoBack".into(), Val::Bool(can_back)),
        ("canGoForward".into(), Val::Bool(can_fwd)),
    ]));
    emit_shell_event("webView", &payload);
}

fn is_external_passkey_url(url: &str) -> bool {
    let lower = url.to_ascii_lowercase();
    lower.starts_with("https://id.os.software/approve")
        || lower.starts_with("https://id.os.software/grant")
        || lower.starts_with("https://id.os.software/#grant=")
}

fn is_in_app_popup_url(url: &str) -> bool {
    let lower = url.to_ascii_lowercase();
    let Some(rest) = lower
        .strip_prefix("https://")
        .or_else(|| lower.strip_prefix("http://"))
    else {
        return lower.is_empty() || lower == "about:blank";
    };
    let host = rest.split('/').next().unwrap_or("").split(':').next().unwrap_or("");
    host == "os.software"
        || host.ends_with(".os.software")
        || host == "localhost"
        || host == "127.0.0.1"
        || host == "openrouter.ai"
        || host.ends_with(".openrouter.ai")
        || host == "accounts.google.com"
        || host == "github.com"
}

extern "C" fn embed_nav_decide_policy(
    _this: Id,
    _cmd: Sel,
    _webview: Id,
    action: Id,
    decision_handler: *mut ObjCBlock,
) {
    unsafe {
        let req = msg_id_0(action, sel("request"));
        let url = msg_id_0(req, sel("URL"));
        let url_str = from_ns_string(msg_id_0(url, sel("absoluteString")));
        let allow = url_str.starts_with("https://")
            || url_str.starts_with("http://")
            || url_str.starts_with("about:")
            || url_str.starts_with("blob:")
            || url_str.starts_with("data:");
        let invoke = (*decision_handler).invoke;
        if allow {
            invoke(decision_handler as *mut c_void, 1);
        } else {
            if !url.is_null() {
                let ws = msg_id_0(cls("NSWorkspace"), sel("sharedWorkspace"));
                let _ = msg_bool_id(ws, sel("openURL:"), url);
            }
            invoke(decision_handler as *mut c_void, 0);
        }
    }
}

extern "C" fn embed_nav_start(_this: Id, _cmd: Sel, wv: Id, _nav: Id) {
    unsafe {
        emit_embed_webview_state(wv, true);
    }
}

extern "C" fn embed_nav_finish(_this: Id, _cmd: Sel, wv: Id, _nav: Id) {
    unsafe {
        emit_embed_webview_state(wv, false);
    }
}

extern "C" fn embed_nav_fail(_this: Id, _cmd: Sel, wv: Id, _nav: Id, _err: Id) {
    unsafe {
        emit_embed_webview_state(wv, false);
    }
}

unsafe fn register_embed_nav_delegate() -> Class {
    let name = CString::new("MoteEmbedNavDelegate").unwrap();
    let existing = objc_getClass(name.as_ptr());
    if !existing.is_null() {
        return existing;
    }
    let c = objc_allocateClassPair(cls("NSObject"), name.as_ptr(), 0);
    let proto = objc_getProtocol(CString::new("WKNavigationDelegate").unwrap().as_ptr());
    if !proto.is_null() {
        class_addProtocol(c, proto);
    }
    class_addMethod(
        c,
        sel("webView:decidePolicyForNavigationAction:decisionHandler:"),
        embed_nav_decide_policy as *const c_void,
        CString::new("v@:@@@?").unwrap().as_ptr(),
    );
    class_addMethod(
        c,
        sel("webView:didStartProvisionalNavigation:"),
        embed_nav_start as *const c_void,
        CString::new("v@:@@").unwrap().as_ptr(),
    );
    class_addMethod(
        c,
        sel("webView:didFinishNavigation:"),
        embed_nav_finish as *const c_void,
        CString::new("v@:@@").unwrap().as_ptr(),
    );
    class_addMethod(
        c,
        sel("webView:didFailNavigation:withError:"),
        embed_nav_fail as *const c_void,
        CString::new("v@:@@@").unwrap().as_ptr(),
    );
    class_addMethod(
        c,
        sel("webView:didFailProvisionalNavigation:withError:"),
        embed_nav_fail as *const c_void,
        CString::new("v@:@@@").unwrap().as_ptr(),
    );
    objc_registerClassPair(c);
    c
}

extern "C" fn embed_ui_create_webview(
    _this: Id,
    _cmd: Sel,
    _wv: Id,
    cfg: Id,
    action: Id,
    _features: Id,
) -> Id {
    unsafe {
        let req = msg_id_0(action, sel("request"));
        let url = msg_id_0(req, sel("URL"));
        let url_str = if url.is_null() {
            String::new()
        } else {
            from_ns_string(msg_id_0(url, sel("absoluteString")))
        };
        let nav_type = msg_isize_0(action, sel("navigationType"));
        // Passkey/WebAuthn approval flows (id.os.software/approve) must open in the user's real
        // system browser (Safari/Chrome) because macOS WKWebView blocks WebAuthn in unsigned apps;
        // the calling OS app polls its E2EE GrantRelay and unlocks automatically once approved!
        // Regular user-clicked target="_blank" links to external sites also open in the default browser.
        if is_external_passkey_url(&url_str) || (nav_type == 0 && !is_in_app_popup_url(&url_str)) {
            if !url.is_null() {
                let ws = msg_id_0(cls("NSWorkspace"), sel("sharedWorkspace"));
                let _ = msg_bool_id(ws, sel("openURL:"), url);
            }
            return ptr::null_mut();
        }
        let Some(state) = STATE.get() else {
            return ptr::null_mut();
        };
        let rect = NSRect {
            origin: NSPoint { x: 0.0, y: 0.0 },
            size: NSSize {
                width: 540.0,
                height: 680.0,
            },
        };
        let init_win: extern "C" fn(Id, Sel, NSRect, usize, usize, Bool) -> Id =
            std::mem::transmute(objc_msgSend as *const c_void);
        let win = init_win(
            msg_id_0(cls("NSWindow"), sel("alloc")),
            sel("initWithContentRect:styleMask:backing:defer:"),
            rect,
            1 | 2 | 4 | 8,
            2,
            NO,
        );
        msg_void_bool(win, sel("setReleasedWhenClosed:"), NO);
        msg_void_1(win, sel("setTitle:"), ns_string("OS"));
        msg_void_0(win, sel("center"));

        let init_wv: extern "C" fn(Id, Sel, NSRect, Id) -> Id =
            std::mem::transmute(objc_msgSend as *const c_void);
        let popup_wv = init_wv(
            msg_id_0(cls("WKWebView"), sel("alloc")),
            sel("initWithFrame:configuration:"),
            rect,
            cfg,
        );
        let set_usize: extern "C" fn(Id, Sel, usize) =
            std::mem::transmute(objc_msgSend as *const c_void);
        set_usize(popup_wv, sel("setAutoresizingMask:"), 18);
        msg_void_1(
            popup_wv,
            sel("setNavigationDelegate:"),
            state.embed_nav_delegate_ptr as Id,
        );
        msg_void_1(
            popup_wv,
            sel("setUIDelegate:"),
            state.embed_ui_delegate_ptr as Id,
        );
        msg_void_1(win, sel("setContentView:"), popup_wv);
        msg_void_1(win, sel("makeKeyAndOrderFront:"), ptr::null_mut());

        if let Ok(mut m) = POPUP_WINDOWS.get_or_init(|| Mutex::new(HashMap::new())).lock() {
            m.insert(popup_wv as usize, win as usize);
        }
        popup_wv
    }
}

extern "C" fn embed_ui_did_close(_this: Id, _cmd: Sel, wv: Id) {
    unsafe {
        let win = POPUP_WINDOWS
            .get()
            .and_then(|m| m.lock().ok())
            .and_then(|mut m| m.remove(&(wv as usize)));
        if let Some(win_ptr) = win {
            msg_void_0(win_ptr as Id, sel("close"));
        }
        if let Some(state) = STATE.get() {
            msg_void_1(state.window_ptr as Id, sel("makeKeyAndOrderFront:"), ptr::null_mut());
        }
    }
}

extern "C" fn embed_ui_alert(
    _this: Id,
    _cmd: Sel,
    _wv: Id,
    msg: Id,
    _frame: Id,
    completion: *mut ObjCBlockVoid,
) {
    unsafe {
        let alert = msg_id_0(msg_id_0(cls("NSAlert"), sel("alloc")), sel("init"));
        msg_void_1(alert, sel("setMessageText:"), msg);
        let _ = msg_id_1(alert, sel("addButtonWithTitle:"), ns_string("OK"));
        let _ = msg_isize_0(alert, sel("runModal"));
        let invoke = (*completion).invoke;
        invoke(completion as *mut c_void);
    }
}

extern "C" fn embed_ui_confirm(
    _this: Id,
    _cmd: Sel,
    _wv: Id,
    msg: Id,
    _frame: Id,
    completion: *mut ObjCBlockBool,
) {
    unsafe {
        let alert = msg_id_0(msg_id_0(cls("NSAlert"), sel("alloc")), sel("init"));
        msg_void_1(alert, sel("setMessageText:"), msg);
        let _ = msg_id_1(alert, sel("addButtonWithTitle:"), ns_string("OK"));
        let _ = msg_id_1(alert, sel("addButtonWithTitle:"), ns_string("Cancel"));
        // NSAlertFirstButtonReturn = 1000
        let res = msg_isize_0(alert, sel("runModal"));
        let invoke = (*completion).invoke;
        invoke(completion as *mut c_void, if res == 1000 { YES } else { NO });
    }
}

extern "C" fn embed_ui_open_panel(
    _this: Id,
    _cmd: Sel,
    _wv: Id,
    params: Id,
    _frame: Id,
    completion: *mut ObjCBlockId,
) {
    unsafe {
        let panel = msg_id_0(cls("NSOpenPanel"), sel("openPanel"));
        let multi = if !params.is_null() {
            msg_bool_0(params, sel("allowsMultipleSelection"))
        } else {
            NO
        };
        let dirs = if !params.is_null() {
            msg_bool_0(params, sel("allowsDirectories"))
        } else {
            NO
        };
        msg_void_bool(panel, sel("setCanChooseFiles:"), YES);
        msg_void_bool(panel, sel("setCanChooseDirectories:"), dirs);
        msg_void_bool(panel, sel("setAllowsMultipleSelection:"), multi);
        // NSModalResponseOK = 1
        let res = msg_isize_0(panel, sel("runModal"));
        let invoke = (*completion).invoke;
        if res == 1 {
            let urls = msg_id_0(panel, sel("URLs"));
            invoke(completion as *mut c_void, urls);
        } else {
            invoke(completion as *mut c_void, ptr::null_mut());
        }
    }
}

unsafe fn register_embed_ui_delegate() -> Class {
    let name = CString::new("MoteEmbedUIDelegate").unwrap();
    let existing = objc_getClass(name.as_ptr());
    if !existing.is_null() {
        return existing;
    }
    let c = objc_allocateClassPair(cls("NSObject"), name.as_ptr(), 0);
    let proto = objc_getProtocol(CString::new("WKUIDelegate").unwrap().as_ptr());
    if !proto.is_null() {
        class_addProtocol(c, proto);
    }
    class_addMethod(
        c,
        sel("webView:createWebViewWithConfiguration:forNavigationAction:windowFeatures:"),
        embed_ui_create_webview as *const c_void,
        CString::new("@@:@@@@").unwrap().as_ptr(),
    );
    class_addMethod(
        c,
        sel("webViewDidClose:"),
        embed_ui_did_close as *const c_void,
        CString::new("v@:@").unwrap().as_ptr(),
    );
    class_addMethod(
        c,
        sel("webView:runOpenPanelWithParameters:initiatedByFrame:completionHandler:"),
        embed_ui_open_panel as *const c_void,
        CString::new("v@:@@@?").unwrap().as_ptr(),
    );
    class_addMethod(
        c,
        sel("webView:runJavaScriptAlertPanelWithMessage:initiatedByFrame:completionHandler:"),
        embed_ui_alert as *const c_void,
        CString::new("v@:@@@?").unwrap().as_ptr(),
    );
    class_addMethod(
        c,
        sel("webView:runJavaScriptConfirmPanelWithMessage:initiatedByFrame:completionHandler:"),
        embed_ui_confirm as *const c_void,
        CString::new("v@:@@@?").unwrap().as_ptr(),
    );
    objc_registerClassPair(c);
    c
}

// --- Carbon Global Hotkeys ---

const K_EVENT_CLASS_KEYBOARD: u32 = u32::from_be_bytes(*b"keyb");
const K_EVENT_HOTKEY_PRESSED: u32 = 5;
const K_EVENT_PARAM_DIRECT_OBJECT: u32 = u32::from_be_bytes(*b"----");
const TYPE_EVENT_HOTKEY_ID: u32 = u32::from_be_bytes(*b"hkid");
const MOTE_HOTKEY_SIG: u32 = u32::from_be_bytes(*b"MOTE");

extern "C" fn carbon_hotkey_handler(
    _next: *mut c_void,
    event: *mut c_void,
    _user_data: *mut c_void,
) -> i32 {
    unsafe {
        let mut hk_id = EventHotKeyID {
            signature: 0,
            id: 0,
        };
        let status = GetEventParameter(
            event,
            K_EVENT_PARAM_DIRECT_OBJECT,
            TYPE_EVENT_HOTKEY_ID,
            ptr::null_mut(),
            std::mem::size_of::<EventHotKeyID>(),
            ptr::null_mut(),
            &mut hk_id as *mut _ as *mut c_void,
        );
        if status == 0 && hk_id.signature == MOTE_HOTKEY_SIG {
            let name = HOTKEYS
                .get()
                .and_then(|m| m.lock().ok())
                .and_then(|g| g.by_num.get(&hk_id.id).cloned());
            if let Some(id) = name {
                emit_shell_event(
                    "hotkey",
                    &Val::Obj(BTreeMap::from([("id".into(), Val::Str(id))])),
                );
            }
        }
        0
    }
}

unsafe fn register_global_hotkey(id: &str, accelerator: &str) -> Result<bool, String> {
    let reg = HOTKEYS.get_or_init(|| Mutex::new(HotkeyRegistry::default()));
    let mut g = reg.lock().map_err(|_| "hotkey lock poisoned".to_string())?;
    if !g.installed {
        let spec = EventTypeSpec {
            event_class: K_EVENT_CLASS_KEYBOARD,
            event_kind: K_EVENT_HOTKEY_PRESSED,
        };
        let mut handler_ref: *mut c_void = ptr::null_mut();
        let st = InstallEventHandler(
            GetApplicationEventTarget(),
            carbon_hotkey_handler,
            1,
            &spec,
            ptr::null_mut(),
            &mut handler_ref,
        );
        if st != 0 {
            return Err(format!(
                "failed to install Carbon hotkey handler (status {st})"
            ));
        }
        g.installed = true;
    }
    if let Some((old_num, old_ref)) = g.by_name.remove(id) {
        g.by_num.remove(&old_num);
        if old_ref != 0 {
            let _ = UnregisterEventHotKey(old_ref as *mut c_void);
        }
    }
    if accelerator.trim().is_empty() {
        return Ok(true);
    }
    let (mods, keycode) = parse_macos_accelerator(accelerator)
        .ok_or_else(|| format!("unsupported hotkey accelerator `{accelerator}`"))?;
    g.next_num += 1;
    let num = g.next_num;
    let hk_id = EventHotKeyID {
        signature: MOTE_HOTKEY_SIG,
        id: num,
    };
    let mut out_ref: *mut c_void = ptr::null_mut();
    let st = RegisterEventHotKey(
        keycode,
        mods,
        hk_id,
        GetApplicationEventTarget(),
        0,
        &mut out_ref,
    );
    if st != 0 {
        return Err(format!(
            "could not register global hotkey `{accelerator}` (status {st})"
        ));
    }
    g.by_name.insert(id.to_string(), (num, out_ref as usize));
    g.by_num.insert(num, id.to_string());
    Ok(true)
}

fn parse_macos_accelerator(acc: &str) -> Option<(u32, u32)> {
    // Carbon modifier masks: cmdKey=256, shiftKey=512, optionKey=2048, controlKey=4096
    let mut mods: u32 = 0;
    let mut key: Option<u32> = None;
    for raw in acc.split('+') {
        let tok = raw.trim().to_ascii_lowercase();
        match tok.as_str() {
            "cmd" | "command" | "meta" | "mod" | "super" => mods |= 256,
            "shift" => mods |= 512,
            "alt" | "opt" | "option" => mods |= 2048,
            "ctrl" | "control" => mods |= 4096,
            "a" => key = Some(0),
            "s" => key = Some(1),
            "d" => key = Some(2),
            "f" => key = Some(3),
            "h" => key = Some(4),
            "g" => key = Some(5),
            "z" => key = Some(6),
            "x" => key = Some(7),
            "c" => key = Some(8),
            "v" => key = Some(9),
            "b" => key = Some(11),
            "q" => key = Some(12),
            "w" => key = Some(13),
            "e" => key = Some(14),
            "r" => key = Some(15),
            "y" => key = Some(16),
            "t" => key = Some(17),
            "1" => key = Some(18),
            "2" => key = Some(19),
            "3" => key = Some(20),
            "4" => key = Some(21),
            "6" => key = Some(22),
            "5" => key = Some(23),
            "9" => key = Some(25),
            "7" => key = Some(26),
            "8" => key = Some(28),
            "0" => key = Some(29),
            "o" => key = Some(31),
            "u" => key = Some(32),
            "i" => key = Some(34),
            "p" => key = Some(35),
            "l" => key = Some(37),
            "j" => key = Some(38),
            "k" => key = Some(40),
            "n" => key = Some(45),
            "m" => key = Some(46),
            "space" => key = Some(49),
            "tab" => key = Some(48),
            "enter" | "return" => key = Some(36),
            "esc" | "escape" => key = Some(53),
            _ => return None,
        }
    }
    key.map(|k| (mods, k))
}
