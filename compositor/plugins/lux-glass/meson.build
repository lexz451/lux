# The blur itself is Wayfire's, in a library it installs for plugins.
blur_base = meson.get_compiler('cpp').find_library('wayfire-blur-base',
    dirs: wayfire.get_variable('libdir'))

# Where programs want the blur (background-effect.hpp).
scanner = find_program(dependency('wayland-scanner', native: true).get_variable('wayland_scanner'))
background_effect_xml = dependency('wayland-protocols', version: '>=1.45').get_variable('pkgdatadir') / \
    'staging' / 'ext-background-effect' / 'ext-background-effect-v1.xml'
background_effect = [
    custom_target('ext-background-effect-v1-protocol.h',
        input: background_effect_xml, output: 'ext-background-effect-v1-protocol.h',
        command: [scanner, 'server-header', '@INPUT@', '@OUTPUT@']),
    custom_target('ext-background-effect-v1-protocol.c',
        input: background_effect_xml, output: 'ext-background-effect-v1-protocol.c',
        command: [scanner, 'private-code', '@INPUT@', '@OUTPUT@']),
]

# nodelete: programs keep objects of the protocol after the plugin is unloaded.
shared_module('lux-glass', 'lux-glass.cpp', 'background-effect.cpp', background_effect,
    dependencies: [wayfire, blur_base, dependency('wayland-server')],
    link_args: '-Wl,-z,nodelete',
    install: true,
    install_dir: get_option('libdir') / 'wayfire')

install_data('lux-glass.xml',
    install_dir: get_option('datadir') / 'wayfire' / 'metadata')
