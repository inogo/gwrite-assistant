install_data(
  'io.github.inogo.GwriteAssistant.desktop',
  install_dir: get_option('datadir') / 'applications',
)

install_data(
  'io.github.inogo.GwriteAssistant.metainfo.xml',
  install_dir: get_option('datadir') / 'metainfo',
)

install_subdir(
  'icons',
  install_dir: get_option('datadir'),
)

schema_dir = get_option('prefix') / get_option('datadir') / 'glib-2.0' / 'schemas'

install_data(
  'io.github.inogo.GwriteAssistant.gschema.xml',
  install_dir: schema_dir,
)

schema_compile = gnome.compile_schemas(
  build_by_default: true,
)

meson.add_install_script(
  find_program('glib-compile-schemas'),
  schema_dir,
)
