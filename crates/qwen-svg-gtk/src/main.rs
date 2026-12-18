//! Qwen-SVG GTK4 application entry point.

use gettextrs::{bind_textdomain_codeset, bindtextdomain, textdomain};
use gtk::gio::prelude::ApplicationExtManual;
use gtk::{gio, glib};
use qwen_svg_gtk::{config, QwenSvgApplication};

fn main() -> glib::ExitCode {
    // Set up gettext translations
    bindtextdomain(config::GETTEXT_PACKAGE, config::localedir())
        .expect("Unable to bind the text domain");
    bind_textdomain_codeset(config::GETTEXT_PACKAGE, "UTF-8")
        .expect("Unable to set the text domain encoding");
    textdomain(config::GETTEXT_PACKAGE).expect("Unable to switch to the text domain");

    // Load resources
    let resources = gio::Resource::load(format!("{}/qwen-svg.gresource", config::pkgdatadir()))
        .expect("Could not load resources");
    gio::resources_register(&resources);

    // Create a new GtkApplication
    let app = QwenSvgApplication::new("org.gnome.Example", &gio::ApplicationFlags::empty());

    // Run the application
    app.run()
}
