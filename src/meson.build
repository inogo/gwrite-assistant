app_libdir = get_option('prefix') / get_option('libdir') / 'gwrite-assistant'

install_subdir(
  meson.current_source_dir(),
  install_dir: get_option('libdir') / 'gwrite-assistant',
  exclude_files: ['meson.build', 'gwrite-assistant.in'],
  strip_directory: true,
)

configure_file(
  input: 'gwrite-assistant.in',
  output: 'gwrite-assistant',
  configuration: {
    'GJS_MAIN': app_libdir / 'main.js',
  },
  install: true,
  install_dir: get_option('bindir'),
  install_mode: 'rwxr-xr-x',
)
