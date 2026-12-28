# Lucide icon font

The archived mesh editor embedded the user-supplied `lucide.ttf` as a dedicated egui icon font. It is
paired with the `lucide-static` 1.48.0 codepoint reference:

- Font: <https://unpkg.com/lucide-static@1.48.0/font/lucide.ttf>
- Codepoints: <https://unpkg.com/lucide-static@1.48.0/font/lucide.css>
- License: <https://unpkg.com/lucide-static@1.48.0/LICENSE> (copy in `LICENSE`)

SHA-256 of this `lucide.ttf`:
`eaf30a2a0d2ec0cfbf7ab69ed6dc6e39b7e5e2f0255c17856dcb0b73a15584bb`.

The inspector does not bundle this font. The [original glyph mapping](https://github.com/gridaco/n3/blob/aed8ff0979b535813088a13c51488d118512c30b/src/ui/lucide.rs)
uses the matching codepoints.
