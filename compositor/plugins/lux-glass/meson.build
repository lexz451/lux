# The blur itself is Wayfire's, in a library it installs for plugins.
blur_base = meson.get_compiler('cpp').find_library('wayfire-blur-base',
    dirs: wayfire.get_variable('libdir'))

shared_module('lux-glass', 'lux-glass.cpp',
    dependencies: [wayfire, blur_base],
    install: true,
    install_dir: get_option('libdir') / 'wayfire')

install_data('lux-glass.xml',
    install_dir: get_option('datadir') / 'wayfire' / 'metadata')
