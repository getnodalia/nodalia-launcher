#!/usr/bin/env python3
# SPDX-License-Identifier: MIT OR Apache-2.0
"""Turns a screenshot into a launcher picture: 1200 x 750 (8:5), baseline JPEG.

Usage: scripts/make-screen.py SOURCE DEST.jpg

A source that isn't 8:5 is cropped to 8:5 around its centre (never stretched), then scaled down to
1200 px wide. The launcher reads the result from `assets/screens/<app>/<stem>.jpg`
(see `crates/core/src/details.rs`), refuses anything that isn't a JPEG within its size budget, and
shows it at 8:5, so a picture that isn't normalised here would be drawn squashed.
"""
import sys
from pathlib import Path

from PIL import Image

W, H = 1200, 750


def main(src: str, dest: str) -> None:
    img = Image.open(src).convert("RGB")
    w, h = img.size
    want = W / H
    if w / h > want:  # too wide: trim the sides
        nw = round(h * want)
        left = (w - nw) // 2
        img = img.crop((left, 0, left + nw, h))
    elif w / h < want:  # too tall: trim top and bottom
        nh = round(w / want)
        top = (h - nh) // 2
        img = img.crop((0, top, w, top + nh))
    img = img.resize((W, H), Image.LANCZOS)
    Path(dest).parent.mkdir(parents=True, exist_ok=True)
    img.save(dest, "JPEG", quality=84, optimize=True, progressive=False, subsampling="4:2:0")


if __name__ == "__main__":
    if len(sys.argv) != 3:
        sys.exit(__doc__)
    main(sys.argv[1], sys.argv[2])
