# Lux's Wayfire plugins, built against the Wayfire in compositor/build/prefix
# by compositor/build.sh.
project('lux-compositor-plugins', ['c', 'cpp'],
    version: '0.1.0',
    license: 'MIT',
    meson_version: '>=0.59.0',
    default_options: ['cpp_std=c++17', 'warning_level=2'])

add_project_arguments(['-DWLR_USE_UNSTABLE', '-DWAYFIRE_PLUGIN',
    '-Wno-unused-parameter', '-Wno-missing-field-initializers'], language: 'cpp')

wayfire = dependency('wayfire', version: ['>=0.11.0', '<0.12.0'])
cairo = dependency('cairo')
pangocairo = dependency('pangocairo')

subdir('lux-decoration')
subdir('lux-move')
subdir('lux-capture')
subdir('lux-displays')
subdir('lux-glass')
subdir('lux-mac-keys')
subdir('lux-menu-paste')
subdir('lux-minimize')
subdir('lux-shortcuts')
subdir('lux-switcher')
subdir('lux-unlock')
subdir('lux-x11-drop')
subdir('lux-x11-menus')
subdir('lux-x11-paste')
subdir('lux-curtain')
subdir('lux-input-method')
