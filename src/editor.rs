use crate::{
    catalog::{self, Kind},
    figure::{Error, Field, Figure, LEVELS, level},
    gtk::{Event, View},
};
use Field::*;

struct Input {
    field: Field,
    id: String,
    original: String,
    keys: Vec<String>,
}

impl Input {
    fn value(&self, view: &View) -> String {
        if self.keys.is_empty() {
            view.text(&self.id)
        } else {
            self.keys
                .get(view.selected(&self.id))
                .unwrap_or(&self.original)
                .clone()
        }
    }

    fn set(&self, view: &View, value: &str) {
        if self.keys.is_empty() {
            view.set_text(&self.id, value);
        } else if let Some(i) = self.keys.iter().position(|k| k == value) {
            view.select(&self.id, i);
        }
    }
}

fn escape(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}
fn combo(id: &str, title: &str, items: &str, search: bool) -> String {
    format!(
        r#"<child><object class="AdwComboRow" id="{id}">
        <property name="title">{title}</property>
        <property name="enable-search">{search}</property>
        <property name="use-subtitle">{search}</property>
        <property name="model"><object class="GtkStringList"><items>{items}</items></object></property>
        </object></child>"#
    )
}
fn group(title: &str, children: &str) -> String {
    format!(
        r#"<child><object class="AdwPreferencesGroup"><property name="title">{title}</property>{children}</object></child>"#
    )
}
fn button(id: &str, title: &str) -> String {
    format!(
        r#"<child><object class="GtkButton" id="{id}"><property name="label">{title}</property><property name="halign">center</property></object></child>"#
    )
}
fn info(title: &str, description: &str) -> String {
    format!(
        r#"<child><object class="AdwActionRow"><property name="title">{title}</property>
        <property name="subtitle">{description}</property><property name="subtitle-selectable">true</property></object></child>"#
    )
}

struct Form<'a> {
    figure: &'a Figure,
    fields: Vec<Input>,
    rows: String,
    body: String,
}

impl Form<'_> {
    fn entry(&mut self, field: Field, title: &str) {
        let id = format!("input{}", self.fields.len());
        let purpose = if matches!(field, Nickname | VillainName(_)) {
            "free-form"
        } else {
            "digits"
        };
        self.rows += &format!(
            r#"<child><object class="AdwEntryRow" id="{id}">
            <property name="title">{title}</property><property name="input-purpose">{purpose}</property>
            </object></child>"#
        );
        self.fields.push(Input {
            field,
            id,
            original: self.figure.value(field),
            keys: vec![],
        });
    }
    fn choices(
        &mut self,
        field: Field,
        title: &str,
        options: impl IntoIterator<Item = (String, String)>,
    ) {
        let id = format!("input{}", self.fields.len());
        let original = self.figure.value(field);
        let mut keys = vec![];
        let mut items = String::new();
        for (key, name) in options {
            keys.push(key);
            items += &format!("<item>{}</item>", escape(&name));
        }
        if !keys.contains(&original) {
            keys.push(original.clone());
            items += &format!("<item>Unrecognized ({original})</item>");
        }
        self.rows += &combo(&id, title, &items, keys.len() > 12);
        self.fields.push(Input {
            field,
            id,
            original,
            keys,
        });
    }
    fn list(&mut self, field: Field, title: &str, labels: &[&str]) {
        self.choices(
            field,
            title,
            labels
                .iter()
                .enumerate()
                .map(|(i, name)| (i.to_string(), name.to_string())),
        );
    }
    fn table(&mut self, field: Field, title: &str, data: &'static str) {
        self.choices(
            field,
            title,
            catalog::options(data)
                .filter(|(i, _)| field == Hat || *i <= 255)
                .map(|(i, n)| (i.to_string(), format!("{n}  ·  {i}"))),
        );
    }
    fn finish_group(&mut self, title: &str) {
        self.body += &group(title, &self.rows);
        self.rows.clear();
    }
    fn character(&mut self) {
        self.entry(Nickname, "Nickname · up to 15 UTF-16 units");
        self.table(Hat, "Hat", catalog::HATS);
        self.list(Path, "Fairy path · level 10+", &["None", "Left", "Right"]);
        self.finish_group("Appearance and skills");
        let levels = (1..=20)
            .map(|i| format!("<item>{i}</item>"))
            .collect::<String>();
        self.rows += &combo("level", "Level", &levels, false);
        self.entry(Experience, "Experience · 0–197500");
        self.entry(Gold, "Gold · 0–65000");
        self.entry(Hero, "Hero points · 0–100");
        self.entry(Challenges, "Heroic challenges · 0–4294967295");
        self.finish_group("Progress");
        self.body += &button("reset", "Reset progress…");
    }
    fn trap(&mut self) {
        self.entry(Count, "Villains captured · 0–6");
        self.list(Variant, "Primary variant", &["Off", "On"]);
        self.finish_group("Trap");
        for i in 0..6 {
            self.table(Villain(i, 0), "Villain", catalog::VILLAINS);
            self.entry(VillainName(i), "Nickname · up to 15 UTF-16 units");
            self.list(Villain(i, 1), "Evolved", &["No", "Yes"]);
            self.table(Villain(i, 2), "Hat", catalog::HATS);
            self.table(Villain(i, 3), "Trinket", catalog::TRINKETS);
            self.finish_group(&format!("Slot {}", i + 1));
        }
    }
    fn vehicle(&mut self) {
        self.entry(Gearbits, "Gearbits · 0–33000");
        for (i, title) in ["Decoration", "Topper", "Neon", "Shout"].iter().enumerate() {
            self.table(Accessory(i), title, catalog::ACCESSORIES[i]);
        }
        self.finish_group("Vehicle");
    }
    fn details(&mut self) {
        let f = self.figure;
        if f.editable() && f.kind() != Kind::Trap {
            self.list(
                System,
                "System",
                &[
                    "Wii", "Xbox 360", "PS3", "PC", "3DS", "Wii U", "Xbox One", "PS4", "Tablet",
                ],
            );
        }
        if f.id().changeable() {
            let mut list: Vec<_> = catalog::FIGURES
                .iter()
                .filter(|(id, _)| id.changeable())
                .map(|(id, name)| (id.to_string(), format!("{name} · {} · {id}", id.game())))
                .collect();
            list.sort_by(|x, y| x.1.cmp(&y.1));
            self.choices(Identity, "Character and variant · files only", list);
            self.rows += &combo(
                "serial",
                "Serial in saved file",
                "<item>Keep original</item><item>Randomize</item>",
                false,
            );
        }
        let id = f.id();
        self.rows += &info(
            "Figure ID and variant",
            &format!("{} (0x{:04X})   /   {} (0x{:04X})", id.0, id.0, id.1, id.1),
        );
        self.rows += &info("Serial number", &f.serial());
        self.rows += &info("Web code", &f.web_code());
        self.finish_group("Figure details");
        self.rows += &info(
            "Header and serial",
            if f.header_valid() {
                "Valid"
            } else {
                "Check failed"
            },
        );
        for index in 0..2 {
            let parts: Vec<_> = f
                .checks(index)
                .iter()
                .enumerate()
                .map(|(i, ok)| format!("CRC {}  {}", i + 1, if *ok { "✓" } else { "failed" }))
                .collect();
            let active = if index == f.active() {
                " · active"
            } else {
                ""
            };
            self.rows += &info(
                &format!(
                    "Area {} · sequence {}{active}",
                    ["A", "B"][index],
                    f.counter(index)
                ),
                &parts.join("     "),
            );
        }
        self.finish_group("Source checksums");
        if !f.valid() && f.editable() {
            self.body += &button("repair", "Repair checksums…");
        }
    }
}

pub(crate) struct Editor {
    pub view: View,
    pub source: Figure,
    fields: Vec<Input>,
    repair: bool,
    last_level: usize,
}

impl Editor {
    pub fn new(source: Figure) -> Self {
        let id = source.id();
        let name = escape(id.name().unwrap_or("Unknown figure"));
        let kind = source.kind();
        let mut form = Form {
            figure: &source,
            rows: String::new(),
            body: String::new(),
            fields: vec![],
        };
        let message = if !source.editable() {
            "Inspection only · Save As keeps the original data."
        } else if !source.valid() {
            "Some source checks failed. Review both areas below before saving."
        } else {
            ""
        };
        if source.editable() {
            match kind {
                Kind::Character => form.character(),
                Kind::Trap => form.trap(),
                Kind::Vehicle => form.vehicle(),
                _ => {}
            }
        }
        form.details();
        let summary = format!(
            "{}    ·    {}    ·    {}",
            id.game(),
            kind.label(),
            source.encoding.label()
        );
        let warning = if message.is_empty() {
            String::new()
        } else {
            format!(
                r#"<child><object class="GtkLabel">
            <property name="label">{message}</property><property name="wrap">true</property><style><class name="warning"/></style></object></child>"#
            )
        };
        let page = format!(
            r#"<interface><object class="GtkScrolledWindow" id="content">
        <property name="hscrollbar-policy">never</property>
        <child><object class="AdwClamp"><property name="maximum-size">600</property>
        <property name="child"><object class="GtkBox">
        <property name="orientation">vertical</property><property name="spacing">20</property>
        <property name="margin-start">18</property><property name="margin-end">18</property>
        <property name="margin-bottom">28</property><property name="margin-top">14</property>
        <child><object class="GtkBox"><property name="orientation">vertical</property><property name="spacing">5</property>
        <child><object class="GtkLabel"><property name="label">{name}</property><property name="wrap">true</property>
        <property name="xalign">0</property><style><class name="title-1"/></style></object></child>
        <child><object class="GtkLabel"><property name="label">{summary}</property><property name="wrap">true</property>
        <property name="xalign">0</property><style><class name="dim-label"/></style></object></child></object></child>
        {warning}{}</object></property></object></child></object></interface>"#,
            form.body
        );
        let view = View::new(&page);
        let fields = form.fields;
        let mut last_level = 0;
        for input in &fields {
            input.set(&view, &input.original);
            if input.keys.is_empty() {
                view.watch_entry(
                    &input.id,
                    if input.field == Experience {
                        Event::Experience
                    } else {
                        Event::Edited
                    },
                )
            } else {
                view.watch_combo(&input.id, Event::Edited)
            }
            if input.field == Experience {
                last_level = level(input.original.parse().unwrap_or_default());
                view.select("level", last_level - 1);
                view.watch_combo("level", Event::Level);
                view.button("reset");
            }
        }
        if source.editable() && id.changeable() {
            view.watch_combo("serial", Event::Edited);
        }
        if source.editable() && !source.valid() {
            view.button("repair");
        }
        Self {
            source,
            fields,
            view,
            repair: false,
            last_level,
        }
    }

    pub fn reset(&self) {
        for input in &self.fields {
            if matches!(
                input.field,
                Gold | Hero | Experience | Challenges | Path | Hat
            ) {
                input.set(&self.view, "0");
            }
        }
    }
    pub fn repair(&mut self) {
        self.repair = true;
        self.view.enable("repair", false);
    }
    pub fn sync_level(&mut self, from_level: bool) {
        let Some(xp) = self.fields.iter().find(|f| f.field == Experience) else {
            return;
        };
        if from_level {
            let lvl = self.view.selected("level") + 1;
            if self.last_level != lvl {
                self.last_level = lvl;
                xp.set(&self.view, &LEVELS[lvl - 1].to_string());
            }
        } else if let Ok(value) = xp.value(&self.view).parse() {
            self.last_level = level(value);
            self.view.select("level", self.last_level - 1);
        }
    }
    pub fn randomize(&self) -> bool {
        self.source.editable() && self.source.id().changeable() && self.view.selected("serial") == 1
    }
    pub fn dirty(&self) -> bool {
        self.randomize()
            || self.repair
            || self
                .fields
                .iter()
                .any(|f| f.value(&self.view) != f.original)
    }
    pub fn candidate(&self) -> Result<Figure, Error> {
        let edits: Vec<_> = self
            .fields
            .iter()
            .map(|f| (f, f.value(&self.view)))
            .filter(|(f, v)| f.original != *v)
            .collect();
        let changes: Vec<_> = edits.iter().map(|(f, v)| (f.field, v.as_str())).collect();
        self.source.apply(&changes, self.repair)
    }
}
