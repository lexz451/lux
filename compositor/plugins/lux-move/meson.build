# Wayfire's drag helper, a static library it installs for plugins.
move_drag = meson.get_compiler('cpp').find_library('wayfire-move-drag-interface',
    dirs: wayfire.get_variable('libdir'))

shared_module('lux-move', 'lux-move.cpp',
    dependencies: [wayfire, move_drag],
    install: true,
    install_dir: get_option('libdir') / 'wayfire')

install_data('lux-move.xml',
    install_dir: get_option('datadir') / 'wayfire' / 'metadata')
