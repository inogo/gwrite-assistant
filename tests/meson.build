gjs = find_program('gjs')

test_env = environment()
test_env.set('GSETTINGS_SCHEMA_DIR', meson.project_build_root() / 'data')

spec_files = [
  'cli.spec.js',
  'config.spec.js',
  'prompt.spec.js',
  'clipboard.spec.js',
  'openai.spec.js',
]

foreach spec : spec_files
  test(
    'test-' + spec,
    gjs,
    args: [
      '-m',
      meson.project_source_root() / 'tests' / 'run-spec.js',
      meson.project_source_root() / 'tests' / spec,
    ],
    env: test_env,
    protocol: 'tap',
    depends: schema_compile,
  )
endforeach
