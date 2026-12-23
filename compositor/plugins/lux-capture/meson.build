shared_module('lux-capture', ['lux-capture.cpp', 'window-source.cpp', 'capture-watch.cpp'],
    dependencies: [wayfire],
    install: true,
    install_dir: get_option('libdir') / 'wayfire')

install_data('lux-capture.xml',
    install_dir: get_option('datadir') / 'wayfire' / 'metadata')
