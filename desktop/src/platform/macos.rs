//! macOS native shell backend using AppKit + WebKit (`WKWebView`) via direct Objective-C runtime FFI.
//! Zero external crates; ABI-safe typed `objc_msgSend` casts on both arm64 and x86_64.

use super::{mime_for, Config};
use crate::json::{self, json_str, Val};
use std::ffi::{c_char, c_void, CStr, CString};
use std::path::{Path, PathBuf};
use std::ptr;
use std::sync::OnceLock;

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
}

static STATE: OnceLock<ShellState> = OnceLock::new();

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

        // Create NSWindow centered on screen with seamless full-bleed transparent titlebar
        // and native behind-window vibrancy (no flat grey title bar chrome).
        let rect = NSRect {
            origin: NSPoint { x: 0.0, y: 0.0 },
            size: NSSize {
                width: config.width,
                height: config.height,
            },
        };
        let init_win: extern "C" fn(Id, Sel, NSRect, usize, usize, Bool) -> Id =
            std::mem::transmute(objc_msgSend as *const c_void);
        // NSWindowStyleMask: Titled(1) | Closable(2) | Miniaturizable(4) | Resizable(8) | FullSizeContentView(1<<15)
        // NSBackingStoreBuffered = 2
        let style_mask: usize = 1 | 2 | 4 | 8 | (1 << 15);
        let window = init_win(
            msg_id_0(cls("NSWindow"), sel("alloc")),
            sel("initWithContentRect:styleMask:backing:defer:"),
            rect,
            style_mask,
            2,
            NO,
        );
        msg_void_1(window, sel("setTitle:"), ns_string(&config.title));
        msg_void_bool(window, sel("setTitlebarAppearsTransparent:"), YES);
        // NSWindowTitleHidden = 1
        let set_title_vis: extern "C" fn(Id, Sel, isize) =
            std::mem::transmute(objc_msgSend as *const c_void);
        set_title_vis(window, sel("setTitleVisibility:"), 1);
        // Attach an empty unified NSToolbar so macOS insets the traffic lights concentrically
        // at (~20, ~20) inside floating Liquid Glass sidebars instead of hugging the outer corner.
        let toolbar = msg_id_1(
            msg_id_0(cls("NSToolbar"), sel("alloc")),
            sel("initWithIdentifier:"),
            ns_string("MoteUnifiedToolbar"),
        );
        msg_void_bool(toolbar, sel("setShowsBaselineSeparator:"), NO);
        msg_void_1(window, sel("setToolbar:"), toolbar);
        if msg_bool_sel(window, sel("respondsToSelector:"), sel("setToolbarStyle:")) == YES {
            // NSWindowToolbarStyleUnified = 3
            set_title_vis(window, sel("setToolbarStyle:"), 3);
        }
        msg_void_bool(window, sel("setOpaque:"), NO);
        msg_void_bool(window, sel("setHasShadow:"), YES);
        let clear_bg = msg_id_0(cls("NSColor"), sel("clearColor"));
        msg_void_1(window, sel("setBackgroundColor:"), clear_bg);

        let set_min: extern "C" fn(Id, Sel, NSSize) =
            std::mem::transmute(objc_msgSend as *const c_void);
        set_min(
            window,
            sel("setMinSize:"),
            NSSize {
                width: 640.0,
                height: 440.0,
            },
        );
        // NSWindowCollectionBehaviorFullScreenPrimary = 1 << 7
        let set_behav: extern "C" fn(Id, Sel, usize) =
            std::mem::transmute(objc_msgSend as *const c_void);
        set_behav(window, sel("setCollectionBehavior:"), 1 << 7);
        msg_void_0(window, sel("center"));
        if config.smoke_ms.is_none() && !config.app_id.is_empty() {
            let save_name = format!("mote.window.{}", config.app_id);
            let set_save: extern "C" fn(Id, Sel, Id) -> Bool =
                std::mem::transmute(objc_msgSend as *const c_void);
            let _ = set_save(window, sel("setFrameAutosaveName:"), ns_string(&save_name));
        }

        // Native behind-window macOS vibrancy surface (Liquid Glass / frosted wallpaper bleed-through).
        let init_vfx: extern "C" fn(Id, Sel, NSRect) -> Id =
            std::mem::transmute(objc_msgSend as *const c_void);
        let vfx = init_vfx(
            msg_id_0(cls("NSVisualEffectView"), sel("alloc")),
            sel("initWithFrame:"),
            rect,
        );
        let set_isize: extern "C" fn(Id, Sel, isize) =
            std::mem::transmute(objc_msgSend as *const c_void);
        let set_usize: extern "C" fn(Id, Sel, usize) =
            std::mem::transmute(objc_msgSend as *const c_void);
        // NSVisualEffectMaterialUnderWindowBackground = 21 (adaptive light/dark frosted glass)
        set_isize(vfx, sel("setMaterial:"), 21);
        // NSVisualEffectBlendingModeBehindWindow = 0
        set_isize(vfx, sel("setBlendingMode:"), 0);
        // NSVisualEffectStateActive = 1 (stay vibrant even when inactive)
        set_isize(vfx, sel("setState:"), 1);
        // NSViewWidthSizable(2) | NSViewHeightSizable(16) = 18
        set_usize(vfx, sel("setAutoresizingMask:"), 18);

        // Create transparent WKWebView pinned edge-to-edge over the native vibrancy surface.
        let init_wv: extern "C" fn(Id, Sel, NSRect, Id) -> Id =
            std::mem::transmute(objc_msgSend as *const c_void);
        let webview = init_wv(
            msg_id_0(cls("WKWebView"), sel("alloc")),
            sel("initWithFrame:configuration:"),
            rect,
            wk_cfg,
        );
        let num_bool: extern "C" fn(Id, Sel, Bool) -> Id =
            std::mem::transmute(objc_msgSend as *const c_void);
        let no_obj = num_bool(cls("NSNumber"), sel("numberWithBool:"), NO);
        msg_void_2(
            webview,
            sel("setValue:forKey:"),
            no_obj,
            ns_string("drawsBackground"),
        );
        set_usize(webview, sel("setAutoresizingMask:"), 18);
        if config.inspector
            && msg_bool_sel(webview, sel("respondsToSelector:"), sel("setInspectable:")) == YES
        {
            msg_void_bool(webview, sel("setInspectable:"), YES);
        }

        let nav_cls = register_nav_delegate();
        let nav_delegate = msg_id_0(msg_id_0(nav_cls, sel("alloc")), sel("init"));
        msg_void_1(webview, sel("setNavigationDelegate:"), nav_delegate);

        msg_void_1(vfx, sel("addSubview:"), webview);
        msg_void_1(window, sel("setContentView:"), vfx);

        let _ = STATE.set(ShellState {
            config: config.clone(),
            window_ptr: window as usize,
            webview_ptr: webview as usize,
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
    class_addMethod(
        c,
        sel("applicationWillTerminate:"),
        app_will_terminate as *const c_void,
        enc_void.as_ptr(),
    );
    class_addMethod(
        c,
        sel("moteReload:"),
        app_reload as *const c_void,
        enc_void.as_ptr(),
    );
    objc_registerClassPair(c);
    c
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
            if let Some(title) = payload.get("title").and_then(|v| v.as_str()) {
                msg_void_1(state.window_ptr as Id, sel("setTitle:"), ns_string(title));
            }
            Ok(Val::Null)
        }
        "setBadge" => {
            let text = payload.get("text").and_then(|v| v.as_str()).unwrap_or("");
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
            if let Some(path) = payload.get("path").and_then(|v| v.as_str()) {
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
            let url_str = payload.get("url").and_then(|v| v.as_str()).unwrap_or("");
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
