# imkitchen design

The design tokens of imkitchen: the colours, fonts, sizes and shapes of the
warm kitchen design (#954), decided once for www, admin, app and the
mobile app.

## The tokens

[`tokens.toml`](tokens.toml) is the only file to edit. It holds:

- **colour**: a cream ground and what is lifted off or set into it, ink
  text, the tomato of the brand, the sun of what is cooking, what went
  through (done) and what was refused (danger) with their tints, and three
  blob colours that only decorate, each in light and in a near-black dark;
- **typography**: a serif for the titles (Young Serif, one weight), a
  sans-serif for the text (Figtree), the type scale, the weights and the
  tracking;
- **spacing**, **radius**, **elevation** and **motion**.

After a change:

```sh
make tokens        # writes again everything made from the tokens
make test.design   # they are up to date, and the colours are legible
```

## What is written from them

| File | For | Holds |
| --- | --- | --- |
| `design/web/tokens.css` | www, admin, app | a Tailwind theme, imported by the `styles.css` of each: `bg-ground`, `text-ink-muted`, `font-serif`, `rounded-lg`, `shadow-md`… It drops what Tailwind comes with (its palette, its fonts, its sizes of text, its corners, its shadows): a class of none of the tokens draws nothing. Dark follows the system. |
| `mobile/src/styles/tokens.css` | mobile | the custom properties of the Lynx pages (`--color-*`, `--font-*`, `--text-*`, `--leading-*`, `--space-*`, `--radius-*`, `--shadow-*`), dark under `.theme--dark` |
| `mobile/src/lib/tokens.ts` | mobile | the colours for what takes a literal: the splash screen, `tint-color`, the container of a pushed page |
| `design/reference.html` | everyone | the reference page: every token as it looks, in light and in dark, and the contrast of every pair. Open it in a browser. |

The files are kept in the repository: the mobile app is built without Rust,
and a change of a token is read in a diff. `make test.design` (part of CI)
fails while one of them is behind `tokens.toml`.

The shells of the mobile app show the ground before a page has rendered and
cannot read a generated file (`HostPages.kt`, `SparklingSwiftVC.swift`, the
background of the launcher icon): they write the colour themselves, and the
same test fails when it is no longer the token.

## Icons

[`icons/icon.svg`](icons/icon.svg) is the icon of imkitchen in a browser:
the pot of the mobile app (`mobile/resource/icon.svg`), drawn closer: the
tomato pot and the sun knob of its lid, on a tile of the ground. From it are drawn, by `make icons` (ImageMagick, which
the Nix shell provides):

| File | For |
| --- | --- |
| `icons/icon-32.png` | the tab of a browser that takes no SVG |
| `icons/touch-icon.png` | the home screen of a phone or a tablet |
| `icons/preview.png` | the picture a link to www is shown with (`og:image`), where a link is shown with one |
| `icons/icon-192.png`, `icons/icon-512.png` | app once installed, on a home screen or a desktop |
| `icons/icon-maskable.png` | the same, for a system that cuts its own shape out of the icon: the pot within the middle, the ground to the edges |

They are kept in the repository, and are assets of each application like
the fonts: `imkitchen_design::web::icons()` in the `<head>` of a page names
the icons, and the `theme-color` of the page, the ground in light and in
dark. The icons of an installed application are `web::INSTALLED`, which
the web manifest of app names. `make test.design` fails when the tile, the pot or the knob is no longer of the
tokens.

## The pages of www, admin and app

The three are styled by the same two files, which the `styles.css` of each
imports: the theme above, and [`web/components.css`](web/components.css),
written by hand, which holds the parts a page is built from. They are the
ones of the mobile app (`mobile/src/styles/base.css`, `mobile/src/ui`), so
the four read as one product:

| Part | Classes |
| --- | --- |
| text | `brand`, `h1` (with `title-em` around the words that matter), `h2`, `lead`, `small`, `eyebrow`, `link` |
| what acts | `btn`, a pill with no edge, in the ink; with `btn-quiet`, `btn-sun` (cooking), `btn-danger`, `btn-sm` |
| a field | `label`, `input`, `field-error` |
| what a page says of what was asked | `notice`, with `notice-done`, `notice-warning`, `notice-error`, and `notice-word` around its first word |
| surfaces | `page`, `card` (lifted by its shadow), `empty`, `state` (with `state-title`, `state-text`), `disclosure`, `blob` (with `blob-lilac`, `blob-lime`, `blob-sun`) |
| a word beside a thing | `chip`, with `chip-quiet`, `chip-sun`, `chip-done`, `chip-warning`, `chip-danger` |
| the screens of an application | `nav` around `nav-item`s: a floating pill, the current one (`aria-current="page"`) in the tomato |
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
| [Young Serif](https://github.com/noirblancrouge/YoungSerif) | titles | SIL Open Font License 1.1 (`fonts/YoungSerif-OFL.txt`) |
| [Figtree](https://github.com/erikdkennedy/figtree) | text | SIL Open Font License 1.1 (`fonts/Figtree-OFL.txt`) |

The licence allows embedding the fonts in an application and serving them on
the web. Nothing is loaded from a third party:

- **web**: `fonts/*.woff2` are cut down to Latin (from the `fontsource`
  packages): Figtree as a variable font, Young Serif in its one weight. The
  `web` feature of this crate declares them as topcoat assets, so each
  application bundles and serves its own copy;
  `imkitchen_design::web::fonts()` in the `<head>` of a page writes their
  `@font-face`. A title is never made heavier: the serif has no bold, and a
  browser would draw a false one.
- **mobile**: Lynx takes one file a weight and no variable font. `lynx` in
  the tokens names a static file of `mobile/src/assets/fonts` for each use:
  `--font-title` (Young Serif Regular), `--font-text` (Figtree Regular) and
  `--font-strong` (Figtree SemiBold), as their projects publish them.
  The files come with the app, once, and its shells give them to Lynx
  under the name of their file (`HostFonts`): no stylesheet declares them.
  A text is made heavier by its font, never by a `font-weight`.
  Each file carries a name of its own (its PostScript name is the name of
  the file): iOS registers a font under the name it carries, and two files
  that share one are drawn as the same font. A static file cut from a
  variable font keeps the name of the variable one unless it is given its
  own (`fonttools varLib.instancer … --update-name-table`): check it with
  `fc-scan` before adding one.
