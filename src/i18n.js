/**
 * Return a translated version of `s` for the current locale.
 *
 * Today this is a no-op passthrough. Wire gettext via Meson i18n when adding
 * translations.
 */
export function i18n(s) {
    return s;
}
