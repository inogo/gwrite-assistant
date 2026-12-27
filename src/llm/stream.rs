use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};

const REWRITE_OPEN: &str = "<rewrite>";
const REWRITE_CLOSE: &str = "</rewrite>";
/// If no opening tag has appeared after this many characters, treat the
/// response as untagged and start showing the raw text.
const RAW_FLUSH_CHARS: usize = 64;

/// Cooperative cancellation flag shared between the GTK thread and the HTTP worker.
#[derive(Clone, Debug, Default)]
pub struct CancelToken {
    cancelled: Arc<AtomicBool>,
}

impl CancelToken {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn cancel(&self) {
        self.cancelled.store(true, Ordering::SeqCst);
    }

    pub fn is_cancelled(&self) -> bool {
        self.cancelled.load(Ordering::SeqCst)
    }
}

/// Incrementally strips `<rewrite>` wrappers so the popup can show live text
/// without flashing tags or a leading preamble.
#[derive(Debug, Default)]
pub struct StreamTagFilter {
    raw: String,
    last_emitted: String,
}

impl StreamTagFilter {
    pub fn new() -> Self {
        Self::default()
    }

    /// Append a newly received chunk and return the cleaned display text when
    /// it has changed since the previous call.
    pub fn push(&mut self, chunk: &str) -> Option<String> {
        self.raw.push_str(chunk);
        let display = visible_rewrite_text(&self.raw);
        if display == self.last_emitted {
            None
        } else {
            self.last_emitted = display.clone();
            Some(display)
        }
    }

    /// Full accumulated model output, including any tags. Used by `parse_rewrite`.
    pub fn raw(&self) -> &str {
        &self.raw
    }
}

/// Extract the user-visible rewrite text from a partial (or complete) model response.
pub fn visible_rewrite_text(raw: &str) -> String {
    if let Some(start) = raw.find(REWRITE_OPEN) {
        let after_open = &raw[start + REWRITE_OPEN.len()..];
        let content = match after_open.find(REWRITE_CLOSE) {
            Some(end) => &after_open[..end],
            None => strip_incomplete_close_suffix(after_open),
        };
        return content.to_string();
    }

    if raw.chars().count() < RAW_FLUSH_CHARS {
        return String::new();
    }

    // Model ignored the tags — show the raw text, still hiding a trailing close tag.
    match raw.find(REWRITE_CLOSE) {
        Some(end) => raw[..end].to_string(),
        None => strip_incomplete_close_suffix(raw).to_string(),
    }
}

/// Drop a trailing prefix of `</rewrite>` so a split close tag never appears in the UI.
fn strip_incomplete_close_suffix(text: &str) -> &str {
    for len in (1..REWRITE_CLOSE.len()).rev() {
        let prefix = &REWRITE_CLOSE[..len];
        if let Some(stripped) = text.strip_suffix(prefix) {
            return stripped;
        }
    }
    text
}

#[cfg(test)]
mod tests {
    use super::{CancelToken, StreamTagFilter, visible_rewrite_text};

    #[test]
    fn cancel_token_starts_clear_and_flips() {
        let token = CancelToken::new();
        assert!(!token.is_cancelled());
        token.cancel();
        assert!(token.is_cancelled());
        let clone = token.clone();
        assert!(clone.is_cancelled());
    }

    #[test]
    fn hides_preamble_until_open_tag() {
        let mut filter = StreamTagFilter::new();
        assert_eq!(filter.push("Here is the rewrite: "), None);
        assert_eq!(filter.push("<rewrite>Hello"), Some("Hello".to_string()));
    }

    #[test]
    fn joins_open_tag_split_across_chunks() {
        let mut filter = StreamTagFilter::new();
        assert_eq!(filter.push("<rew"), None);
        assert_eq!(filter.push("rite>Hi"), Some("Hi".to_string()));
    }

    #[test]
    fn hides_split_close_tag() {
        let mut filter = StreamTagFilter::new();
        assert_eq!(
            filter.push("<rewrite>Hello there</rew"),
            Some("Hello there".to_string())
        );
        assert_eq!(filter.push("rite>"), None);
        assert_eq!(filter.raw(), "<rewrite>Hello there</rewrite>");
    }

    #[test]
    fn flushes_raw_text_when_model_skips_tags() {
        let mut filter = StreamTagFilter::new();
        let long = "One thing to note is that AI is a fantastic tool for daily writing work.";
        assert!(long.len() >= 64);
        assert_eq!(filter.push(long), Some(long.to_string()));
    }

    #[test]
    fn visible_text_stops_at_close_tag() {
        assert_eq!(
            visible_rewrite_text("<rewrite>Done.</rewrite> leftover"),
            "Done."
        );
    }
}
