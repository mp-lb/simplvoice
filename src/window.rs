//! The settings window: is it running, which model, which shortcut, start at
//! login. Closing it leaves simplvoice running in the background.

use adw::prelude::*;
use gtk::{gdk, glib};
use std::cell::{Cell, RefCell};
use std::rc::Rc;

use crate::app::Controller;
use crate::{autostart, bubble, models, shortcut};

pub fn build(app: &adw::Application, controller: &Rc<Controller>) -> adw::ApplicationWindow {
    let window = adw::ApplicationWindow::builder()
        .application(app)
        .title("simplvoice")
        .default_width(600)
        .default_height(760)
        .build();
    let toasts = adw::ToastOverlay::new();
    let page = adw::PreferencesPage::new();
    toasts.set_child(Some(&page));
    let toolbar = adw::ToolbarView::new();
    toolbar.add_top_bar(&adw::HeaderBar::new());
    toolbar.set_content(Some(&toasts));
    window.set_content(Some(&toolbar));

    let status = status_group();
    let models = ModelsGroup::new(controller);
    let shortcut = ShortcutGroup::new(&window, &toasts);
    page.add(&status.group);
    page.add(&models.group);
    page.add(&shortcut.group);
    page.add(&bubble_group(&toasts));
    page.add(&startup_group(&toasts));

    let refresh = {
        let controller = Rc::downgrade(controller);
        let window = window.downgrade();
        move || {
            let (Some(controller), Some(_)) = (controller.upgrade(), window.upgrade()) else {
                return;
            };
            status.row.set_subtitle(&controller.status_text());
            models.refresh(&controller);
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
    controller: std::rc::Weak<Controller>,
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
