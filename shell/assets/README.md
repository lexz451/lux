# assets

- `wallpaper.jpg`: Lux's own wallpaper, built into `lux-shell`
  (`src/background.rs`), which shows it until the user picks a picture. The lock
  screen and the settings app install a copy. "Kanchenjunga South Peak" by Mukesh Jain, published
  on Unsplash in January 2016 under CC0 1.0 (no rights reserved, no credit
  required), as all Unsplash photos were until June 2017. Cropped to 16:9 and
  scaled to 3840x2160. Source:
  <https://commons.wikimedia.org/wiki/File:Kanchenjunga_South_Peak_(Unsplash).jpg>

`apps-symbolic.svg` (the Apps button), `controls-symbolic.svg` (the command center's) and
`playing-symbolic.svg` (music in the bar) are built into the programs. The last two are Lucide's `settings-2` and
`audio-lines` (ISC, `theme/icons/lucide/LICENSE`), the first is drawn for Lux in the same lines, as wide as the
theme's symbols (`theme/README.md`, "Symbols"). GTK draws them in the color of the text
(`url(#gpa:foreground)`).
