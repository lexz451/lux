switcher_draw = static_library('lux-switcher-draw', 'draw.cpp',
    dependencies: [cairo, pangocairo],
    override_options: ['b_staticpic=true'])

shared_module('lux-switcher', 'lux-switcher.cpp',
    link_with: switcher_draw,
    dependencies: [wayfire, cairo, pangocairo],
    install: true,
    install_dir: get_option('libdir') / 'wayfire')

install_data('lux-switcher.xml',
    install_dir: get_option('datadir') / 'wayfire' / 'metadata')

test('lux-switcher', executable('lux-switcher-test', 'test.cpp',
    link_with: switcher_draw,
    dependencies: [cairo, pangocairo]))
