# imkitchen design

The design tokens of imkitchen: the colours, fonts, sizes and shapes of the
personal cookbook design (#781), decided once for www, admin, app and the
mobile app.

## The tokens

[`tokens.toml`](tokens.toml) is the only file to edit. It holds:

- **colour**: paper surfaces, ink text, one warm accent and the semantic
  colours (success, warning, danger), each in light and in dark;
- **typography**: a serif for the titles (Fraunces), a sans-serif for the
  text (Inter), the type scale, the weights and the tracking;
- **spacing**, **radius**, **elevation** and **motion**.

After a change:

```sh
make tokens        # writes again everything made from the tokens
make test.design   # they are up to date, and the colours are legible
```

## What is written from them

| File | For | Holds |
| --- | --- | --- |
| `design/web/tokens.css` | www, admin, app | a Tailwind theme, imported by the `styles.css` of each: `bg-paper`, `text-ink-muted`, `font-serif`, `rounded-lg`, `shadow-md`… It drops what Tailwind comes with (its palette, its fonts, its sizes of text, its corners, its shadows): a class of none of the tokens draws nothing. Dark follows the system. |
| `mobile/src/styles/tokens.css` | mobile | the custom properties of the Lynx pages (`--color-*`, `--font-*`, `--text-*`, `--leading-*`, `--space-*`, `--radius-*`, `--shadow-*`), dark under `.theme--dark` |
| `mobile/src/styles/fonts.css` | mobile | the `@font-face` of each file the tokens name for Lynx |
| `mobile/src/lib/tokens.ts` | mobile | the colours for what takes a literal: the splash screen, `tint-color`, the container of a pushed page |
| `design/reference.html` | everyone | the reference page: every token as it looks, in light and in dark, and the contrast of every pair. Open it in a browser. |

The files are kept in the repository: the mobile app is built without Rust,
and a change of a token is read in a diff. `make test.design` (part of CI)
fails while one of them is behind `tokens.toml`.

The shells of the mobile app show the paper before a page has rendered and
cannot read a generated file (`HostPages.kt`, `SparklingSwiftVC.swift`, the
background of the launcher icon): they write the colour themselves, and the
same test fails when it is no longer the token.

## Icons

[`icons/icon.svg`](icons/icon.svg) is the icon of imkitchen in a browser:
the pot of the mobile app (`mobile/resource/icon.svg`), drawn closer, on a
tile of the paper. From it are drawn, by `make icons` (ImageMagick, which
the Nix shell provides):

| File | For |
| --- | --- |
| `icons/icon-32.png` | the tab of a browser that takes no SVG |
| `icons/touch-icon.png` | the home screen of a phone or a tablet |
| `icons/preview.png` | the picture a link to www is shown with (`og:image`), where a link is shown with one |
| `icons/icon-192.png`, `icons/icon-512.png` | app once installed, on a home screen or a desktop |
| `icons/icon-maskable.png` | the same, for a system that cuts its own shape out of the icon: the pot within the middle, the paper to the edges |

They are kept in the repository, and are assets of each application like
the fonts: `imkitchen_design::web::icons()` in the `<head>` of a page names
the icons, and the `theme-color` of the page, the paper in light and in
dark. The icons of an installed application are `web::INSTALLED`, which
the web manifest of app names. `make test.design` fails when the tile is no longer the paper of the
tokens.

## The pages of www, admin and app

The three are styled by the same two files, which the `styles.css` of each
imports: the theme above, and [`web/components.css`](web/components.css),
written by hand, which holds the parts a page is built from. They are the
ones of the mobile app (`mobile/src/styles/base.css`, `mobile/src/ui`), so
the four read as one product:

| Part | Classes |
| --- | --- |
| text | `brand`, `h1`, `h2`, `lead`, `small`, `eyebrow`, `link` |
| what acts | `btn`, with `btn-quiet`, `btn-danger`, `btn-sm` |
| a field | `label`, `input`, `field-error` |
| what a page says of what was asked | `notice`, with `notice-done`, `notice-warning`, `notice-error` |
| surfaces | `page`, `card`, `empty`, `state` (with `state-title`, `state-text`), `disclosure` |
| a recipe | `amount` (how much a step takes of what it names), `meter` (a `<progress>`) |
| lists | `facts`, `tab` and `tab-current`, `table` inside a `table-scroll` |

`dense` on the `<body>` makes the same parts lower and smaller: admin, whose
tables and forms are read at a desk.

Both themes are drawn by every page: the colours follow the setting of the
system, and nothing names a colour but through a token.

`make test.design` reads every class of the pages and of the parts
([`tests/web.rs`](tests/web.rs)) and refuses a colour, a font, a weight, a
size of text, a distance, a corner or a shadow that is not of the tokens
(`bg-stone-50`, `font-bold`, `p-7`, `rounded-2xl`, `text-[13px]`). The size
of a thing (`w-56`, `max-w-3xl`, `min-h-12`) stays a number, as in the
mobile app.

## Contrast

Every colour a text is written in keeps 4.5 to 1 against each surface it is
written on, and the edge of a control 3 to 1 (WCAG 2 AA, 1.4.3 and 1.4.11),
in light and in dark. The pairs are listed in
[`src/contrast.rs`](src/contrast.rs): a colour added to the tokens has to be
named there, and a value that falls under its ratio fails the test.

## Fonts

| Font | Use | Licence |
| --- | --- | --- |
| [Fraunces](https://github.com/undercasetype/Fraunces) | titles | SIL Open Font License 1.1 (`fonts/Fraunces-OFL.txt`) |
| [Inter](https://github.com/rsms/inter) | text | SIL Open Font License 1.1 (`fonts/Inter-OFL.txt`) |

The licence allows embedding the fonts in an application and serving them on
the web. Nothing is loaded from a third party:

- **web**: `fonts/*.woff2` are the variable fonts, cut down to Latin (from
  the `@fontsource-variable` packages, 5.3.0). The `web` feature of this
  crate declares them as topcoat assets, so each application bundles and
  serves its own copy; `imkitchen_design::web::fonts()` in the `<head>` of a
  page writes their `@font-face`.
- **mobile**: Lynx takes one file a weight and no variable font. `lynx` in
  the tokens names a static file of `mobile/src/assets/fonts` (cut down to
  Latin) for each use: `--font-title` (Fraunces SemiBold), `--font-text`
  (Inter Regular) and `--font-strong` (Inter SemiBold).
  `mobile/src/styles/fonts.css` is written from them, and rspeedy inlines
  the files in the bundles. A text is made heavier by its font, never by a
  `font-weight`.
  Each file carries a name of its own (its PostScript name is the name of
  the file): iOS registers a font under the name it carries, and two files
  that share one are drawn as the same font. With fonttools, from the
  variable font: `fonttools varLib.instancer Inter.ttf wght=600 opsz=14
  --update-name-table`, then `pyftsubset` to the Latin range.
