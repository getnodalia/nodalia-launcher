# Attribution

Every non-code asset in this repository, with its author, source and license. Nodalia Launcher's own
code and original assets are MIT OR Apache-2.0 (see [`LICENSE-MIT`](LICENSE-MIT),
[`LICENSE-APACHE`](LICENSE-APACHE) and [`NOTICE`](NOTICE)). When you add an asset, add a row here
in the same change; third-party assets must be under a license on the allowlist and keep their
license file next to them.

## Bundled in the app

| Path | Title | Author | Source | License |
|---|---|---|---|---|
| `assets/brand/` (all files) | The Nodalia mark and wordmarks, and their tray / menu-bar renders | The Nodalia contributors | [`getnodalia/foundation`](https://github.com/getnodalia/foundation) `brand/logo/`, identical to `nodalia-web`'s `assets/`; the PNG renders are made from the SVGs unmodified | MIT OR Apache-2.0 |
| `assets/app-icon/` (all files) | Nodalia Launcher app icon: the Nodalia mark on its dark tile | The Nodalia contributors | Rendered from `assets/brand/nodalia-mark.svg` by `packaging/icons.sh` and `cargo xtask ico` / `cargo xtask icns` | MIT OR Apache-2.0 |
| `packaging/macos/dmg/` (all files) | macOS DMG window background and layout | The Nodalia contributors | Original work, see [`packaging/macos/dmg/README.md`](packaging/macos/dmg/README.md); drawn with `draw_background.py` in nodalia-design's DMG-window layout | MIT OR Apache-2.0 |
| `assets/fonts/Inter-Variable.ttf` | Inter 4.001, variable (body text) | The Inter Project Authors (Rasmus Andersson) | Google Fonts, <https://github.com/google/fonts/tree/main/ofl/inter> (`Inter[opsz,wght].ttf`, renamed) | OFL-1.1, [`assets/fonts/OFL-Inter.txt`](assets/fonts/OFL-Inter.txt) |
| `assets/fonts/Sora-Variable.ttf` | Sora, variable (titles and app names) | The Sora Project Authors | [sora-xor/sora-font](https://github.com/sora-xor/sora-font), via nodalia-design `packages/fonts` | OFL-1.1, [`assets/fonts/OFL-Sora.txt`](assets/fonts/OFL-Sora.txt) |
| `crates/core/tests/fixtures/*-release.json` | Trimmed GitHub release responses used as parser fixtures | The Nodalia contributors | Real release metadata of Nodalia apps, reduced to the fields the parser reads | MIT OR Apache-2.0 |
| (dependency) `epaint_default_fonts/fonts/NotoEmoji-Regular.ttf` | Noto Emoji Regular, monochrome emoji fallback for arbitrary release-note, feed and alert text | The Noto Project Authors (Google) | Bundled transitively by `egui 0.37`'s `monochrome_emoji_fonts` feature from `epaint_default_fonts`; <https://github.com/getnodalia/egui/tree/6d518fc799681571963842f95b55a6b68431b15a/crates/epaint_default_fonts/fonts> | SIL OFL 1.1, `epaint_default_fonts/fonts/OFL.txt`; see also the dependency `README` and egui `README.md` |
| (dependency) `epaint_default_fonts/fonts/emoji-icon-font.ttf` | emoji-icon-font, monochrome symbol/emoji fallback | John Slegers | Bundled transitively by `egui 0.37`'s `monochrome_emoji_fonts` feature from `epaint_default_fonts`; <https://github.com/jslegers/emoji-icon-font> | MIT, Copyright (c) 2014 John Slegers, `epaint_default_fonts/fonts/emoji-icon-font-mit-license.txt` |
| (dependency) `epaint_default_fonts/fonts/egui-icons.ttf` | egui-icons, five-glyph subset of emoji-icon-font | John Slegers | [egui 6d518fc7](https://github.com/getnodalia/egui/tree/6d518fc799681571963842f95b55a6b68431b15a/crates/epaint_default_fonts/fonts); included by default_fonts independently of monochrome_emoji_fonts | MIT, Copyright (c) 2014 John Slegers; full upstream text in `NOTICE` |
| (dependency) `epaint_default_fonts/fonts/Ubuntu-Light.ttf` | Ubuntu Light, default font fallback | Canonical Ltd. | [Pinned egui source](https://github.com/getnodalia/egui/tree/6d518fc799681571963842f95b55a6b68431b15a/crates/epaint_default_fonts/fonts) | Ubuntu Font Licence 1.0; full upstream text and copyright in `NOTICE` |
| (dependency) `epaint_default_fonts/fonts/Hack-Regular.ttf` | Hack Regular, default monospace fallback | Source Foundry Authors; Bitstream Inc.; DejaVu contributors | [Pinned egui source](https://github.com/getnodalia/egui/tree/6d518fc799681571963842f95b55a6b68431b15a/crates/epaint_default_fonts/fonts) | MIT and Bitstream Vera License; DejaVu work public domain; full upstream notices in `NOTICE` |

## Nodalia app icons

The launcher shows each app with that app's own icon. They are copied from the Nodalia brand set
(which collects each app's repository), downscaled to 128 px. Refresh them from there, never
redraw them.

| Path | Title | Author | Source | License |
|---|---|---|---|---|
| `assets/app-icons/letra.png` | Letra app icon, 128 px | The Nodalia contributors | [`getnodalia/foundation`](https://github.com/getnodalia/foundation) `brand/app-icons/` (each app's repository is the source), downscaled | MIT OR Apache-2.0 |
| `assets/app-icons/celdas.png` | Celdas app icon, 128 px | The Nodalia contributors | [`getnodalia/foundation`](https://github.com/getnodalia/foundation) `brand/app-icons/` (each app's repository is the source), downscaled | MIT OR Apache-2.0 |
| `assets/app-icons/lamina.png` | Lamina app icon, 128 px | The Nodalia contributors | [`getnodalia/foundation`](https://github.com/getnodalia/foundation) `brand/app-icons/` (each app's repository is the source), downscaled | MIT OR Apache-2.0 |
| `assets/app-icons/papel.png` | Papel app icon, 128 px | The Nodalia contributors | [`getnodalia/foundation`](https://github.com/getnodalia/foundation) `brand/app-icons/` (each app's repository is the source), downscaled | MIT OR Apache-2.0 |
| `assets/app-icons/buzon.png` | Buzon app icon, 128 px | The Nodalia contributors | [`getnodalia/foundation`](https://github.com/getnodalia/foundation) `brand/app-icons/` (each app's repository is the source), downscaled | MIT OR Apache-2.0 |
| `assets/app-icons/hito.png` | Hito app icon, 128 px | The Nodalia contributors | [`getnodalia/foundation`](https://github.com/getnodalia/foundation) `brand/app-icons/` (each app's repository is the source), downscaled | MIT OR Apache-2.0 |
| `assets/app-icons/agora.png` | Agora app icon, 128 px | The Nodalia contributors | [`getnodalia/foundation`](https://github.com/getnodalia/foundation) `brand/app-icons/` (each app's repository is the source), downscaled | MIT OR Apache-2.0 |
| `assets/app-icons/lienzo.png` | Lienzo app icon, 128 px | The Nodalia contributors | [`getnodalia/foundation`](https://github.com/getnodalia/foundation) `brand/app-icons/` (each app's repository is the source), downscaled | MIT OR Apache-2.0 |
| `assets/app-icons/pluma.png` | Pluma app icon, 128 px | The Nodalia contributors | [`getnodalia/foundation`](https://github.com/getnodalia/foundation) `brand/app-icons/` (each app's repository is the source), downscaled | MIT OR Apache-2.0 |
| `assets/app-icons/pliego.png` | Pliego app icon, 128 px | The Nodalia contributors | [`getnodalia/foundation`](https://github.com/getnodalia/foundation) `brand/app-icons/` (each app's repository is the source), downscaled | MIT OR Apache-2.0 |
| `assets/app-icons/luz.png` | Luz app icon, 128 px | The Nodalia contributors | [`getnodalia/foundation`](https://github.com/getnodalia/foundation) `brand/app-icons/` (each app's repository is the source), downscaled | MIT OR Apache-2.0 |
| `assets/app-icons/toma.png` | Toma app icon, 128 px | The Nodalia contributors | [`getnodalia/foundation`](https://github.com/getnodalia/foundation) `brand/app-icons/` (each app's repository is the source), downscaled | MIT OR Apache-2.0 |
| `assets/app-icons/pulso.png` | Pulso app icon, 128 px | The Nodalia contributors | [`getnodalia/foundation`](https://github.com/getnodalia/foundation) `brand/app-icons/` (each app's repository is the source), downscaled | MIT OR Apache-2.0 |
| `assets/app-icons/anima.png` | Anima app icon, 128 px | The Nodalia contributors | [`getnodalia/foundation`](https://github.com/getnodalia/foundation) `brand/app-icons/` (each app's repository is the source), downscaled | MIT OR Apache-2.0 |
| `assets/app-icons/trama.png` | Trama app icon, 128 px | The Nodalia contributors | [`getnodalia/foundation`](https://github.com/getnodalia/foundation) `brand/app-icons/` (each app's repository is the source), downscaled | MIT OR Apache-2.0 |
| `assets/app-icons/forja.png` | Forja app icon, 128 px | The Nodalia contributors | [`getnodalia/foundation`](https://github.com/getnodalia/foundation) `brand/app-icons/` (each app's repository is the source), downscaled | MIT OR Apache-2.0 |
| `assets/app-icons/torno.png` | Torno app icon, 128 px | The Nodalia contributors | [`getnodalia/foundation`](https://github.com/getnodalia/foundation) `brand/app-icons/` (each app's repository is the source), downscaled | MIT OR Apache-2.0 |
| `assets/app-icons/vortia.png` | Vortia app icon, 128 px | The Nodalia contributors | [`getnodalia/foundation`](https://github.com/getnodalia/foundation) `brand/app-icons/` (each app's repository is the source), downscaled | MIT OR Apache-2.0 |
| `assets/app-icons/vinilo.png` | Vinilo app icon, 128 px | The Nodalia contributors | [`getnodalia/foundation`](https://github.com/getnodalia/foundation) `brand/app-icons/` (each app's repository is the source), downscaled | MIT OR Apache-2.0 |
| `assets/app-icons/brujula.png` | Brujula app icon, 128 px | The Nodalia contributors | [`getnodalia/foundation`](https://github.com/getnodalia/foundation) `brand/app-icons/` (each app's repository is the source), downscaled | MIT OR Apache-2.0 |
| `assets/app-icons/codigo.png` | Codigo app icon, 128 px | The Nodalia contributors | [`getnodalia/codigo`](https://github.com/getnodalia/codigo) `assets/icons/hicolor/128x128/apps/dev.danielmiguelt.Codigo.png` (the app's icon: a public-domain portrait of Alan Turing), unchanged | MIT OR Apache-2.0 |
| `assets/app-icons/orbe.png` | Orbe app icon, 128 px | The Nodalia contributors | [`getnodalia/orbe`](https://github.com/getnodalia/orbe) `assets/icons/hicolor/128x128/apps/dev.danielmiguelt.Orbe.png` (the app's icon: a public-domain portrait of John von Neumann), unchanged | MIT OR Apache-2.0 |
| `assets/app-icons/circuito.png` | Circuito app icon, 128 px | The Nodalia contributors | [`getnodalia/circuito`](https://github.com/getnodalia/circuito) `assets/icons/hicolor/128x128/apps/dev.danielmiguelt.Circuito.png` (the app's icon: a public-domain portrait of Gustav Kirchhoff), unchanged | MIT OR Apache-2.0 |
| `assets/app-icons/abaco.png` | Abaco app icon, 128 px | The Nodalia contributors | [`getnodalia/abaco`](https://github.com/getnodalia/abaco) `assets/icons/hicolor/128x128/apps/dev.danielmiguelt.Abaco.png` (the app's icon: a public-domain portrait of Carl Friedrich Gauss), unchanged | MIT OR Apache-2.0 |
| `assets/app-icons/relieve.png` | Relieve app icon, 128 px | The Nodalia contributors | [`getnodalia/relieve`](https://github.com/getnodalia/relieve) `assets/icons/hicolor/128x128/apps/dev.danielmiguelt.Relieve.png` (the app's icon: a public-domain portrait of Michelangelo), unchanged | MIT OR Apache-2.0 |
| `assets/screens/<app>/*.jpg` | Screenshots of each Nodalia app on its details page, 1200×750, light and dark | The Nodalia contributors | Screenshots of the running apps, taken from [`getnodalia/nodalia-web`](https://github.com/getnodalia/nodalia-web) `assets/screens/` and each app's `docs/screenshots/`, normalised with `scripts/make-screen.py`; they show only Nodalia apps and original or openly licensed sample content | MIT OR Apache-2.0 |

## Nodalia Arco 1.250

Interface typefaces by The Nodalia Project Authors. [Foundation](https://github.com/getnodalia/foundation/tree/230b07dc968cd1d6dcfa50edc93f8310b3ea815a/fonts) supplies the static UI and monospace fonts under SIL OFL 1.1. Include the following licence with redistributed application assets.

Copyright 2026 The Nodalia Project Authors (https://github.com/getnodalia/foundation)

This Font Software is licensed under the SIL Open Font License, Version 1.1.
This license is copied below, and is also available with a FAQ at:
http://scripts.sil.org/OFL

-----------------------------------------------------------
SIL OPEN FONT LICENSE Version 1.1 - 26 February 2007
-----------------------------------------------------------

PREAMBLE
The goals of the Open Font License (OFL) are to stimulate worldwide
development of collaborative font projects, to support the font creation
efforts of academic and linguistic communities, and to provide a free and
open framework in which fonts may be shared and improved in partnership
with others.

The OFL allows the licensed fonts to be used, studied, modified and
redistributed freely as long as they are not sold by themselves. The
fonts, including any derivative works, can be bundled, embedded,
redistributed and/or sold with any software provided that any reserved
names are not used by derivative works. The fonts and derivatives,
however, cannot be released under any other type of license. The
requirement for fonts to remain under this license does not apply
to any document created using the fonts or their derivatives.

DEFINITIONS
"Font Software" refers to the set of files released by the Copyright
Holder(s) under this license and clearly marked as such. This may
include source files, build scripts and documentation.

"Reserved Font Name" refers to any names specified as such after the
copyright statement(s).

"Original Version" refers to the collection of Font Software components as
distributed by the Copyright Holder(s).

"Modified Version" refers to any derivative made by adding to, deleting,
or substituting -- in part or in whole -- any of the components of the
Original Version, by changing formats or by porting the Font Software to a
new environment.

"Author" refers to any designer, engineer, programmer, technical
writer or other person who contributed to the Font Software.

PERMISSION AND CONDITIONS
Permission is hereby granted, free of charge, to any person obtaining
a copy of the Font Software, to use, study, copy, merge, embed, modify,
redistribute, and sell modified and unmodified copies of the Font
Software, subject to the following conditions:

1) Neither the Font Software nor any of its individual components,
in Original or Modified Versions, may be sold by itself.

2) Original or Modified Versions of the Font Software may be bundled,
redistributed and/or sold with any software, provided that each copy
contains the above copyright notice and this license. These can be
included either as stand-alone text files, human-readable headers or
in the appropriate machine-readable metadata fields within text or
binary files as long as those fields can be easily viewed by the user.

3) No Modified Version of the Font Software may use the Reserved Font
Name(s) unless explicit written permission is granted by the corresponding
Copyright Holder. This restriction only applies to the primary font name as
presented to the users.

4) The name(s) of the Copyright Holder(s) or the Author(s) of the Font
Software shall not be used to promote, endorse or advertise any
Modified Version, except to acknowledge the contribution(s) of the
Copyright Holder(s) and the Author(s) or with their explicit written
permission.

5) The Font Software, modified or unmodified, in part or in whole,
must be distributed entirely under this license, and must not be
distributed under any other license. The requirement for fonts to
remain under this license does not apply to any document created
using the Font Software.

TERMINATION
This license becomes null and void if any of the above conditions are
not met.

DISCLAIMER
THE FONT SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND,
EXPRESS OR IMPLIED, INCLUDING BUT NOT LIMITED TO ANY WARRANTIES OF
MERCHANTABILITY, FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT
OF COPYRIGHT, PATENT, TRADEMARK, OR OTHER RIGHT. IN NO EVENT SHALL THE
COPYRIGHT HOLDER BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER LIABILITY,
INCLUDING ANY GENERAL, SPECIAL, INDIRECT, INCIDENTAL, OR CONSEQUENTIAL
DAMAGES, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING
FROM, OUT OF THE USE OR INABILITY TO USE THE FONT SOFTWARE OR FROM
OTHER DEALINGS IN THE FONT SOFTWARE.


## Nodalia Emoji 1.0

Nodalia Emoji 1.0 by The Nodalia Project Authors uses the same SIL OFL 1.1 licence as Arco. The [Nodalia Design adapter](https://github.com/getnodalia/nodalia-design/tree/48b31a2c56e357e1d02616ac48fe7f03220eba20/packages/gtk/crate/fonts/nodalia-emoji) bundles the Foundation colour font. Keep the OFL and Unicode data notices with the distributed fonts.

UNICODE LICENSE V3

COPYRIGHT AND PERMISSION NOTICE

Copyright © 2001-2024 Unicode, Inc.

NOTICE TO USER: Carefully read the following legal agreement. BY
DOWNLOADING, INSTALLING, COPYING OR OTHERWISE USING DATA FILES, AND/OR
SOFTWARE, YOU UNEQUIVOCALLY ACCEPT, AND AGREE TO BE BOUND BY, ALL OF THE
TERMS AND CONDITIONS OF THIS AGREEMENT. IF YOU DO NOT AGREE, DO NOT
DOWNLOAD, INSTALL, COPY, DISTRIBUTE OR USE THE DATA FILES OR SOFTWARE.

Permission is hereby granted, free of charge, to any person obtaining a
copy of data files and any associated documentation (the "Data Files") or
software and any associated documentation (the "Software") to deal in the
Data Files or Software without restriction, including without limitation
the rights to use, copy, modify, merge, publish, distribute, and/or sell
copies of the Data Files or Software, and to permit persons to whom the
Data Files or Software are furnished to do so, provided that either (a)
this copyright and permission notice appear with all copies of the Data
Files or Software, or (b) this copyright and permission notice appear in
associated Documentation.

THE DATA FILES AND SOFTWARE ARE PROVIDED "AS IS", WITHOUT WARRANTY OF ANY
KIND, EXPRESS OR IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF
MERCHANTABILITY, FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT OF
THIRD PARTY RIGHTS.

IN NO EVENT SHALL THE COPYRIGHT HOLDER OR HOLDERS INCLUDED IN THIS NOTICE
BE LIABLE FOR ANY CLAIM, OR ANY SPECIAL INDIRECT OR CONSEQUENTIAL DAMAGES,
OR ANY DAMAGES WHATSOEVER RESULTING FROM LOSS OF USE, DATA OR PROFITS,
WHETHER IN AN ACTION OF CONTRACT, NEGLIGENCE OR OTHER TORTIOUS ACTION,
ARISING OUT OF OR IN CONNECTION WITH THE USE OR PERFORMANCE OF THE DATA
FILES OR SOFTWARE.

Except as contained in this notice, the name of a copyright holder shall
not be used in advertising or otherwise to promote the sale, use or other
dealings in these Data Files or Software without prior written
authorization of the copyright holder.

SPDX-License-Identifier: Unicode-3.0
