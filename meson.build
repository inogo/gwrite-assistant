project(
  'gwrite-assistant',
  'c',
  version: '0.1.0',
  license: 'ISC',
  meson_version: '>= 1.0.0',
)

app_id = 'io.github.inogo.GwriteAssistant'

gnome = import('gnome')
i18n = import('i18n')

subdir('data')
subdir('src')

if get_option('tests')
  subdir('tests')
endif
