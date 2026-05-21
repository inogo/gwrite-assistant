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
            if is_empty_clipboard_error(&message) {
                return Ok(None);
            }

            return Err(AppError::Clipboard(message));
        }
    };

    Ok(maybe_text
        .map(|text| text.to_string())
        .filter(|text| !text.is_empty()))
}

fn is_empty_clipboard_error(message: &str) -> bool {
    message.to_ascii_lowercase().contains("empty clipboard")
}

#[cfg(test)]
mod tests {
    use super::is_empty_clipboard_error;

    #[test]
    fn detects_empty_clipboard_error_message() {
        assert!(is_empty_clipboard_error("Cannot read from empty clipboard"));
    }

    #[test]
    fn ignores_other_clipboard_errors() {
        assert!(!is_empty_clipboard_error("Clipboard access denied"));
    }
}
