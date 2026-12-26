A draft for Vicinae's issue tracker. Not sent: that's for Alex to decide.

**Title:** A theme option for symbols without a colored tile

Builtin symbols are drawn in the foreground color on a tile in their tint
(`ImageURL::setBackgroundTint`). For a desktop whose own apps use colored symbols
without tiles, it would help to choose between the two in a theme, for example:

```toml
[icons]
tint = "background" # or "foreground": the symbol takes the color, without a tile
```

With "foreground", `ImageURL::resolved()` would call `setFill()` with the tint and
leave the background empty for the `Builtin` and `Symbol` types, and change nothing for
app icons, pictures and extensions' own icons. We use a patch that does this on 0.31.2
and could turn it into a pull request with the option.
