use std::{cell::RefCell, rc::Rc};

use gtk::prelude::*;

use crate::{
    cli::{self, CliCommand, StartupMode},
    config::AppConfig,
    defaults, ui,
};

pub fn run() -> glib::ExitCode {
    let command = match cli::parse_env() {
        Ok(command) => command,
        Err(err) => {
            eprintln!("{}", err.user_message());
            return glib::ExitCode::FAILURE;
        }
    };

    let startup_mode = match command {
        CliCommand::Help => {
            println!("{}", cli::help_text());
            return glib::ExitCode::SUCCESS;
        }
        CliCommand::Version => {
            println!("{}", cli::version_text());
            return glib::ExitCode::SUCCESS;
        }
        CliCommand::Run(mode) => mode,
    };

    let config = match AppConfig::load() {
        Ok(config) => config,
        Err(err) => {
            eprintln!(
                "Could not load config, falling back to defaults: {}",
                err.user_message()
            );
            AppConfig::default()
        }
    };

    adw::init().expect("Failed to initialize libadwaita");

    let app = adw::Application::builder()
        .application_id(defaults::APP_ID)
        .build();

    let shared_config = Rc::new(RefCell::new(config));

    app.connect_activate(move |app| match startup_mode {
        StartupMode::Settings => ui::settings::present(app, shared_config.clone()),
        StartupMode::RewriteSelection => ui::popup::present(app, shared_config.clone()),
    });

    app.run_with_args(&[] as &[&str])
}
