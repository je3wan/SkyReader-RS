#![cfg_attr(all(windows, not(test)), windows_subsystem = "windows")]
mod catalog;
mod checksum;
mod codec;
mod editor;
mod figure;
mod files;
mod gtk;
mod portal;
#[cfg_attr(target_os = "linux", path = "linux.rs")]
#[cfg_attr(any(windows, target_os = "macos"), path = "hidapi.rs")]
mod usb;
use editor::Editor;
use figure::{Encoding, Figure};
use gtk::{Event, View};
use portal::Device;
use std::{
    path::PathBuf,
    sync::mpsc::{self, Receiver},
    thread,
    time::Duration,
};

enum Completed {
    Document(Box<Figure>, String),
    Read(Device, Box<Figure>, u8),
    Written(Device),
    Rainbow(Device),
}

type Task = Receiver<files::Result<Completed>>;

#[derive(Default)]
enum Dialog {
    #[default]
    None,
    Discard(&'static str),
    Export,
    Choose(Option<Encoding>),
    Reset,
    Repair,
    Write(Device, u8),
}

struct App {
    window: View,
    editor: Option<Editor>,
    name: String,
    device: Option<Device>,
    dialog: Dialog,
    task: Option<Task>,
    running: bool,
}

impl App {
    fn new() -> Self {
        let xml = include_str!("window.ui");
        #[cfg(target_os = "macos")]
        let window = View::new(&xml.replace("Ctrl+", "⌘"));
        #[cfg(not(target_os = "macos"))]
        let window = View::new(xml);
        for id in ["open", "clear", "undo", "save", "read", "write", "rainbow"] {
            window.button(id);
        }
        let mut app = Self {
            window,
            editor: None,
            name: String::new(),
            device: None,
            dialog: Dialog::None,
            task: None,
            running: true,
        };
        app.clear();
        app
    }
    fn clear(&mut self) {
        let page = View::new(include_str!("empty.ui"));
        page.button("start");
        page.logo();
        self.window.page(&page);
        self.editor = None;
        self.name.clear();
        self.status("");
        self.refresh();
    }
    fn set_document(&mut self, f: Figure, name: String) {
        let editor = Editor::new(f);
        self.window.page(&editor.view);
        self.editor = Some(editor);
        self.name = name;
        self.refresh();
    }
    fn status(&self, s: &str) {
        self.window.label("status", s);
        self.window.show("status", !s.is_empty());
    }
    fn dirty(&self) -> bool {
        self.editor.as_ref().is_some_and(Editor::dirty)
    }
    fn refresh(&self) {
        let w = &self.window;
        let idle = self.task.is_none();
        let connected = self.device.is_some();
        let loaded = self.editor.is_some();
        let dirty = self.dirty();
        let writable = connected
            && self.editor.as_ref().is_some_and(|e| {
                !e.randomize()
                    && e.source.editable()
                    && e.source.header_valid()
                    && e.candidate()
                        .is_ok_and(|f| f.id() == e.source.id() && f.valid())
            });
        w.show("clear", loaded);
        w.show("undo", dirty);
        w.show("save", loaded);
        w.enable("save", idle && loaded);
        w.enable("undo", idle && dirty);
        for id in ["open", "page", "clear"] {
            w.enable(id, idle);
        }
        w.show("rainbow", connected);
        for id in ["slot", "read", "rainbow"] {
            w.enable(id, idle && connected);
        }
        w.enable("write", idle && connected && writable);
        w.label(
            "connection",
            if connected {
                "Portal connected"
            } else {
                "No portal connected"
            },
        );
        let subtitle = if dirty {
            format!("Unsaved edits  ·  {}", self.name)
        } else {
            self.name.clone()
        };
        w.subtitle(&subtitle);
    }
    fn start(
        &mut self,
        status: &str,
        work: impl FnOnce() -> files::Result<Completed> + Send + 'static,
    ) {
        let (tx, rx) = mpsc::channel();
        self.task = Some(rx);
        self.status(status);
        self.refresh();
        thread::spawn(move || {
            let _ = tx.send(work());
        });
    }
    fn poll(&mut self) {
        let Some(rx) = &self.task else { return };
        let result = match rx.try_recv() {
            Ok(result) => result,
            Err(mpsc::TryRecvError::Empty) => return,
            Err(mpsc::TryRecvError::Disconnected) => {
                Err("The background task ended unexpectedly.".into())
            }
        };
        self.task = None;
        match result {
            Ok(Completed::Document(f, name)) => {
                self.set_document(*f, name);
                self.status("");
            }
            Ok(Completed::Read(device, figure, slot)) if Some(&device) == self.device.as_ref() => {
                self.set_document(*figure, format!("Portal · Slot {}", slot + 1));
                self.status("");
            }
            Ok(Completed::Rainbow(device)) if Some(&device) == self.device.as_ref() => {
                self.status("")
            }
            Ok(Completed::Written(device)) if Some(&device) == self.device.as_ref() => {
                self.status("Figure written and verified. Save As keeps a separate file backup.")
            }
            Ok(_) => self.status("Portal connection changed. Read the figure again."),
            Err(e) => self.status(&e.to_string()),
        }
        self.refresh();
    }
    fn file(&mut self, path: PathBuf, mode: Option<Encoding>) {
        let name = path
            .file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .into_owned();
        if let Some(encoding) = mode {
            let Some(editor) = &self.editor else { return };
            let mut figure = match editor.candidate() {
                Ok(f) => f,
                Err(e) => return self.status(&e.to_string()),
            };
            let randomize = editor.randomize();
            self.start("Saving backup…", move || {
                if randomize {
                    figure.set_serial(codec::random_serial()?)?;
                }
                let data = figure.encode(encoding)?;
                files::save(&path, &data)?;
                figure.encoding = encoding;
                Ok(Completed::Document(Box::new(figure), name))
            });
        } else {
            self.start("Opening figure…", move || {
                Ok(Completed::Document(Box::new(files::load(&path)?), name))
            });
        }
    }
    fn activate(&mut self, id: &'static str, confirmed: bool) {
        if self.task.is_some() || !matches!(self.dialog, Dialog::None) {
            return;
        }
        if !confirmed && self.dirty() && matches!(id, "open" | "clear" | "quit" | "read" | "undo") {
            self.dialog = Dialog::Discard(id);
            self.window.ask(
                "Discard unsaved edits?",
                "Save a backup first if you want to keep your changes.",
                &[("discard", "Discard")],
            );
            return;
        }
        match id {
            "quit" => self.running = false,
            "clear" => self.clear(),
            "undo" => {
                if let Some(e) = &self.editor {
                    self.set_document(e.source.clone(), self.name.clone());
                    self.status("");
                }
            }
            "start" | "open" => {
                self.dialog = Dialog::Choose(None);
                self.window.choose(None);
            }
            "save" => {
                if let Some(e) = &self.editor {
                    if let Err(err) = e.candidate() {
                        self.status(&err.to_string());
                        return;
                    }
                    self.dialog = Dialog::Export;
                    let prompt = if e.randomize() {
                        "This file will have a new serial number. Keep the original backup for restoring your figure."
                    } else {
                        "Choose the file format. Saving a backup leaves the physical figure untouched."
                    };
                    self.window.ask(
                        "Save a backup",
                        prompt,
                        &[("plain", "Decrypted"), ("encrypted", "Encrypted")],
                    );
                }
            }
            "repair" => {
                self.dialog = Dialog::Repair;
                self.window.ask(
                    "Repair checksums?",
                    "Recalculate checksums for both areas. This cannot restore lost data.",
                    &[("repair", "Repair")],
                );
            }
            "reset" => {
                self.dialog = Dialog::Reset;
                self.window.ask(
                    "Reset progress?",
                    "Clear experience, gold, hat, challenges, fairy path and hero points. You can revert before saving.",
                    &[("reset","Reset")],
                );
            }
            "rainbow" => {
                if let Some(device) = self.device.clone() {
                    self.start("Cycling portal lights…", move || {
                        device.rainbow()?;
                        Ok(Completed::Rainbow(device))
                    });
                }
            }
            "read" => {
                if let Some(device) = self.device.clone() {
                    let slot = self.window.slot();
                    self.start("Reading figure…", move || {
                        let data = portal::read(&mut device.open(slot)?)?;
                        if portal::detect().as_ref() != Some(&device) {
                            return Err("Portal disconnected.".into());
                        }
                        Ok(Completed::Read(
                            device,
                            Box::new(Figure::open(&data)?),
                            slot,
                        ))
                    });
                }
            }
            "write" => {
                if let (Some(e), Some(device)) = (&self.editor, self.device.clone()) {
                    let slot = self.window.slot();
                    self.dialog = Dialog::Write(device, slot);
                    let name = e.source.id().name().unwrap_or("the figure");
                    let serial = e.source.serial();
                    self.window.ask(
                        &format!("Write to slot {}?",slot+1),
                        &format!("This replaces saved data on {name} ({serial}). Keep a backup and leave the figure on the portal until verification finishes."),
                        &[("write","Write Figure")],
                    );
                }
            }
            _ => {}
        }
    }
    fn respond(&mut self, response: &str) {
        let dialog = std::mem::take(&mut self.dialog);
        match (dialog, response) {
            (Dialog::Discard(id), "discard") => self.activate(id, true),
            (Dialog::Export, "encrypted" | "plain") => {
                let mode = Some(if response == "plain" {
                    Encoding::Plain
                } else {
                    Encoding::Encrypted
                });
                self.dialog = Dialog::Choose(mode);
                self.window.choose(mode);
            }
            (Dialog::Reset, "reset") => {
                if let Some(e) = &self.editor {
                    e.reset();
                }
            }
            (Dialog::Repair, "repair") => {
                if let Some(e) = &mut self.editor {
                    e.repair();
                    self.status("Checksum repair pending.");
                }
            }
            (Dialog::Write(device, slot), "write") => {
                if self.device.as_ref() != Some(&device) {
                    self.status("Portal disconnected.");
                    return;
                }
                let Some(e) = &self.editor else { return };
                let Ok(f) = e.candidate() else { return };
                if e.randomize()
                    || !f.editable()
                    || !f.valid()
                    || !e.source.header_valid()
                    || f.id() != e.source.id()
                {
                    self.status("Cannot write this figure.");
                    return;
                }
                self.start(
                    "Writing and verifying… Keep the figure in place.",
                    move || {
                        let data = f.encode(Encoding::Encrypted)?;
                        let mut hid = device.open(slot)?;
                        portal::write(&mut hid, &data, f.active())
                            .map_err(|e| format!("Write incomplete. {e}"))?;
                        if portal::detect().as_ref() != Some(&device) {
                            return Err("Portal disconnected. Check the figure.".into());
                        }
                        Ok(Completed::Written(device))
                    },
                );
            }
            _ => {}
        }
        self.refresh();
    }
    fn event(&mut self, event: Event) {
        match event {
            Event::Button(id) => self.activate(id, false),
            Event::Response(response) => self.respond(&response),
            Event::File(path) => {
                if let (Dialog::Choose(mode), Some(path)) = (std::mem::take(&mut self.dialog), path)
                {
                    self.file(path, mode);
                }
            }
            Event::Level | Event::Experience | Event::Edited => {
                if let Some(editor) = &mut self.editor {
                    if !matches!(event, Event::Edited) {
                        editor.sync_level(matches!(event, Event::Level));
                    }
                    let error = editor.candidate().err();
                    self.status(&error.map(|e| e.to_string()).unwrap_or_default());
                    self.refresh();
                }
            }
        }
    }
}

// Exercise the packaged GTK runtime on the platform main thread, without USB.
fn smoke_test(mut app: App) -> files::Result<()> {
    let mut data = [0; 1024];
    data[16] = 16;
    checksum::seal(&mut data, catalog::Kind::Character);
    let encrypted = Figure::open(&data)?.encode(Encoding::Encrypted)?;
    app.set_document(Figure::open(&encrypted)?, "Smoke test".into());
    let _ = codec::random_serial()?;
    for _ in 0..15 {
        gtk::iterate();
    }
    app.window.destroy();
    Ok(())
}

fn main() -> std::process::ExitCode {
    if !gtk::init() {
        eprintln!("SkyReader needs a graphical desktop.");
        return std::process::ExitCode::FAILURE;
    }
    let mut app = App::new();
    app.window.present();
    if let Some(path) = std::env::args_os().nth(1) {
        if path == "--smoke-test" {
            return match smoke_test(app) {
                Ok(()) => std::process::ExitCode::SUCCESS,
                Err(err) => {
                    eprintln!("{err}");
                    std::process::ExitCode::FAILURE
                }
            };
        }
        app.file(path.into(), None);
    }
    let (tx, rx) = mpsc::channel();
    thread::spawn(move || {
        let mut previous = None;
        loop {
            let device = portal::detect();
            if previous != device {
                if tx.send(device.clone()).is_err() {
                    break;
                }
                previous = device;
            }
            thread::sleep(Duration::from_millis(800));
        }
    });
    while app.running {
        gtk::iterate();
        while let Some(event) = gtk::next() {
            app.event(event);
        }
        while let Ok(device) = rx.try_recv() {
            app.device = device;
            app.refresh();
        }
        app.poll();
    }
    app.window.destroy();
    std::process::ExitCode::SUCCESS
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{catalog::Kind, figure::Field};
    use std::{fs, time::Instant};

    fn drain(app: &mut App) {
        while let Some(event) = gtk::next() {
            app.event(event);
        }
    }

    fn finish(app: &mut App) {
        let start = Instant::now();
        while app.task.is_some() {
            assert!(start.elapsed() < Duration::from_secs(5), "worker stalled");
            gtk::iterate();
            drain(app);
            app.poll();
        }
    }

    #[test]
    #[ignore = "requires a graphical desktop"]
    fn gtk_edit_save_reopen_and_recover() {
        assert!(gtk::init());
        let unique = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir = std::env::temp_dir().join(format!(
            "skyreader-gui-test-{}-{unique}",
            std::process::id()
        ));
        fs::create_dir(&dir).unwrap();
        let mut bytes = [0; 1024];
        bytes[16] = 16;
        checksum::seal(&mut bytes, Kind::Character);
        let path = dir.join("sample.bin");
        fs::write(&path, bytes).unwrap();
        let mut app = App::new();
        app.window.present();
        app.file(path, None);
        finish(&mut app);
        let view = &app.editor.as_ref().unwrap().view;
        for _ in 0..25 {
            gtk::iterate();
        }
        assert!(app.window.tab_to(view, "input0"));
        assert!(app.window.tab_to(view, "input1"));
        assert!(app.window.tab_to(view, "level"));
        view.set_text("input0", "七🌱seven");
        view.select("level", 19);
        drain(&mut app);
        assert!(app.dirty());
        let check = |app: &App| {
            let f = app.editor.as_ref().unwrap().candidate().unwrap();
            assert_eq!(f.value(Field::Nickname), "七🌱seven");
            assert_eq!(f.value(Field::Experience), "197500");
        };
        check(&app);
        let bad = dir.join("bad.bin");
        fs::write(&bad, [0; 2048]).unwrap();
        app.file(bad, None);
        finish(&mut app);
        assert!(app.dirty());
        check(&app);
        app.file(dir.join("missing/fail.bin"), Some(Encoding::Plain));
        finish(&mut app);
        assert!(app.dirty());
        check(&app);
        let stale = Figure::open(&bytes).unwrap();
        app.start("Stale reply", move || {
            Ok(Completed::Read(Device::fake(), Box::new(stale), 0))
        });
        finish(&mut app);
        assert!(app.dirty());
        check(&app);
        app.start("Simulated unplug", || Err("Device removed".into()));
        finish(&mut app);
        assert!(app.dirty());
        check(&app);
        let backup = dir.join("saved.bin");
        app.file(backup.clone(), Some(Encoding::Encrypted));
        finish(&mut app);
        assert!(!app.dirty());
        app.clear();
        app.file(backup, None);
        finish(&mut app);
        check(&app);
        app.editor
            .as_ref()
            .unwrap()
            .view
            .set_text("input3", "12000");
        drain(&mut app);
        assert_eq!(app.editor.as_ref().unwrap().view.selected("level"), 5);
        assert_eq!(app.editor.as_ref().unwrap().view.text("input3"), "12000");
        app.activate("save", false);
        assert!(matches!(app.dialog, Dialog::Export));
        for _ in 0..15 {
            gtk::iterate();
        }
        app.window.dismiss_alert();
        for _ in 0..50 {
            gtk::iterate();
            drain(&mut app);
            if matches!(app.dialog, Dialog::None) {
                break;
            }
        }
        assert!(matches!(app.dialog, Dialog::None));
        assert!(app.dirty());
        app.window.destroy();
        fs::remove_dir_all(dir).unwrap();
    }
}
