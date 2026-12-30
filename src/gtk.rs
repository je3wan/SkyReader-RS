//! Small main-thread bindings to system GTK 4 and Libadwaita. Builder owns
//! the objects. Signal handlers only enqueue events, never borrow app state.
use crate::figure::Encoding;
use std::{
    cell::RefCell,
    collections::VecDeque,
    ffi::{CStr, CString, c_char, c_void},
    path::PathBuf,
    ptr,
};

type Obj = *mut c_void;
type Str = *const c_char;
#[link(name = "gtk-4")]
#[link(name = "adwaita-1")]
#[link(name = "glib-2.0")]
#[link(name = "gio-2.0")]
#[link(name = "gobject-2.0")]
#[link(name = "gdk_pixbuf-2.0")]
unsafe extern "C" {
    fn gtk_init_check() -> i32;
    fn adw_init();
    #[cfg(target_os = "macos")]
    fn g_setenv(name: Str, value: Str, overwrite: i32) -> i32;
    fn g_set_application_name(name: Str);
    fn g_set_prgname(name: Str);
    fn gtk_window_set_default_icon_name(name: Str);
    fn g_main_context_iteration(context: Obj, block: i32) -> i32;
    fn g_timeout_add(ms: u32, callback: extern "C" fn(Obj) -> i32, data: Obj) -> u32;
    fn g_object_unref(object: Obj);
    fn g_type_from_name(name: Str) -> usize;
    fn g_type_check_instance_is_a(obj: Obj, t: usize) -> i32;
    fn g_signal_connect_data(
        object: Obj,
        signal: Str,
        func: *const c_void,
        data: Obj,
        free: Option<extern "C" fn(Obj, Obj)>,
        flags: u32,
    ) -> std::ffi::c_ulong;
    fn gtk_builder_new_from_string(xml: Str, len: isize) -> Obj;
    fn gtk_builder_get_object(builder: Obj, id: Str) -> Obj;
    fn gtk_window_present(window: Obj);
    #[cfg(test)]
    fn gtk_widget_child_focus(widget: Obj, direction: i32) -> i32;
    #[cfg(test)]
    fn gtk_root_get_focus(root: Obj) -> Obj;
    #[cfg(test)]
    fn gtk_widget_is_ancestor(widget: Obj, ancestor: Obj) -> i32;
    fn gtk_window_destroy(window: Obj);
    fn gtk_widget_set_sensitive(widget: Obj, v: i32);
    fn gtk_widget_set_visible(widget: Obj, v: i32);
    fn gtk_label_set_text(label: Obj, text: Str);
    fn gtk_editable_get_text(entry: Obj) -> Str;
    fn gtk_editable_set_text(entry: Obj, text: Str);
    fn gtk_drop_down_get_selected(dropdown: Obj) -> u32;
    fn gtk_event_controller_key_new() -> Obj;
    fn gtk_widget_add_controller(widget: Obj, controller: Obj);
    fn adw_window_title_set_subtitle(widget: Obj, text: Str);
    fn adw_bin_set_child(bin: Obj, child: Obj);
    fn adw_combo_row_get_selected(row: Obj) -> u32;
    fn adw_combo_row_set_selected(row: Obj, i: u32);
    fn adw_alert_dialog_new(title: Str, body: Str) -> Obj;
    fn adw_alert_dialog_add_response(dialog: Obj, id: Str, label: Str);
    fn adw_alert_dialog_set_close_response(dialog: Obj, id: Str);
    fn adw_alert_dialog_set_response_appearance(dialog: Obj, id: Str, style: i32);
    fn adw_dialog_present(dialog: Obj, window: Obj);
    fn gtk_file_chooser_native_new(
        title: Str,
        parent: Obj,
        action: i32,
        accept: Str,
        cancel: Str,
    ) -> Obj;
    fn gtk_file_chooser_set_current_name(dialog: Obj, name: Str);
    fn gtk_file_chooser_get_file(dialog: Obj) -> Obj;
    fn gtk_native_dialog_show(dialog: Obj);
    fn gtk_native_dialog_set_modal(dialog: Obj, modal: i32);
    #[cfg(test)]
    fn adw_window_get_visible_dialog(window: Obj) -> Obj;
    #[cfg(test)]
    fn adw_dialog_close(dialog: Obj) -> i32;
    fn g_file_get_path(file: Obj) -> *mut c_char;
    fn g_free(p: Obj);
    fn g_memory_input_stream_new_from_data(data: *const u8, len: isize, free: Obj) -> Obj;
    fn gdk_pixbuf_new_from_stream(stream: Obj, cancel: Obj, error: Obj) -> Obj;
    fn gdk_texture_new_for_pixbuf(pixbuf: Obj) -> Obj;
    fn adw_status_page_set_paintable(page: Obj, picture: Obj);
}

#[derive(Clone, Debug)]
pub(crate) enum Event {
    Button(&'static str),
    Edited,
    Level,
    Experience,
    Response(String),
    File(Option<PathBuf>),
}

thread_local! {static QUEUE:RefCell<VecDeque<Event>>=const{RefCell::new(VecDeque::new())};}
fn post(event: Event) {
    QUEUE.with_borrow_mut(|q| q.push_back(event));
}
pub(crate) fn next() -> Option<Event> {
    QUEUE.with_borrow_mut(VecDeque::pop_front)
}

fn c(s: &str) -> CString {
    CString::new(s).expect("GTK text has no interior NUL")
}
extern "C" fn tick(_: Obj) -> i32 {
    1
}
#[cfg(target_os = "macos")]
fn bundle_resources() {
    use std::os::unix::ffi::OsStrExt;
    let Ok(exe) = std::env::current_exe() else {
        return;
    };
    let Some(contents) = exe.parent().and_then(std::path::Path::parent) else {
        return;
    };
    let share = contents.join("Resources/share");
    let schemas = share.join("glib-2.0/schemas");
    if !schemas.join("gschemas.compiled").is_file() {
        return;
    }
    for (name, path) in [
        (c"XDG_DATA_DIRS", share),
        (c"GSETTINGS_SCHEMA_DIR", schemas),
    ] {
        let value = CString::new(path.as_os_str().as_bytes()).expect("filesystem path without NUL");
        // SAFETY: the application is still single threaded before GTK starts.
        // GLib copies both strings. Standalone Cargo builds use system paths.
        unsafe {
            g_setenv(name.as_ptr(), value.as_ptr(), 1);
        }
    }
}

pub(crate) fn init() -> bool {
    #[cfg(target_os = "macos")]
    bundle_resources();
    // SAFETY: called once on the program's main thread before any widget exists.
    unsafe {
        g_set_prgname(c"skyreader".as_ptr());
        g_set_application_name(c"SkyReader".as_ptr());
        if gtk_init_check() == 0 {
            return false;
        }
        adw_init();
        gtk_window_set_default_icon_name(c"io.github.skyreader.SkyReader".as_ptr());
        g_timeout_add(80, tick, ptr::null_mut());
    }
    true
}
pub(crate) fn iterate() {
    // SAFETY: NULL selects the default main context.
    unsafe {
        g_main_context_iteration(ptr::null_mut(), 1);
    }
}

extern "C" fn signal(_: Obj, data: Obj) {
    // SAFETY: connect stores a boxed Event until the closure is finalized.
    post(unsafe { &*data.cast::<Event>() }.clone());
}
extern "C" fn notify(obj: Obj, _: Obj, data: Obj) {
    signal(obj, data)
}
extern "C" fn release(data: Obj, _: Obj) {
    // SAFETY: called exactly once by GObject for connect's Box::into_raw.
    drop(unsafe { Box::from_raw(data.cast::<Event>()) });
}
extern "C" fn close(_: Obj, _: Obj) -> i32 {
    post(Event::Button("quit"));
    1
}
extern "C" fn key(_: Obj, key: u32, _: u32, state: u32, _: Obj) -> i32 {
    // GDK_META_MASK on macOS, GDK_CONTROL_MASK elsewhere.
    let primary = if cfg!(target_os = "macos") {
        1 << 28
    } else {
        1 << 2
    };
    if state & primary == 0 {
        return 0;
    }
    match key {
        111 => post(Event::Button("open")),
        115 => post(Event::Button("save")),
        119 | 113 => post(Event::Button("quit")),
        _ => return 0,
    }
    1
}
extern "C" fn response(_: Obj, id: Str, _: Obj) {
    // SAFETY: AdwAlertDialog supplies a valid response ID during emission.
    post(Event::Response(
        unsafe { CStr::from_ptr(id) }.to_string_lossy().into_owned(),
    ));
}
extern "C" fn chosen(dialog: Obj, id: i32, _: Obj) {
    // SAFETY: the response signal provides the chooser. get_file and
    // get_path transfer ownership. Copy the native path before freeing it.
    unsafe {
        let mut path = None;
        if id == -3 {
            let file = gtk_file_chooser_get_file(dialog);
            if !file.is_null() {
                let p = g_file_get_path(file);
                if !p.is_null() {
                    let native = CStr::from_ptr(p);
                    #[cfg(unix)]
                    {
                        use std::os::unix::ffi::OsStrExt;
                        path = Some(std::ffi::OsStr::from_bytes(native.to_bytes()).into());
                    }
                    #[cfg(windows)]
                    {
                        // GLib uses UTF-8 filenames on Windows.
                        path = native.to_str().ok().map(PathBuf::from);
                    }
                    g_free(p.cast());
                }
                g_object_unref(file);
            }
        }
        post(Event::File(path));
        g_object_unref(dialog);
    }
}

pub(crate) struct View(Obj);
impl Drop for View {
    fn drop(&mut self) {
        // SAFETY: each View exclusively owns its builder reference.
        unsafe { g_object_unref(self.0) }
    }
}

impl View {
    pub fn new(xml: &str) -> Self {
        // SAFETY: the builder parses our embedded XML synchronously.
        let ptr = unsafe { gtk_builder_new_from_string(xml.as_ptr().cast(), xml.len() as isize) };
        assert!(!ptr.is_null(), "GTK failed to construct the interface");
        Self(ptr)
    }
    fn get(&self, id: &str, ty: &CStr) -> Obj {
        // SAFETY: builder holds its objects for the lifetime of self.
        unsafe {
            let o = gtk_builder_get_object(self.0, c(id).as_ptr());
            assert!(
                !o.is_null() && g_type_check_instance_is_a(o, g_type_from_name(ty.as_ptr())) != 0,
                "Expected {ty:?} for {id}"
            );
            o
        }
    }
    fn window(&self) -> Obj {
        self.get("window", c"GtkWindow")
    }
    pub fn present(&self) {
        let w = self.window();
        // SAFETY: typed instance and matching GTK signal signatures.
        unsafe {
            let keys = gtk_event_controller_key_new();
            g_signal_connect_data(
                keys,
                c"key-pressed".as_ptr(),
                key as *const _,
                ptr::null_mut(),
                None,
                0,
            );
            gtk_widget_add_controller(w, keys);
            g_signal_connect_data(
                w,
                c"close-request".as_ptr(),
                close as *const _,
                ptr::null_mut(),
                None,
                0,
            );
            gtk_window_present(w);
        }
    }
    pub fn destroy(&self) {
        // SAFETY: the builder still holds this GtkWindow.
        unsafe {
            gtk_window_destroy(self.window());
        }
    }
    pub fn page(&self, child: &View) {
        // SAFETY: AdwBin takes its own reference to the widget.
        unsafe {
            adw_bin_set_child(
                self.get("page", c"AdwBin"),
                child.get("content", c"GtkWidget"),
            );
        }
    }
    pub fn logo(&self) {
        const LOGO: &[u8] = include_bytes!("../data/skyreader.png");
        // SAFETY: the input lives for the process. All owned objects are
        // released after the status page retains the texture.
        unsafe {
            let stream = g_memory_input_stream_new_from_data(
                LOGO.as_ptr(),
                LOGO.len() as isize,
                ptr::null_mut(),
            );
            let pixels = gdk_pixbuf_new_from_stream(stream, ptr::null_mut(), ptr::null_mut());
            if !pixels.is_null() {
                let image = gdk_texture_new_for_pixbuf(pixels);
                adw_status_page_set_paintable(self.get("content", c"AdwStatusPage"), image);
                g_object_unref(image);
                g_object_unref(pixels);
            }
            g_object_unref(stream);
        }
    }
    fn connect(&self, id: &str, signal_name: &CStr, ty: &CStr, event: Event) {
        let obj = self.get(id, ty);
        let cb = if signal_name == c"notify::selected" {
            notify as *const ()
        } else {
            signal as *const ()
        };
        let data = Box::into_raw(Box::new(event));
        // SAFETY: callers pair clicked/changed with a two-argument handler,
        // notify with a three-argument one. GObject owns data until release.
        unsafe {
            g_signal_connect_data(
                obj,
                signal_name.as_ptr(),
                cb.cast(),
                data.cast(),
                Some(release),
                0,
            );
        }
    }
    pub fn button(&self, id: &'static str) {
        self.connect(id, c"clicked", c"GtkButton", Event::Button(id));
    }
    pub fn watch_entry(&self, id: &str, event: Event) {
        self.connect(id, c"changed", c"GtkEditable", event);
    }
    pub fn watch_combo(&self, id: &str, event: Event) {
        self.connect(id, c"notify::selected", c"AdwComboRow", event);
    }
    pub fn enable(&self, id: &str, v: bool) {
        // SAFETY: get checks the underlying type for each widget operation.
        unsafe {
            gtk_widget_set_sensitive(self.get(id, c"GtkWidget"), v.into());
        }
    }
    pub fn show(&self, id: &str, v: bool) {
        // SAFETY: the widget is held by the builder.
        unsafe {
            gtk_widget_set_visible(self.get(id, c"GtkWidget"), v.into());
        }
    }
    pub fn label(&self, id: &str, s: &str) {
        // SAFETY: the label copies the string.
        unsafe {
            gtk_label_set_text(self.get(id, c"GtkLabel"), c(s).as_ptr());
        }
    }
    pub fn subtitle(&self, s: &str) {
        // SAFETY: the window title copies the string.
        unsafe {
            adw_window_title_set_subtitle(self.get("title", c"AdwWindowTitle"), c(s).as_ptr());
        }
    }
    pub fn text(&self, id: &str) -> String {
        // SAFETY: GtkEditable returns a borrowed string copied before mutation.
        unsafe {
            CStr::from_ptr(gtk_editable_get_text(self.get(id, c"GtkEditable")))
                .to_string_lossy()
                .into_owned()
        }
    }
    pub fn set_text(&self, id: &str, value: &str) {
        // SAFETY: the editable copies the string.
        unsafe {
            gtk_editable_set_text(self.get(id, c"GtkEditable"), c(value).as_ptr());
        }
    }
    pub fn selected(&self, id: &str) -> usize {
        // SAFETY: the row is held by the builder.
        unsafe { adw_combo_row_get_selected(self.get(id, c"AdwComboRow")) as usize }
    }
    pub fn select(&self, id: &str, i: usize) {
        // SAFETY: the row is held by the builder.
        unsafe {
            adw_combo_row_set_selected(self.get(id, c"AdwComboRow"), i as u32);
        }
    }
    pub fn slot(&self) -> u8 {
        // SAFETY: the dropdown has two fixed entries.
        unsafe { gtk_drop_down_get_selected(self.get("slot", c"GtkDropDown")) as u8 }
    }
    pub fn ask(&self, title: &str, body: &str, choices: &[(&str, &str)]) {
        // SAFETY: the dialog copies strings and its parent owns the presented
        // dialog. The signal has no borrowed Rust state.
        unsafe {
            let d = adw_alert_dialog_new(c(title).as_ptr(), c(body).as_ptr());
            adw_alert_dialog_add_response(d, c"cancel".as_ptr(), c"Cancel".as_ptr());
            adw_alert_dialog_set_close_response(d, c"cancel".as_ptr());
            for &(id, label) in choices {
                let style = if matches!(id, "plain" | "encrypted") {
                    1
                } else {
                    2
                };
                adw_alert_dialog_add_response(d, c(id).as_ptr(), c(label).as_ptr());
                adw_alert_dialog_set_response_appearance(d, c(id).as_ptr(), style);
            }
            g_signal_connect_data(
                d,
                c"response".as_ptr(),
                response as *const _,
                ptr::null_mut(),
                None,
                0,
            );
            adw_dialog_present(d, self.window());
        }
    }
    #[cfg(test)]
    pub fn tab_to(&self, view: &View, id: &str) -> bool {
        let target = view.get(id, c"GtkWidget");
        let window = self.window();
        // SAFETY: focus is borrowed from the live window until the next iteration.
        unsafe {
            for _ in 0..50 {
                let focus = gtk_root_get_focus(window);
                if focus == target
                    || (!focus.is_null() && gtk_widget_is_ancestor(focus, target) != 0)
                {
                    return true;
                }
                if gtk_widget_child_focus(window, 0) == 0 {
                    break;
                }
            }
        }
        false
    }

    #[cfg(test)]
    pub fn dismiss_alert(&self) {
        // SAFETY: the dialog is borrowed from the window for this call.
        unsafe {
            let dialog = adw_window_get_visible_dialog(self.get("window", c"AdwWindow"));
            assert!(!dialog.is_null());
            adw_dialog_close(dialog);
        }
    }

    pub fn choose(&self, save: Option<Encoding>) {
        let title = save.map_or_else(
            || "Open Figure".to_owned(),
            |e| format!("Save {} Figure", e.label()),
        );
        // SAFETY: native chooser carries its original reference until response.
        unsafe {
            let d = gtk_file_chooser_native_new(
                c(&title).as_ptr(),
                self.window(),
                i32::from(save.is_some()),
                ptr::null(),
                ptr::null(),
            );
            if let Some(e) = save {
                gtk_file_chooser_set_current_name(
                    d,
                    c(&format!("figure-{}.bin", e.label().to_lowercase())).as_ptr(),
                );
            }
            g_signal_connect_data(
                d,
                c"response".as_ptr(),
                chosen as *const _,
                ptr::null_mut(),
                None,
                0,
            );
            gtk_native_dialog_set_modal(d, 1);
            gtk_native_dialog_show(d);
        }
    }
}
