use gtk::{gdk, prelude::*};

use crate::{error::AppError, i18n::i18n};

const TARGET: &str = "gwrite_assistant::services::clipboard";

pub async fn read_selected_text() -> Result<String, AppError> {
    let display = gdk::Display::default()
        .ok_or_else(|| AppError::Clipboard("No display is available.".to_string()))?;

    log::debug!(target: TARGET, "Trying primary selection");
    if let Some(text) = read_clipboard_text(&display.primary_clipboard()).await? {
        log::info!(target: TARGET, "Got text from primary selection ({} chars)", text.len());
        return Ok(text);
    }

    log::debug!(target: TARGET, "Primary selection empty, trying clipboard");
    if let Some(text) = read_clipboard_text(&display.clipboard()).await? {
        log::info!(target: TARGET, "Got text from clipboard ({} chars)", text.len());
        return Ok(text);
    }

    log::warn!(target: TARGET, "Both primary selection and clipboard were empty");
    Err(AppError::Clipboard(i18n(
        "No text found. Select some text or copy it first, then try again.",
    )))
}

pub fn write_text(text: &str) -> Result<(), AppError> {
    let display = gdk::Display::default()
        .ok_or_else(|| AppError::Clipboard("No display is available.".to_string()))?;

    display.clipboard().set_text(text);
    Ok(())
}

async fn read_clipboard_text(clipboard: &gdk::Clipboard) -> Result<Option<String>, AppError> {
    let maybe_text = match clipboard.read_text_future().await {
        Ok(maybe_text) => maybe_text,
        Err(err) => {
            let message = err.to_string();
            if is_recoverable_clipboard_error(&message) {
                log::debug!(
                    target: TARGET,
                    "No plain-text available ({message}), treating as empty",
                );
                return Ok(None);
            }

            log::warn!(target: TARGET, "Clipboard read failed: {message}");
            return Err(AppError::Clipboard(message));
        }
    };

    Ok(maybe_text
        .map(|text| text.to_string())
        .filter(|text| !text.is_empty()))
}

/// Errors that mean "no usable plain text here" rather than a hard failure.
/// On Wayland the primary selection often exists but only as HTML or another
/// non-text MIME type — GDK then reports "No compatible transfer format found".
/// Treat these as empty so we can fall back to the regular clipboard.
fn is_recoverable_clipboard_error(message: &str) -> bool {
    let lower = message.to_ascii_lowercase();
    lower.contains("empty clipboard")
        || lower.contains("no compatible transfer format")
        || lower.contains("no suitable transfer format")
}

#[cfg(test)]
mod tests {
    use super::is_recoverable_clipboard_error;

    #[test]
    fn detects_empty_clipboard_error_message() {
        assert!(is_recoverable_clipboard_error(
            "Cannot read from empty clipboard"
        ));
    }

    #[test]
    fn detects_no_compatible_transfer_format() {
        assert!(is_recoverable_clipboard_error(
            "No compatible transfer format found"
        ));
    }

    #[test]
    fn detects_no_suitable_transfer_format() {
        assert!(is_recoverable_clipboard_error(
            "No suitable transfer format found on clipboard"
        ));
    }

    #[test]
    fn ignores_other_clipboard_errors() {
        assert!(!is_recoverable_clipboard_error("Clipboard access denied"));
    }
}
