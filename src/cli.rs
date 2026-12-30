use crate::{defaults, error::AppError, i18n::i18n};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum StartupMode {
    Settings,
    RewriteSelection,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum CliCommand {
    Run(StartupMode),
    Help,
    Version,
}

pub fn parse_env() -> Result<CliCommand, AppError> {
    parse_args(std::env::args().skip(1))
}

pub fn parse_args<I>(args: I) -> Result<CliCommand, AppError>
where
    I: IntoIterator<Item = String>,
{
    let mut mode = StartupMode::Settings;
    let mut saw_help = false;
    let mut saw_version = false;

    for arg in args {
        match arg.as_str() {
            "--rewrite-selection" => mode = StartupMode::RewriteSelection,
            "--help" | "-h" => saw_help = true,
            "--version" | "-V" => saw_version = true,
            other => {
                return Err(AppError::Message(
                    i18n("Unknown argument: {argument}").replace("{argument}", other),
                ));
            }
        }
    }

    if saw_help {
        return Ok(CliCommand::Help);
    }
    if saw_version {
        return Ok(CliCommand::Version);
    }

    Ok(CliCommand::Run(mode))
}

pub fn help_text() -> String {
    i18n(
        "Usage: gwrite-assistant [--rewrite-selection]\n\n  --rewrite-selection  Rewrite the current selection or clipboard\n  -V, --version        Print the app version\n  -h, --help           Show this help",
    )
}

/// Binary name and version. Kept free of translated words so it stays locale-neutral.
pub fn version_text() -> String {
    format!("gwrite-assistant {}", defaults::VERSION)
}

#[cfg(test)]
mod tests {
    use super::{CliCommand, StartupMode, parse_args, version_text};
    use crate::defaults;

    #[test]
    fn parses_default_settings_mode() {
        let command = parse_args(Vec::<String>::new()).unwrap();
        assert_eq!(command, CliCommand::Run(StartupMode::Settings));
    }

    #[test]
    fn parses_rewrite_flag() {
        let command = parse_args(vec!["--rewrite-selection".to_string()]).unwrap();
        assert_eq!(command, CliCommand::Run(StartupMode::RewriteSelection));
    }

    #[test]
    fn parses_help_flags() {
        assert_eq!(
            parse_args(vec!["--help".to_string()]).unwrap(),
            CliCommand::Help
        );
        assert_eq!(
            parse_args(vec!["-h".to_string()]).unwrap(),
            CliCommand::Help
        );
    }

    #[test]
    fn parses_version_flags() {
        assert_eq!(
            parse_args(vec!["--version".to_string()]).unwrap(),
            CliCommand::Version
        );
        assert_eq!(
            parse_args(vec!["-V".to_string()]).unwrap(),
            CliCommand::Version
        );
    }

    #[test]
    fn help_takes_precedence_over_other_flags() {
        let command = parse_args(vec![
            "--rewrite-selection".to_string(),
            "--help".to_string(),
        ])
        .unwrap();
        assert_eq!(command, CliCommand::Help);
    }

    #[test]
    fn version_text_includes_package_version() {
        assert_eq!(
            version_text(),
            format!("gwrite-assistant {}", defaults::VERSION)
        );
        assert!(!defaults::VERSION.is_empty());
    }

    #[test]
    fn rejects_unknown_flags() {
        let err = parse_args(vec!["--wat".to_string()]).unwrap_err();
        assert!(err.to_string().contains("Unknown argument"));
    }
}
