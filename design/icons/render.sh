#!/usr/bin/env bash
# Draws again what is made from design/icons/icon.svg (`make icons`): the
# pictures a browser or a messaging application takes no SVG for. They are
# kept in the repository, as the fonts are.
#
#   icon-32.png     the icon of a tab, for a browser that takes no SVG
#   touch-icon.png  the icon of a home screen (180 px, square: iOS rounds it)
#   preview.png     the picture of a link to www (1200 × 630)
#   icon-192.png    the icon of app once installed (192 and 512 px), and the
#   icon-512.png    same for a system that cuts its own shape out of it
#   icon-maskable.png  (512 px: the pot within the middle, the ground to the edges)
#
# Needs ImageMagick 7 (`magick`), which the Nix shell provides.
set -euo pipefail
cd "$(dirname "$0")"

# `ground` and `ink` of design/tokens.toml, light.
PAPER='#fdf6ec'
INK='#1f1611'
# The font of the titles, as the mobile app is given it.
TITLE=../../mobile/src/assets/fonts/YoungSerif-Regular.ttf

magick -background none icon.svg -resize 32x32 -strip -depth 8 icon-32.png
magick -background "$PAPER" icon.svg -resize 180x180 -flatten -strip -depth 8 touch-icon.png
magick -background none icon.svg -resize 192x192 -strip -depth 8 icon-192.png
magick -background none icon.svg -resize 512x512 -strip -depth 8 icon-512.png
magick -background "$PAPER" icon.svg -resize 420x420 -gravity center -extent 512x512 -flatten -strip -depth 8 icon-maskable.png
magick -size 1200x630 "xc:$PAPER" \
	\( -background none icon.svg -resize 380x380 \) -gravity north -geometry +0+50 -composite \
	-font "$TITLE" -pointsize 104 -kerning -2 -fill "$INK" -gravity south -annotate +0+70 imkitchen \
	-strip -depth 8 preview.png
