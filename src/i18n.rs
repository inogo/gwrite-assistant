/// Return a translated version of `s` for the current locale.
///
/// Today this is a no-op passthrough that returns the English source string.
/// When you are ready to add translations:
///
/// 1. Add `gettextrs` to `Cargo.toml`.
/// 2. Replace the body with `gettextrs::gettext(s)`.
/// 3. Call `gettextrs::bindtextdomain` / `gettextrs::textdomain` in `main()`.
/// 4. Run `xgettext --from-code=UTF-8 -k i18n src/**/*.rs -o po/gwrite-assistant.pot`
///    to generate the translation template.
///
/// Because every user-visible string already goes through this function,
/// no other code changes will be needed at that point.
pub fn i18n(s: &str) -> String {
    s.to_owned()
}
