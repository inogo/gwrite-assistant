use crate::error::AppError;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum StartupMode {
    Settings,
    RewriteSelection,
}

pub fn parse_env() -> Result<StartupMode, AppError> {
    parse_args(std::env::args().skip(1))
}

pub fn parse_args<I>(args: I) -> Result<StartupMode, AppError>
where
    I: IntoIterator<Item = String>,
{
    let mut mode = StartupMode::Settings;

    for arg in args {
        match arg.as_str() {
            "--rewrite-selection" => mode = StartupMode::RewriteSelection,
            "--help" | "-h" => {
                return Err(AppError::Message(
                    "Usage: gwrite-assistant [--rewrite-selection]".to_string(),
                ));
            }
            other => {
                return Err(AppError::Message(format!("Unknown argument: {other}")));
            }
        }
    }

    Ok(mode)
}

#[cfg(test)]
mod tests {
    use super::{StartupMode, parse_args};

    #[test]
    fn parses_default_settings_mode() {
        let mode = parse_args(Vec::<String>::new()).unwrap();
        assert_eq!(mode, StartupMode::Settings);
    }

    #[test]
    fn parses_rewrite_flag() {
        let mode = parse_args(vec!["--rewrite-selection".to_string()]).unwrap();
        assert_eq!(mode, StartupMode::RewriteSelection);
    }

    #[test]
    fn rejects_unknown_flags() {
        let err = parse_args(vec!["--wat".to_string()]).unwrap_err();
        assert!(err.to_string().contains("Unknown argument"));
    }
}
