parts = static_library('lux-mac-keys-parts', 'rules.cpp',
    override_options: ['b_staticpic=true'])

shared_module('lux-mac-keys', 'lux-mac-keys.cpp',
    link_with: parts,
    dependencies: wayfire,
    install: true,
    install_dir: get_option('libdir') / 'wayfire')

install_data('lux-mac-keys.xml',
    install_dir: get_option('datadir') / 'wayfire' / 'metadata')

test('lux-mac-keys', executable('lux-mac-keys-test', 'test.cpp', link_with: parts))
