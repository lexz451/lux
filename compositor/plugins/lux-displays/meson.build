parts = static_library('lux-displays-parts', 'scale.cpp', 'settings.cpp',
    override_options: ['b_staticpic=true'])

shared_module('lux-displays', 'lux-displays.cpp',
    link_with: parts,
    dependencies: wayfire,
    install: true,
    install_dir: get_option('libdir') / 'wayfire')

install_data('lux-displays.xml',
    install_dir: get_option('datadir') / 'wayfire' / 'metadata')

test('lux-displays', executable('lux-displays-test', 'test.cpp', link_with: parts))
