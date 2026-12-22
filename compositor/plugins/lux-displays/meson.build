scale = static_library('lux-displays-scale', 'scale.cpp',
    override_options: ['b_staticpic=true'])

shared_module('lux-displays', 'lux-displays.cpp',
    link_with: scale,
    dependencies: wayfire,
    install: true,
    install_dir: get_option('libdir') / 'wayfire')

install_data('lux-displays.xml',
    install_dir: get_option('datadir') / 'wayfire' / 'metadata')

test('lux-displays-scale', executable('lux-displays-test', 'test.cpp', link_with: scale))
