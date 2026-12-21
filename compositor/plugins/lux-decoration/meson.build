draw = static_library('lux-decoration-draw', 'draw.cpp',
    dependencies: [cairo, pangocairo],
    override_options: ['b_staticpic=true'])

shared_module('lux-decoration', 'lux-decoration.cpp',
    link_with: draw,
    dependencies: [wayfire, cairo, pangocairo],
    install: true,
    install_dir: get_option('libdir') / 'wayfire')

install_data('lux-decoration.xml',
    install_dir: get_option('datadir') / 'wayfire' / 'metadata')

# Draws every part into PNGs, to look at without starting Wayfire:
#   build/plugins/lux-decoration/lux-decoration-preview OUT_DIR
preview = executable('lux-decoration-preview', 'preview.cpp',
    link_with: draw,
    dependencies: [cairo, pangocairo])

# The drawing runs through, at scale 1 and 2: meson test -C build/plugins
test('preview', preview, args: [meson.current_build_dir()])
