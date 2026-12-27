# The flipbook format, version 1

A `.flipbook` file keeps an animation without losing anything: every layer and drawing, and how it was being worked on.
Numbers are little-endian and unsigned. Nothing is aligned or padded unless it says so.

## Header

| Bytes | |
| --- | --- |
| 8 | `89 46 4C 49 50 0D 0A 1A`. Damaged by anything that mangles line endings, like PNG's. |
| 2 | Version: 1 |
| 2 | 0 |
| 4 | CRC-32 (as in zip and PNG) of everything after it |
| 8 | Length of the body, which is the rest of the file |

## Body

| Bytes | |
| --- | --- |
| 4, 4 | Width and height, 1 to 8192 |
| 2 | Frames a second, 1 to 60 |
| 1 | 1: see-through paper. 2: loops. 4: onion skin is on. Added together |
| 3 | Paper: red, green, blue |
| 1, 1, 1 | Onion skin: frames before and after, up to 8, and strength |
| 4, 4 | Current frame and layer, from 0 |

Then four lists, each starting with a 4 byte count.

**Tiles.** Pictures are cut into squares of 64 by 64 pixels. Each different one is kept once.

| Bytes | |
| --- | --- |
| 2 | Length of what follows, at least 256 |
| | 16384 bytes compressed with raw deflate, then zeros up to 256 bytes |

Those are rows of red, green, blue and alpha, in sRGB with colour multiplied by alpha, so no colour is above its alpha.
A tile is never wholly clear.

**Drawings.** Each different one is kept once, however many frames show it.

| Bytes | |
| --- | --- |
| 4 | How many tiles it has, at least 1 |
| 4, 4 for each | Place and tile number, from 0. Places count along rows from the top left, and go up |

Tiles missing from a drawing are clear. Those at the right and bottom may hang over the canvas, but have nothing there.

**Frames.** 1 to 5000.

| Bytes | |
| --- | --- |
| 2 | How many ticks it's held for, 1 to 240 |

**Layers.** 1 to 64, from the bottom up.

| Bytes | |
| --- | --- |
| 1 | 1: visible. 2: locked. Added together |
| 1 | Opacity |
| 2 | Length of the name in bytes |
| | Name in UTF-8, up to 64 characters, none of them control characters |
| 4 for each frame | 0 for nothing, or a drawing's number plus 1 |

Nothing follows.

## Reading one safely

A reader refuses a file that breaks any rule here, rather than guessing. Every count is checked against the bytes left
before memory is set aside. As a tile takes at least 256 bytes and unpacks to 16384, pictures take at most 64 times the
size of the file. Files above 4 GiB are refused.

The checksum finds damage, not malice: a file with a good one is still checked throughout.

A later version changes the version number, and older readers say the file is too new for them.

## Writing one

The file is written in full under another name beside the old one, flushed to disk, and only then renamed over it.
