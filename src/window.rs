//! The window: a History tab with past dictations and their recordings, a Dictionary tab with
//! words to replace, and a Settings tab to check it's running, pick a model
//! (local or cloud), set up cleanup and cloud keys, a shortcut, and start at
//! login.
//! Closing it leaves simplvoice running in the background.

use adw::prelude::*;
use gtk::{gdk, gio, glib};
use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};

use crate::app::Controller;
use crate::dictionary;
use crate::history::Entry;
use crate::{autostart, bubble, cloud, models, shortcut};

pub fn build(app: &adw::Application, controller: &Rc<Controller>) -> adw::ApplicationWindow {
    let window = adw::ApplicationWindow::builder()
        .application(app)
        .title("simplvoice")
        .default_width(600)
        .default_height(760)
        .build();
    let toasts = adw::ToastOverlay::new();
    let stack = adw::ViewStack::new();
    toasts.set_child(Some(&stack));
    let header = adw::HeaderBar::new();
    header.set_title_widget(Some(
        &adw::ViewSwitcher::builder()
            .stack(&stack)
            .policy(adw::ViewSwitcherPolicy::Wide)
            .build(),
    ));
    let toolbar = adw::ToolbarView::new();
    toolbar.add_top_bar(&header);
    toolbar.set_content(Some(&toasts));
    window.set_content(Some(&toolbar));

    let history = HistoryPage::new(&window, controller, &toasts);
    header.pack_end(&history.clear);
    stack.add_titled_with_icon(
        &history.widget,
        Some("history"),
        "History",
        "document-open-recent-symbolic",
    );

    let dictionary = DictionaryPage::new(&window, controller, &toasts);
    stack.add_titled_with_icon(
        &dictionary.page,
        Some("dictionary"),
        "Dictionary",
        "accessories-dictionary-symbolic",
    );

    let page = adw::PreferencesPage::new();
    stack.add_titled_with_icon(
        &page,
        Some("settings"),
        "Settings",
        "emblem-system-symbolic",
    );
    let status = status_group();
    let models = ModelsGroup::new(controller);
    let cleanup = CleanupGroup::new(&window, controller);
    let cloud = CloudGroup::new(controller);
    let shortcut = ShortcutGroup::new(&window, &toasts);
    let history_switch = history_group(controller);
    page.add(&status.group);
    page.add(&models.group);
    page.add(&cleanup.group);
    page.add(&cloud.group);
    page.add(&shortcut.group);
    page.add(&history_switch.group);
    page.add(&bubble_group(&toasts));
    page.add(&startup_group(&toasts));

    // Without a model there's nothing to dictate with, so start in Settings.
    if !controller.has_model() {
        stack.set_visible_child_name("settings");
    }
    stack.connect_visible_child_name_notify({
        let history = history.clone();
        move |stack| history.on_shown(stack)
    });
    history.on_shown(&stack);

    let refresh = {
        let controller = Rc::downgrade(controller);
        let window = window.downgrade();
        move || {
            let (Some(controller), Some(_)) = (controller.upgrade(), window.upgrade()) else {
                return;
            };
            status.row.set_subtitle(&controller.status_text());
            models.refresh(&controller);
            cleanup.refresh(&controller);
            cloud.refresh(&controller);
            history.refresh(&controller);
            dictionary.refresh(&controller);
            history_switch.row.set_active(controller.history_enabled());
            for error in controller.take_errors() {
                toasts.add_toast(adw::Toast::new(&error));
            }
        }
    };
    refresh();
    controller.set_listener(Some(Box::new(refresh)));
    window.connect_close_request({
        let controller = Rc::downgrade(controller);
        move |_| {
            if let Some(c) = controller.upgrade() {
                c.set_listener(None);
            }
            glib::Propagation::Proceed
        }
    });
    window
}

/// Recordings over this many bytes get a warning: about 40 hours.
const SPACE_WARNING: u64 = 5_000_000_000;

/// Past dictations, newest first, grouped by day: each one's text, or its
/// recording to transcribe again if it wasn't transcribed.
struct HistoryPage {
    widget: gtk::Box,
    /// Shown when history is off but old entries are still kept.
    banner: adw::Banner,
    /// Shown when recordings take more than [`SPACE_WARNING`].
    space_banner: adw::Banner,
    /// The space recordings take, with a button to free it up.
    space: adw::PreferencesGroup,
    space_row: adw::ActionRow,
    /// "empty" or "list".
    content: gtk::Stack,
    empty: adw::StatusPage,
    turn_on: gtk::Button,
    list: adw::PreferencesPage,
    groups: RefCell<Vec<adw::PreferencesGroup>>,
    /// Header bar button, shown only on this tab and when there's history.
    clear: gtk::Button,
    shown: Cell<bool>,
    has_entries: Cell<bool>,
    /// The controller's history revision the list was built from.
    rev: Cell<Option<u64>>,
    window: glib::WeakRef<adw::ApplicationWindow>,
    toasts: adw::ToastOverlay,
    controller: Weak<Controller>,
}

impl HistoryPage {
    fn new(
        window: &adw::ApplicationWindow,
        controller: &Rc<Controller>,
        toasts: &adw::ToastOverlay,
    ) -> Rc<Self> {
        let banner = adw::Banner::builder()
            .title("History is off. New dictations aren't saved.")
            .button_label("Turn on")
            .build();
        let turn_on = gtk::Button::builder()
            .label("Turn on history")
            .halign(gtk::Align::Center)
            .css_classes(["pill", "suggested-action"])
            .build();
        let empty = adw::StatusPage::builder()
            .icon_name("document-open-recent-symbolic")
            .vexpand(true)
            .build();
        empty.set_child(Some(&turn_on));
        let space_banner = adw::Banner::builder().button_label("Free up space").build();
        let space_row = adw::ActionRow::builder()
            .title("Recordings")
            .css_classes(["property"])
            .build();
        let free_up = gtk::Button::builder()
            .label("Free up space")
            .valign(gtk::Align::Center)
            .build();
        space_row.add_suffix(&free_up);
        let space = adw::PreferencesGroup::new();
        space.add(&space_row);
        let list = adw::PreferencesPage::new();
        list.add(&space);
        let content = gtk::Stack::builder().vexpand(true).build();
        content.add_named(&empty, Some("empty"));
        content.add_named(&list, Some("list"));
        let widget = gtk::Box::new(gtk::Orientation::Vertical, 0);
        widget.append(&banner);
        widget.append(&space_banner);
        widget.append(&content);
        let clear = gtk::Button::builder()
            .icon_name("user-trash-symbolic")
            .tooltip_text("Clear history")
            .visible(false)
            .build();

        let page = Rc::new(Self {
            widget,
            banner,
            space_banner,
            space,
            space_row,
            content,
            empty,
            turn_on,
            list,
            groups: RefCell::default(),
            clear,
            shown: Cell::new(false),
            has_entries: Cell::new(false),
            rev: Cell::new(None),
            window: window.downgrade(),
            toasts: toasts.clone(),
            controller: Rc::downgrade(controller),
        });
        let turn_on = {
            let weak = page.controller.clone();
            move || {
                if let Some(c) = weak.upgrade() {
                    c.set_history_enabled(true);
                }
            }
        };
        page.banner.connect_button_clicked({
            let turn_on = turn_on.clone();
            move |_| turn_on()
        });
        page.turn_on.connect_clicked(move |_| turn_on());
        let free_up_space = {
            let page = Rc::downgrade(&page);
            move || {
                if let Some(page) = page.upgrade() {
                    page.confirm_free_up_space();
                }
            }
        };
        page.space_banner.connect_button_clicked({
            let free_up_space = free_up_space.clone();
            move |_| free_up_space()
        });
        free_up.connect_clicked(move |_| free_up_space());
        page.clear.connect_clicked({
            let page = Rc::downgrade(&page);
            move |_| {
                if let Some(page) = page.upgrade() {
                    page.confirm_clear();
                }
            }
        });
        page
    }

    fn on_shown(&self, stack: &adw::ViewStack) {
        self.shown
            .set(stack.visible_child_name().as_deref() == Some("history"));
        self.update_clear();
    }

    fn update_clear(&self) {
        self.clear
            .set_visible(self.shown.get() && self.has_entries.get());
    }

    fn refresh(self: &Rc<Self>, controller: &Controller) {
        let rev = controller.history_rev();
        if self.rev.replace(Some(rev)) == Some(rev) {
            return;
        }
        let enabled = controller.history_enabled();
        let entries = controller.history();
        self.has_entries.set(!entries.is_empty());
        self.update_clear();
        self.banner.set_revealed(!enabled && !entries.is_empty());
        let size = controller.recordings_size();
        let size_text = glib::format_size(size);
        self.space.set_visible(size > 0);
        self.space_row.set_subtitle(&size_text);
        self.space_banner.set_title(&format!(
            "Recordings are using {size_text}. Free up space by deleting old ones."
        ));
        self.space_banner.set_revealed(size > SPACE_WARNING);

        for group in self.groups.borrow_mut().drain(..) {
            self.list.remove(&group);
        }
        if entries.is_empty() {
            if enabled {
                self.empty.set_title("No dictations yet");
                self.empty.set_description(Some(
                    "Press your shortcut, speak, and press it again. What you say shows up here.",
                ));
            } else {
                self.empty.set_title("History is off");
                self.empty.set_description(Some(
                    "Turn it on to keep what you dictate on this computer.",
                ));
            }
            self.turn_on.set_visible(!enabled);
            self.content.set_visible_child_name("empty");
            return;
        }
        self.content.set_visible_child_name("list");

        let now = glib::DateTime::now_local().ok();
        let twelve_hour = twelve_hour_clock();
        let mut day: Option<(i32, i32, i32)> = None;
        let mut group: Option<adw::PreferencesGroup> = None;
        for entry in entries.iter().rev() {
            let Ok(at) = glib::DateTime::from_unix_local(entry.at_ms / 1000) else {
                continue;
            };
            let key = at.ymd();
            if day != Some(key) || group.is_none() {
                day = Some(key);
                let g = adw::PreferencesGroup::builder()
                    .title(day_label(&at, now.as_ref()))
                    .build();
                self.list.add(&g);
                self.groups.borrow_mut().push(g.clone());
                group = Some(g);
            }
            let time = at
                .format(if twelve_hour { "%-l:%M %p" } else { "%H:%M" })
                .map(|t| t.to_string())
                .unwrap_or_default();
            group
                .as_ref()
                .unwrap()
                .add(&self.row(controller, entry, &time));
        }
    }

    fn row(self: &Rc<Self>, controller: &Controller, entry: &Entry, time: &str) -> adw::ActionRow {
        let at_ms = entry.at_ms;
        let transcribing = controller.transcribing() == Some(at_ms);
        let has_recording = controller.has_recording(at_ms);
        let subtitle = match (&entry.text, &entry.error) {
            _ if transcribing => "Transcribing…".to_string(),
            (Some(text), _) => text.clone(),
            (None, Some(error)) => format!("Couldn't transcribe: {error}"),
            (None, None) => "Not transcribed".to_string(),
        };
        let row = adw::ActionRow::builder()
            .title(time)
            .subtitle(&subtitle)
            .use_markup(false)
            .subtitle_selectable(entry.text.is_some() && !transcribing)
            .css_classes(["property"])
            .build();

        let actions = gio::SimpleActionGroup::new();
        let action = |name: &str, enabled: bool, run: fn(&Rc<Self>, i64)| {
            let action = gio::SimpleAction::new(name, None);
            action.set_enabled(enabled);
            let this = Rc::downgrade(self);
            action.connect_activate(move |_, _| {
                if let Some(this) = this.upgrade() {
                    run(&this, at_ms);
                }
            });
            actions.add_action(&action);
        };
        action(
            "retranscribe",
            has_recording && !transcribing,
            |this, at_ms| {
                if let Some(c) = this.controller.upgrade() {
                    c.retranscribe(at_ms);
                }
            },
        );
        action("save", has_recording, Self::save_recording);
        action("delete", true, |this, at_ms| {
            if let Some(c) = this.controller.upgrade() {
                c.delete_history_entry(at_ms);
            }
        });
        row.insert_action_group("entry", Some(&actions));

        if transcribing {
            row.add_suffix(&adw::Spinner::new());
        } else if let Some(text) = &entry.text {
            let copy = gtk::Button::builder()
                .icon_name("edit-copy-symbolic")
                .valign(gtk::Align::Center)
                .tooltip_text("Copy")
                .css_classes(["flat"])
                .build();
            copy.connect_clicked({
                let (text, toasts) = (text.clone(), self.toasts.clone());
                move |button| {
                    button.clipboard().set_text(&text);
                    toasts.add_toast(adw::Toast::new("Copied"));
                }
            });
            row.add_suffix(&copy);
        } else if has_recording {
            row.add_suffix(
                &gtk::Button::builder()
                    .icon_name("view-refresh-symbolic")
                    .valign(gtk::Align::Center)
                    .tooltip_text("Transcribe")
                    .action_name("entry.retranscribe")
                    .css_classes(["flat"])
                    .build(),
            );
        }

        let menu = gio::Menu::new();
        let transcribe_label = if entry.text.is_some() {
            "Transcribe again"
        } else {
            "Transcribe"
        };
        menu.append(Some(transcribe_label), Some("entry.retranscribe"));
        menu.append(Some("Save recording…"), Some("entry.save"));
        menu.append(Some("Delete"), Some("entry.delete"));
        row.add_suffix(
            &gtk::MenuButton::builder()
                .icon_name("view-more-symbolic")
                .valign(gtk::Align::Center)
                .tooltip_text("More")
                .menu_model(&menu)
                .css_classes(["flat"])
                .build(),
        );
        row
    }

    fn save_recording(self: &Rc<Self>, at_ms: i64) {
        let filter = gtk::FileFilter::new();
        filter.set_name(Some("WAV audio"));
        filter.add_mime_type("audio/wav");
        filter.add_suffix("wav");
        let filters = gio::ListStore::new::<gtk::FileFilter>();
        filters.append(&filter);
        let name = glib::DateTime::from_unix_local(at_ms / 1000)
            .and_then(|at| at.format("simplvoice %Y-%m-%d %H.%M.%S.wav"))
            .map(|name| name.to_string())
            .unwrap_or_else(|_| format!("simplvoice {at_ms}.wav"));
        let dialog = gtk::FileDialog::builder()
            .title("Save recording")
            .modal(true)
            .initial_name(name)
            .filters(&filters)
            .default_filter(&filter)
            .build();
        let this = Rc::downgrade(self);
        dialog.save(
            self.window.upgrade().as_ref(),
            gio::Cancellable::NONE,
            move |file| {
                let (Some(this), Ok(file)) = (this.upgrade(), file) else {
                    return; // Closed, or cancelled.
                };
                let (Some(c), Some(path)) = (this.controller.upgrade(), file.path()) else {
                    return;
                };
                let message = match c.export_recording(at_ms, &path) {
                    Ok(()) => "Saved the recording".to_string(),
                    Err(e) => format!("Couldn't save the recording: {e}"),
                };
                this.toasts.add_toast(adw::Toast::new(&message));
            },
        );
    }

    fn confirm_free_up_space(&self) {
        let dialog = adw::AlertDialog::builder()
            .heading("Delete recordings?")
            .body(
                "Dictations keep their text, but can't be transcribed again or saved \
                 as audio. Recordings that weren't transcribed are kept.",
            )
            .close_response("cancel")
            .default_response("cancel")
            .build();
        dialog.add_responses(&[
            ("cancel", "Cancel"),
            ("old", "Older than a month"),
            ("all", "All"),
        ]);
        dialog.set_response_appearance("old", adw::ResponseAppearance::Destructive);
        dialog.set_response_appearance("all", adw::ResponseAppearance::Destructive);
        dialog.connect_response(None, {
            let weak = self.controller.clone();
            move |_, response| {
                let before_ms = match response {
                    "old" => glib::DateTime::now_utc()
                        .and_then(|now| now.add_months(-1))
                        .map(|at| at.to_unix() * 1000)
                        .unwrap_or(i64::MIN),
                    "all" => i64::MAX,
                    _ => return,
                };
                if let Some(c) = weak.upgrade() {
                    c.free_up_space(before_ms);
                }
            }
        });
        dialog.present(self.window.upgrade().as_ref());
    }

    fn confirm_clear(&self) {
        let dialog = adw::AlertDialog::builder()
            .heading("Clear history?")
            .body("This deletes every dictation saved on this computer.")
            .close_response("cancel")
            .default_response("cancel")
            .build();
        dialog.add_responses(&[("cancel", "Cancel"), ("clear", "Clear")]);
        dialog.set_response_appearance("clear", adw::ResponseAppearance::Destructive);
        dialog.connect_response(Some("clear"), {
            let weak = self.controller.clone();
            move |_, _| {
                if let Some(c) = weak.upgrade() {
                    c.clear_history();
                }
            }
        });
        dialog.present(self.window.upgrade().as_ref());
    }
}

/// "Today", "Yesterday", "Monday 8 December", or with the year if it isn't
/// this year.
fn day_label(at: &glib::DateTime, now: Option<&glib::DateTime>) -> String {
    if let Some(now) = now {
        if at.ymd() == now.ymd() {
            return "Today".into();
        }
        if now.add_days(-1).map(|d| d.ymd()).ok() == Some(at.ymd()) {
            return "Yesterday".into();
        }
    }
    let this_year = now.is_some_and(|n| n.year() == at.year());
    at.format(if this_year { "%A %-e %B" } else { "%-e %B %Y" })
        .map(|t| t.to_string())
        .unwrap_or_default()
}

/// Follows GNOME's clock format setting.
fn twelve_hour_clock() -> bool {
    const SCHEMA: &str = "org.gnome.desktop.interface";
    gio::SettingsSchemaSource::default()
        .and_then(|source| source.lookup(SCHEMA, true))
        .is_some_and(|_| gio::Settings::new(SCHEMA).string("clock-format") == "12h")
}

/// Words and phrases to replace in each dictation, with JSON import and
/// export.
struct DictionaryPage {
    page: adw::PreferencesPage,
    group: adw::PreferencesGroup,
    rows: RefCell<Vec<adw::ActionRow>>,
    /// The controller's dictionary revision the list was built from.
    rev: Cell<Option<u64>>,
    window: glib::WeakRef<adw::ApplicationWindow>,
    toasts: adw::ToastOverlay,
    controller: Weak<Controller>,
}

impl DictionaryPage {
    fn new(
        window: &adw::ApplicationWindow,
        controller: &Rc<Controller>,
        toasts: &adw::ToastOverlay,
    ) -> Rc<Self> {
        let group = adw::PreferencesGroup::builder()
            .title("Dictionary")
            .description(
                "Words the model gets wrong, and how to write them. simplvoice replaces \
                 them in everything you dictate. Matches whole words and ignores case.",
            )
            .build();
        let menu = gio::Menu::new();
        menu.append(Some("Import…"), Some("dictionary.import"));
        menu.append(Some("Export…"), Some("dictionary.export"));
        let more = gtk::MenuButton::builder()
            .icon_name("view-more-symbolic")
            .tooltip_text("Import and export")
            .menu_model(&menu)
            .valign(gtk::Align::Center)
            .css_classes(["flat"])
            .build();
        let add = gtk::Button::builder()
            .icon_name("list-add-symbolic")
            .tooltip_text("Add word")
            .valign(gtk::Align::Center)
            .css_classes(["flat"])
            .build();
        let suffix = gtk::Box::new(gtk::Orientation::Horizontal, 6);
        suffix.append(&more);
        suffix.append(&add);
        group.set_header_suffix(Some(&suffix));
        let page = adw::PreferencesPage::new();
        page.add(&group);

        let this = Rc::new(Self {
            page,
            group,
            rows: RefCell::default(),
            rev: Cell::new(None),
            window: window.downgrade(),
            toasts: toasts.clone(),
            controller: Rc::downgrade(controller),
        });
        add.connect_clicked({
            let this = Rc::downgrade(&this);
            move |_| {
                if let Some(this) = this.upgrade() {
                    this.edit(None);
                }
            }
        });
        let actions = gio::SimpleActionGroup::new();
        type Handler = fn(&Rc<DictionaryPage>);
        let handlers: [(&str, Handler); 2] = [("import", Self::import), ("export", Self::export)];
        for (name, handler) in handlers {
            let action = gio::SimpleAction::new(name, None);
            let this = Rc::downgrade(&this);
            action.connect_activate(move |_, _| {
                if let Some(this) = this.upgrade() {
                    handler(&this);
                }
            });
            actions.add_action(&action);
        }
        window.insert_action_group("dictionary", Some(&actions));
        this
    }

    fn refresh(self: &Rc<Self>, controller: &Controller) {
        let rev = controller.dictionary_rev();
        if self.rev.replace(Some(rev)) == Some(rev) {
            return;
        }
        for row in self.rows.borrow_mut().drain(..) {
            self.group.remove(&row);
        }
        let entries = controller.dictionary();
        if entries.is_empty() {
            let row = adw::ActionRow::builder()
                .title("No words yet")
                .subtitle("Add one with the + button, or import a dictionary.")
                .css_classes(["dim-label"])
                .build();
            self.group.add(&row);
            self.rows.borrow_mut().push(row);
        }
        for entry in entries {
            let row = self.row(entry);
            self.group.add(&row);
            self.rows.borrow_mut().push(row);
        }
    }

    fn row(self: &Rc<Self>, entry: dictionary::Entry) -> adw::ActionRow {
        let row = adw::ActionRow::builder()
            .title(entry.to())
            .subtitle(match &entry {
                dictionary::Entry::Word { .. } => "Word".to_string(),
                e if e.is_snippet() => format!("Snippet for “{}”", e.from()),
                e => format!("Replaces “{}”", e.from()),
            })
            .use_markup(false)
            .activatable(true)
            .build();
        let delete = gtk::Button::builder()
            .icon_name("user-trash-symbolic")
            .valign(gtk::Align::Center)
            .tooltip_text("Delete")
            .css_classes(["flat"])
            .build();
        delete.connect_clicked({
            let (weak, from) = (self.controller.clone(), entry.from().to_string());
            move |_| {
                if let Some(c) = weak.upgrade() {
                    c.delete_dictionary_entry(&from);
                }
            }
        });
        row.add_suffix(&delete);
        row.connect_activated({
            let this = Rc::downgrade(self);
            move |_| {
                if let Some(this) = this.upgrade() {
                    this.edit(Some(&entry));
                }
            }
        });
        row
    }

    /// Opens a dialog to add an entry, or change `existing`.
    fn edit(&self, existing: Option<&dictionary::Entry>) {
        let to = adw::EntryRow::builder()
            .title("Write as")
            .text(existing.map_or("", |e| e.to()))
            .build();
        let from = adw::EntryRow::builder()
            .title("Replacing (optional)")
            .text(match existing {
                Some(dictionary::Entry::Replacement { from, .. }) => from.as_str(),
                _ => "",
            })
            .build();
        let snippet = adw::SwitchRow::builder()
            .title("Snippet")
            .subtitle("Write it exactly, even at the start of a sentence")
            .active(existing.is_some_and(dictionary::Entry::is_snippet))
            .build();
        let fields = gtk::ListBox::builder()
            .selection_mode(gtk::SelectionMode::None)
            .css_classes(["boxed-list"])
            .build();
        fields.append(&to);
        fields.append(&from);
        fields.append(&snippet);
        let entry = {
            let (from, to, snippet) = (from.clone(), to.clone(), snippet.clone());
            move || dictionary::Entry::new(&from.text(), &to.text(), snippet.is_active())
        };

        let dialog = adw::AlertDialog::builder()
            .heading(if existing.is_some() {
                "Edit word"
            } else {
                "Add word"
            })
            .body(
                "How to write a word, and what the model writes instead if it \
                 gets it wrong. A word on its own fixes its spelling and capitals.",
            )
            .extra_child(&fields)
            .close_response("cancel")
            .default_response("save")
            .build();
        dialog.add_responses(&[("cancel", "Cancel"), ("save", "Save")]);
        dialog.set_response_appearance("save", adw::ResponseAppearance::Suggested);
        let valid = {
            let (entry, from, snippet, dialog) = (
                entry.clone(),
                from.clone(),
                snippet.clone(),
                dialog.downgrade(),
            );
            move || {
                if let Some(dialog) = dialog.upgrade() {
                    dialog.set_response_enabled("save", entry().is_some());
                }
                snippet.set_sensitive(!from.text().trim().is_empty());
            }
        };
        valid();
        for field in [&from, &to] {
            let valid = valid.clone();
            field.connect_changed(move |_| valid());
        }
        dialog.connect_response(Some("save"), {
            let weak = self.controller.clone();
            let replacing = existing.map(|e| e.from().to_string());
            move |_, _| {
                if let (Some(c), Some(entry)) = (weak.upgrade(), entry()) {
                    c.save_dictionary_entry(replacing.as_deref(), entry);
                }
            }
        });
        dialog.present(self.window.upgrade().as_ref());
    }

    fn import(self: &Rc<Self>) {
        let dialog = json_file_dialog("Import dictionary");
        let this = Rc::downgrade(self);
        dialog.open(
            self.window.upgrade().as_ref(),
            gio::Cancellable::NONE,
            move |file| {
                let (Some(this), Ok(file)) = (this.upgrade(), file) else {
                    return; // Closed, or cancelled.
                };
                let (Some(c), Some(path)) = (this.controller.upgrade(), file.path()) else {
                    return;
                };
                let message = match c.import_dictionary(&path) {
                    Ok(1) => "Imported 1 word".to_string(),
                    Ok(n) => format!("Imported {n} words"),
                    Err(e) => format!("Couldn't import the dictionary: {e}"),
                };
                this.toasts.add_toast(adw::Toast::new(&message));
            },
        );
    }

    fn export(self: &Rc<Self>) {
        let dialog = json_file_dialog("Export dictionary");
        dialog.set_initial_name(Some("simplvoice-dictionary.json"));
        let this = Rc::downgrade(self);
        dialog.save(
            self.window.upgrade().as_ref(),
            gio::Cancellable::NONE,
            move |file| {
                let (Some(this), Ok(file)) = (this.upgrade(), file) else {
                    return;
                };
                let (Some(c), Some(path)) = (this.controller.upgrade(), file.path()) else {
                    return;
                };
                let message = match c.export_dictionary(&path) {
                    Ok(()) => "Exported the dictionary".to_string(),
                    Err(e) => format!("Couldn't export the dictionary: {e}"),
                };
                this.toasts.add_toast(adw::Toast::new(&message));
            },
        );
    }
}

fn json_file_dialog(title: &str) -> gtk::FileDialog {
    let filter = gtk::FileFilter::new();
    filter.set_name(Some("JSON"));
    filter.add_mime_type("application/json");
    filter.add_suffix("json");
    let filters = gio::ListStore::new::<gtk::FileFilter>();
    filters.append(&filter);
    gtk::FileDialog::builder()
        .title(title)
        .modal(true)
        .filters(&filters)
        .default_filter(&filter)
        .build()
}

struct StatusGroup {
    group: adw::PreferencesGroup,
    row: adw::ActionRow,
}

fn status_group() -> StatusGroup {
    let group = adw::PreferencesGroup::builder()
        .title("Status")
        .description("simplvoice keeps running after you close this window.")
        .build();
    let row = adw::ActionRow::builder()
        .title("simplvoice is running")
        .build();
    row.add_prefix(&gtk::Image::from_icon_name(
        "audio-input-microphone-symbolic",
    ));
    let quit = gtk::Button::builder()
        .label("Quit")
        .valign(gtk::Align::Center)
        .action_name("app.quit")
        .build();
    row.add_suffix(&quit);
    group.add(&row);
    StatusGroup { group, row }
}

struct ModelsGroup {
    group: adw::PreferencesGroup,
    rows: RefCell<Vec<adw::ActionRow>>,
    controller: Weak<Controller>,
}

impl ModelsGroup {
    fn new(controller: &Rc<Controller>) -> Rc<Self> {
        let group = adw::PreferencesGroup::builder()
            .title("Model")
            .description("Models run on this computer. Nothing you say leaves it.")
            .build();
        Rc::new(Self {
            group,
            rows: RefCell::default(),
            controller: Rc::downgrade(controller),
        })
    }

    fn refresh(self: &Rc<Self>, controller: &Controller) {
        for row in self.rows.borrow_mut().drain(..) {
            self.group.remove(&row);
        }
        let selected = controller.selected_model();
        let mut radio_group: Option<gtk::CheckButton> = None;
        for model in models::CATALOG {
            let downloaded = model.is_downloaded();
            let row = self.row(
                model.id,
                model.name,
                &format!("{} {}", model.summary, models::format_size(model.size())),
                downloaded,
                &selected,
                &mut radio_group,
            );

            if let Some(fraction) = controller.download_progress(model.id) {
                let bar = gtk::ProgressBar::builder()
                    .fraction(fraction)
                    .valign(gtk::Align::Center)
                    .width_request(120)
                    .show_text(true)
                    .text(format!("{:.0}%", fraction * 100.0))
                    .build();
                row.add_suffix(&bar);
            } else if downloaded {
                let delete = gtk::Button::builder()
                    .icon_name("user-trash-symbolic")
                    .valign(gtk::Align::Center)
                    .tooltip_text("Delete")
                    .css_classes(["flat"])
                    .build();
                let weak = self.controller.clone();
                delete.connect_clicked(move |_| {
                    if let Some(c) = weak.upgrade() {
                        c.delete(model.id);
                    }
                });
                row.add_suffix(&delete);
            } else {
                let download = gtk::Button::builder()
                    .label("Download")
                    .valign(gtk::Align::Center)
                    .build();
                let weak = self.controller.clone();
                download.connect_clicked(move |_| {
                    if let Some(c) = weak.upgrade() {
                        c.download(model.id);
                    }
                });
                row.add_suffix(&download);
            }
            self.group.add(&row);
            self.rows.borrow_mut().push(row);
        }

        let config = controller.config();
        let set_up = "Set it up under Cloud services below.";
        let openrouter = controller.has_key(cloud::OPENROUTER);
        let endpoint = &config.endpoint;
        let endpoint_ready = !endpoint.url.trim().is_empty() && !endpoint.model.trim().is_empty();
        let host = endpoint
            .url
            .split("://")
            .last()
            .and_then(|rest| rest.split('/').next())
            .unwrap_or_default();
        let cloud_rows = [
            (
                cloud::OPENROUTER,
                "OpenRouter",
                if openrouter {
                    format!(
                        "{}. Sends your audio to OpenRouter.",
                        config.openrouter.transcription_model
                    )
                } else {
                    format!("An audio model like Gemini, with your dictionary as hints. {set_up}")
                },
                openrouter,
            ),
            (
                cloud::ENDPOINT,
                "Speech-to-text API",
                if endpoint_ready {
                    format!("{} at {host}. Sends your audio there.", endpoint.model)
                } else {
                    format!("Any OpenAI-compatible API, such as Groq. {set_up}")
                },
                endpoint_ready,
            ),
        ];
        for (id, title, subtitle, ready) in cloud_rows {
            let row = self.row(id, title, &subtitle, ready, &selected, &mut radio_group);
            row.add_prefix(&gtk::Image::from_icon_name("network-server-symbolic"));
            self.group.add(&row);
            self.rows.borrow_mut().push(row);
        }
    }

    /// A row with a radio button to pick `id`, usable when `ready`.
    fn row(
        &self,
        id: &'static str,
        title: &str,
        subtitle: &str,
        ready: bool,
        selected: &str,
        radio_group: &mut Option<gtk::CheckButton>,
    ) -> adw::ActionRow {
        let row = adw::ActionRow::builder()
            .title(title)
            .subtitle(subtitle)
            .build();
        let radio = gtk::CheckButton::builder()
            .valign(gtk::Align::Center)
            .active(id == selected)
            .sensitive(ready)
            .tooltip_text("Use this model")
            .build();
        radio.set_group(radio_group.as_ref());
        radio_group.get_or_insert_with(|| radio.clone());
        let weak = self.controller.clone();
        radio.connect_toggled(move |radio| {
            if radio.is_active()
                && let Some(c) = weak.upgrade()
            {
                c.select_model(id);
            }
        });
        row.add_prefix(&radio);
        if ready {
            row.set_activatable_widget(Some(&radio));
        }
        row
    }
}

/// Cleaning up each dictation with an LLM on OpenRouter.
struct CleanupGroup {
    group: adw::PreferencesGroup,
    switch: adw::SwitchRow,
    instructions: adw::ActionRow,
}

impl CleanupGroup {
    fn new(window: &adw::ApplicationWindow, controller: &Rc<Controller>) -> Self {
        let group = adw::PreferencesGroup::builder()
            .title("Cleanup")
            .description(
                "An LLM on OpenRouter fixes what the model got wrong, using your \
                 dictionary. It sends the text to OpenRouter and adds a second or so.",
            )
            .build();
        let config = controller.config();
        let switch = adw::SwitchRow::builder()
            .title("Clean up with an LLM")
            .active(config.cleanup.enabled)
            .build();
        switch.connect_active_notify({
            let weak = Rc::downgrade(controller);
            move |row| {
                if let Some(c) = weak.upgrade()
                    && c.config().cleanup.enabled != row.is_active()
                {
                    c.update_config(|config| config.cleanup.enabled = row.is_active());
                }
            }
        });
        let model = adw::EntryRow::builder()
            .title("Model")
            .text(&config.openrouter.cleanup_model)
            .show_apply_button(true)
            .build();
        model.connect_apply({
            let weak = Rc::downgrade(controller);
            move |row| {
                if let Some(c) = weak.upgrade() {
                    let model = row.text().trim().to_string();
                    c.update_config(|config| config.openrouter.cleanup_model = model);
                }
            }
        });
        let instructions = adw::ActionRow::builder()
            .title("Your instructions")
            .use_markup(false)
            .subtitle_lines(1)
            .build();
        let edit = gtk::Button::builder()
            .label("Edit")
            .valign(gtk::Align::Center)
            .build();
        edit.connect_clicked({
            let (weak, window) = (Rc::downgrade(controller), window.downgrade());
            move |_| {
                if let Some(c) = weak.upgrade() {
                    edit_instructions(&c, window.upgrade().as_ref());
                }
            }
        });
        instructions.add_suffix(&edit);
        group.add(&switch);
        group.add(&model);
        group.add(&instructions);
        Self {
            group,
            switch,
            instructions,
        }
    }

    fn refresh(&self, controller: &Controller) {
        let has_key = controller.has_key(cloud::OPENROUTER);
        self.switch.set_sensitive(has_key);
        self.switch.set_active(controller.config().cleanup.enabled);
        self.switch.set_subtitle(if has_key {
            ""
        } else {
            "Add an OpenRouter API key under Cloud services below."
        });
        let instructions = controller.config().cleanup.instructions;
        let instructions = instructions.trim();
        self.instructions.set_subtitle(if instructions.is_empty() {
            "None"
        } else {
            instructions
        });
    }
}

fn edit_instructions(controller: &Rc<Controller>, window: Option<&adw::ApplicationWindow>) {
    let text = gtk::TextView::builder()
        .wrap_mode(gtk::WrapMode::WordChar)
        .top_margin(12)
        .bottom_margin(12)
        .left_margin(12)
        .right_margin(12)
        .build();
    text.buffer()
        .set_text(&controller.config().cleanup.instructions);
    let scroll = gtk::ScrolledWindow::builder()
        .child(&text)
        .min_content_height(240)
        .css_classes(["card"])
        .build();
    let dialog = adw::AlertDialog::builder()
        .heading("Your instructions")
        .body(
            "Cleanup already fixes misheard words, punctuation and capitals, using your \
             dictionary. Add anything else you want, such as \u{201c}Use British \
             spelling\u{201d} or \u{201c}No em dashes\u{201d}.",
        )
        .extra_child(&scroll)
        .close_response("cancel")
        .default_response("save")
        .build();
    dialog.add_responses(&[("cancel", "Cancel"), ("save", "Save")]);
    dialog.set_response_appearance("save", adw::ResponseAppearance::Suggested);
    let weak = Rc::downgrade(controller);
    dialog.connect_response(Some("save"), move |_, _| {
        let Some(c) = weak.upgrade() else {
            return;
        };
        let buffer = text.buffer();
        let instructions = buffer
            .text(&buffer.start_iter(), &buffer.end_iter(), false)
            .trim()
            .to_string();
        c.update_config(|config| config.cleanup.instructions = instructions);
    });
    dialog.present(window);
}

/// API keys and models for the cloud services.
struct CloudGroup {
    group: adw::PreferencesGroup,
    openrouter: adw::ExpanderRow,
    endpoint: adw::ExpanderRow,
}

impl CloudGroup {
    fn new(controller: &Rc<Controller>) -> Self {
        let group = adw::PreferencesGroup::builder()
            .title("Cloud services")
            .description(
                "Optional, with your own API keys, which are kept in GNOME Keyring. \
                 Only what you choose to use is sent.",
            )
            .build();
        let config = controller.config();

        let openrouter = adw::ExpanderRow::builder().title("OpenRouter").build();
        openrouter.add_row(&key_row(
            controller,
            cloud::OPENROUTER,
            "OpenRouter API key",
        ));
        openrouter.add_row(&setting_row(
            controller,
            "Transcription model",
            &config.openrouter.transcription_model,
            |config, value| config.openrouter.transcription_model = value,
        ));

        let endpoint = adw::ExpanderRow::builder()
            .title("Speech-to-text API")
            .build();
        endpoint.add_row(&setting_row(
            controller,
            "Base URL",
            &config.endpoint.url,
            |config, value| config.endpoint.url = value,
        ));
        endpoint.add_row(&key_row(
            controller,
            cloud::ENDPOINT,
            "Speech-to-text API key",
        ));
        endpoint.add_row(&setting_row(
            controller,
            "Model",
            &config.endpoint.model,
            |config, value| config.endpoint.model = value,
        ));

        group.add(&openrouter);
        group.add(&endpoint);
        Self {
            group,
            openrouter,
            endpoint,
        }
    }

    fn refresh(&self, controller: &Controller) {
        let state = |name| {
            if controller.has_key(name) {
                "Key added"
            } else {
                "No key"
            }
        };
        self.openrouter.set_subtitle(state(cloud::OPENROUTER));
        self.endpoint.set_subtitle(&format!(
            "OpenAI-compatible, such as Groq or a local server. {}",
            state(cloud::ENDPOINT)
        ));
    }
}

/// A password row that stores an API key in the keyring when applied.
fn key_row(controller: &Rc<Controller>, name: &'static str, label: &str) -> adw::PasswordEntryRow {
    let row = adw::PasswordEntryRow::builder()
        .title("API key")
        .text(controller.key(name))
        .show_apply_button(true)
        .build();
    let (weak, label) = (Rc::downgrade(controller), label.to_string());
    row.connect_apply(move |row| {
        if let Some(c) = weak.upgrade() {
            c.set_key(name, &row.text(), &label);
        }
    });
    row
}

/// A text row that saves a setting when applied.
fn setting_row(
    controller: &Rc<Controller>,
    title: &str,
    value: &str,
    set: fn(&mut crate::config::Config, String),
) -> adw::EntryRow {
    let row = adw::EntryRow::builder()
        .title(title)
        .text(value)
        .show_apply_button(true)
        .build();
    let weak = Rc::downgrade(controller);
    row.connect_apply(move |row| {
        if let Some(c) = weak.upgrade() {
            let value = row.text().trim().to_string();
            c.update_config(|config| set(config, value));
        }
    });
    row
}

struct ShortcutGroup {
    group: adw::PreferencesGroup,
}

impl ShortcutGroup {
    fn new(window: &adw::ApplicationWindow, toasts: &adw::ToastOverlay) -> Self {
        let group = adw::PreferencesGroup::builder()
            .title("Shortcut")
            .description("Press it once to start recording, and again to transcribe. The text goes to your clipboard.")
            .build();
        if !shortcut::supported() {
            group.set_description(Some(
                "This desktop has no GNOME custom shortcuts. Bind `simplvoice toggle` in its keyboard settings.",
            ));
            return Self { group };
        }

        let row = adw::ActionRow::builder()
            .title("Start and stop dictation")
            .build();
        let change = gtk::Button::builder()
            .label("Change")
            .valign(gtk::Align::Center)
            .build();
        let clear = gtk::Button::builder()
            .icon_name("edit-clear-symbolic")
            .valign(gtk::Align::Center)
            .tooltip_text("Remove shortcut")
            .css_classes(["flat"])
            .build();
        row.add_suffix(&clear);
        row.add_suffix(&change);
        let warning = adw::ActionRow::builder().css_classes(["warning"]).build();
        warning.add_prefix(&gtk::Image::from_icon_name("dialog-warning-symbolic"));
        group.add(&row);
        group.add(&warning);

        let capturing = Rc::new(Cell::new(false));
        let show = Rc::new({
            let (row, clear, warning, capturing) = (
                row.clone(),
                clear.clone(),
                warning.clone(),
                capturing.clone(),
            );
            move || {
                let current = shortcut::get();
                if capturing.get() {
                    row.set_subtitle("Press the keys you want to use. Escape cancels.");
                } else {
                    row.set_subtitle(
                        &current
                            .as_deref()
                            .map(shortcut::label)
                            .unwrap_or_else(|| "Not set".into()),
                    );
                }
                clear.set_visible(current.is_some());
                let conflicts = current
                    .as_deref()
                    .map(shortcut::conflicts)
                    .unwrap_or_default();
                warning.set_visible(!conflicts.is_empty());
                warning.set_title(&format!("Also used by {}", conflicts.join(", ")));
            }
        });
        show();

        change.connect_clicked({
            let (capturing, show) = (capturing.clone(), show.clone());
            move |_| {
                capturing.set(true);
                show();
            }
        });
        clear.connect_clicked({
            let (show, toasts) = (show.clone(), toasts.clone());
            move |_| {
                if let Err(e) = shortcut::clear() {
                    toasts.add_toast(adw::Toast::new(&format!(
                        "Couldn't remove the shortcut: {e}"
                    )));
                }
                show();
            }
        });

        let keys = gtk::EventControllerKey::new();
        keys.set_propagation_phase(gtk::PropagationPhase::Capture);
        keys.connect_key_pressed({
            let toasts = toasts.clone();
            move |_, key, _, mods| {
                if !capturing.get() {
                    return glib::Propagation::Proceed;
                }
                let mods = mods & gtk::accelerator_get_default_mod_mask();
                if key == gdk::Key::Escape && mods.is_empty() {
                    capturing.set(false);
                    show();
                    return glib::Propagation::Stop;
                }
                let key = key.to_lower();
                if !gtk::accelerator_valid(key, mods) {
                    return glib::Propagation::Stop; // A modifier on its own: keep waiting.
                }
                capturing.set(false);
                if let Err(e) = shortcut::set(&gtk::accelerator_name(key, mods)) {
                    toasts.add_toast(adw::Toast::new(&format!("Couldn't set the shortcut: {e}")));
                }
                show();
                glib::Propagation::Stop
            }
        });
        window.add_controller(keys);
        Self { group }
    }
}

fn bubble_group(toasts: &adw::ToastOverlay) -> adw::PreferencesGroup {
    let group = adw::PreferencesGroup::builder()
        .title("Recording bubble")
        .build();
    let status = bubble::status();
    let row = adw::SwitchRow::builder()
        .title("Show recording bubble")
        .subtitle(status.text())
        .active(status.is_on())
        .sensitive(!matches!(status, bubble::Status::Unsupported))
        .build();
    row.connect_active_notify({
        let toasts = toasts.clone();
        move |row| {
            let result = if row.is_active() {
                bubble::enable()
            } else {
                bubble::disable()
            };
            if let Err(e) = result {
                toasts.add_toast(adw::Toast::new(&format!(
                    "Couldn't change the recording bubble: {e}"
                )));
            }
            row.set_subtitle(&bubble::status().text());
        }
    });
    group.add(&row);
    group
}

struct HistoryGroup {
    group: adw::PreferencesGroup,
    row: adw::SwitchRow,
}

fn history_group(controller: &Rc<Controller>) -> HistoryGroup {
    let group = adw::PreferencesGroup::builder().title("History").build();
    let row = adw::SwitchRow::builder()
        .title("Keep history")
        .subtitle("Saves what you dictate on this computer, so you can copy it again later.")
        .active(controller.history_enabled())
        .build();
    row.connect_active_notify({
        let weak = Rc::downgrade(controller);
        move |row| {
            if let Some(c) = weak.upgrade() {
                c.set_history_enabled(row.is_active());
            }
        }
    });
    group.add(&row);
    HistoryGroup { group, row }
}

fn startup_group(toasts: &adw::ToastOverlay) -> adw::PreferencesGroup {
    let group = adw::PreferencesGroup::builder().title("Startup").build();
    let row = adw::SwitchRow::builder()
        .title("Start at login")
        .subtitle("Loads the model at login, so your first dictation is instant.")
        .active(autostart::enabled())
        .build();
    row.connect_active_notify({
        let toasts = toasts.clone();
        move |row| {
            if let Err(e) = autostart::set(row.is_active()) {
                toasts.add_toast(adw::Toast::new(&format!(
                    "Couldn't change start at login: {e}"
                )));
            }
        }
    });
    group.add(&row);
    group
}
