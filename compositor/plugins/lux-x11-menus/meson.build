shared_module('lux-x11-menus', 'lux-x11-menus.cpp',
    dependencies: [wayfire, dependency('xcb'), dependency('threads')],
    install: true,
    install_dir: get_option('libdir') / 'wayfire')

install_data('lux-x11-menus.xml',
    install_dir: get_option('datadir') / 'wayfire' / 'metadata')
