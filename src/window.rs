//! The window: a History tab with past dictations, and a Settings tab to
//! check it's running, pick a model and shortcut, and start at login.
//! Closing it leaves simplvoice running in the background.

use adw::prelude::*;
use gtk::{gdk, gio, glib};
use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};

use crate::app::Controller;
use crate::history::Entry;
use crate::{autostart, bubble, models, shortcut};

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

    let page = adw::PreferencesPage::new();
    stack.add_titled_with_icon(
        &page,
        Some("settings"),
        "Settings",
        "emblem-system-symbolic",
    );
    let status = status_group();
    let models = ModelsGroup::new(controller);
    let shortcut = ShortcutGroup::new(&window, &toasts);
    let history_switch = history_group(controller);
    page.add(&status.group);
    page.add(&models.group);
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
            history.refresh(&controller);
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

/// Past dictations, newest first, grouped by day.
struct HistoryPage {
    widget: gtk::Box,
    /// Shown when history is off but old entries are still kept.
    banner: adw::Banner,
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
        let list = adw::PreferencesPage::new();
        let content = gtk::Stack::builder().vexpand(true).build();
        content.add_named(&empty, Some("empty"));
        content.add_named(&list, Some("list"));
        let widget = gtk::Box::new(gtk::Orientation::Vertical, 0);
        widget.append(&banner);
        widget.append(&content);
        let clear = gtk::Button::builder()
            .icon_name("user-trash-symbolic")
            .tooltip_text("Clear history")
            .visible(false)
            .build();

        let page = Rc::new(Self {
            widget,
            banner,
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
            group.as_ref().unwrap().add(&self.row(entry, &time));
        }
    }

    fn row(self: &Rc<Self>, entry: &Entry, time: &str) -> adw::ActionRow {
        let row = adw::ActionRow::builder()
            .title(time)
            .subtitle(&entry.text)
            .use_markup(false)
            .subtitle_selectable(true)
            .css_classes(["property"])
            .build();
        let copy = gtk::Button::builder()
            .icon_name("edit-copy-symbolic")
            .valign(gtk::Align::Center)
            .tooltip_text("Copy")
            .css_classes(["flat"])
            .build();
        copy.connect_clicked({
            let (text, toasts) = (entry.text.clone(), self.toasts.clone());
            move |button| {
                button.clipboard().set_text(&text);
                toasts.add_toast(adw::Toast::new("Copied"));
            }
        });
        let delete = gtk::Button::builder()
            .icon_name("user-trash-symbolic")
            .valign(gtk::Align::Center)
            .tooltip_text("Delete")
            .css_classes(["flat"])
            .build();
        delete.connect_clicked({
            let (weak, at_ms) = (self.controller.clone(), entry.at_ms);
            move |_| {
                if let Some(c) = weak.upgrade() {
                    c.delete_history_entry(at_ms);
                }
            }
        });
        row.add_suffix(&copy);
        row.add_suffix(&delete);
        row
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
            let row = adw::ActionRow::builder()
                .title(model.name)
                .subtitle(format!(
                    "{} {}",
                    model.summary,
                    models::format_size(model.size())
                ))
                .build();
            let downloaded = model.is_downloaded();

            let radio = gtk::CheckButton::builder()
                .valign(gtk::Align::Center)
                .active(model.id == selected)
                .sensitive(downloaded)
                .tooltip_text("Use this model")
                .build();
            radio.set_group(radio_group.as_ref());
            radio_group.get_or_insert_with(|| radio.clone());
            let weak = self.controller.clone();
            radio.connect_toggled(move |radio| {
                if radio.is_active()
                    && let Some(c) = weak.upgrade()
                {
                    c.select_model(model.id);
                }
            });
            row.add_prefix(&radio);
            if downloaded {
                row.set_activatable_widget(Some(&radio));
            }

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
    }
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
