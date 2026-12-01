# opengrid brand assets

Logo "brackets": `<opengrid>` set in JetBrains Mono Bold (converted to outlines, no font
needed), and the mark `<·>` for small sizes.

| File | Use |
| --- | --- |
| `logo.svg` / `logo-dark.svg` | Wordmark on light / dark backgrounds |
| `mark.svg` / `mark-dark.svg` | Mark alone, transparent, light / dark backgrounds |
| `favicon.svg` | Favicon, rounded blue tile |
| `favicon.ico` | Fallback favicon, 16 + 32 + 48 px |
| `favicon-16.png`, `favicon-32.png` | PNG favicons, drawn slightly bolder for small sizes |
| `apple-touch-icon.png` | 180 px, square (iOS rounds it) |
| `icon-192.png`, `icon-512.png` | Web manifest icons |
| `icon-maskable-512.png` | Web manifest icon, `purpose: "maskable"` |
| `og.png` | Preview image for shared links, 1200 × 630 (`ogImage` in `astro.config.mjs`) |

Colours: blue `#3d5fd6` (on dark `#8ea5f5`), ink `#11100e`, paper `#f4f1eb`.

## Where they are used

`site/astro.config.mjs` hands `favicon`, `logo` and `ogImage` to `@casoon/pages-theme`
(0.20.0 and later), which writes the icon links, the header logo and `og:image`. The root
`README.md` shows the logo from here via `raw.githubusercontent.com`. Keep the files in this
folder: both the Pages site and the README read them from it.
