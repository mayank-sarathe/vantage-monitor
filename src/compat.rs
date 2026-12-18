//! Replacements for newer GTK and libadwaita APIs, so one binary runs on everything from
//! Ubuntu 22.04 (GTK 4.6, libadwaita 1.1) to current releases.
//!
//! Vantage deliberately uses only what those versions provide. The pieces that newer
//! libadwaita offers ready-made (alert dialogs, breakpoints, toolbar views) are built here
//! from basic widgets instead.

use adw::prelude::*;
use gtk::{gdk, glib};
use std::rc::Rc;

/// A widget's text colour. (`WidgetExt::color` needs GTK 4.10.)
pub fn fg(w: &impl IsA<gtk::Widget>) -> gdk::RGBA {
    #[allow(deprecated)]
    w.style_context().color()
}

/// Loads CSS from a string. (`load_from_string` needs GTK 4.12.)
pub fn load_css(provider: &gtk::CssProvider, css: &str) {
    #[allow(deprecated)]
    provider.load_from_data(css);
}

#[derive(Clone, Copy, PartialEq)]
pub enum Tone {
    Plain,
    Danger,
}

/// A header bar with the given widget stacked above some content, and an optional footer.
/// (Stands in for `AdwToolbarView`, libadwaita 1.4.)
pub fn column(top: &impl IsA<gtk::Widget>, content: &impl IsA<gtk::Widget>, bottom: Option<&gtk::Widget>) -> gtk::Box {
    let b = gtk::Box::new(gtk::Orientation::Vertical, 0);
    b.append(top);
    content.set_vexpand(true);
    b.append(content);
    if let Some(w) = bottom {
        b.append(w);
    }
    b
}

fn close_on_escape(win: &adw::Window) {
    let keys = gtk::EventControllerKey::new();
    let weak = win.downgrade();
    keys.connect_key_pressed(move |_, key, _, _| {
        if key == gdk::Key::Escape {
            if let Some(w) = weak.upgrade() {
                w.close();
            }
            return glib::Propagation::Stop;
        }
        glib::Propagation::Proceed
    });
    win.add_controller(keys);
}

/// A modal question with buttons. The first button is the safe default and has focus.
/// `on` receives the id of the button pressed; closing the dialog calls nothing.
/// (Stands in for `AdwAlertDialog`, libadwaita 1.5.)
pub fn ask(parent: &impl IsA<gtk::Window>, heading: &str, body: &str, buttons: &[(&str, &str, Tone)], on: impl Fn(&str) + 'static) {
    let content = gtk::Box::builder()
        .orientation(gtk::Orientation::Vertical)
        .spacing(10)
        .margin_top(28)
        .margin_bottom(20)
        .margin_start(24)
        .margin_end(24)
        .build();
    content.append(
        &gtk::Label::builder()
            .label(heading)
            .wrap(true)
            .justify(gtk::Justification::Center)
            .css_classes(["title-2"])
            .build(),
    );
    content.append(
        &gtk::Label::builder()
            .label(body)
            .wrap(true)
            .max_width_chars(46)
            .justify(gtk::Justification::Center)
            .css_classes(["vt-dialog-body"])
            .build(),
    );
    let row = gtk::Box::builder()
        .orientation(if buttons.len() > 2 { gtk::Orientation::Vertical } else { gtk::Orientation::Horizontal })
        .spacing(8)
        .homogeneous(true)
        .margin_top(14)
        .build();
    let win = adw::Window::builder()
        .modal(true)
        .transient_for(parent)
        .resizable(false)
        .default_width(420)
        .content(&content)
        .build();
    let on = Rc::new(on);
    let mut first: Option<gtk::Button> = None;
    // On a vertical stack the safe choice goes last, nearest the pointer's resting place.
    let order: Vec<&(&str, &str, Tone)> = if buttons.len() > 2 { buttons.iter().rev().collect() } else { buttons.iter().collect() };
    for (id, label, tone) in order {
        let b = gtk::Button::builder().label(*label).hexpand(true).css_classes(["vt-dialog-btn"]).build();
        if *tone == Tone::Danger {
            b.add_css_class("destructive-action");
        }
        let id = id.to_string();
        let (on, cid, weak) = (on.clone(), id.clone(), win.downgrade());
        b.connect_clicked(move |_| {
            if let Some(w) = weak.upgrade() {
                w.close();
            }
            on(&cid);
        });
        if id.as_str() == buttons[0].0 {
            first = Some(b.clone());
        }
        row.append(&b);
    }
    content.append(&row);
    close_on_escape(&win);
    win.present();
    if let Some(b) = first {
        b.grab_focus();
    }
}

/// A resizable modal window with its own header bar, for longer content such as a log.
/// (Stands in for `AdwDialog`, libadwaita 1.5.)
pub fn sheet(parent: &impl IsA<gtk::Window>, header: &adw::HeaderBar, content: &impl IsA<gtk::Widget>, width: i32, height: i32) {
    let win = adw::Window::builder()
        .modal(true)
        .transient_for(parent)
        .default_width(width)
        .default_height(height)
        .content(&column(header, content, None))
        .build();
    close_on_escape(&win);
    win.present();
}
