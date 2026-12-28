# The pictures on the website and in the app

Blender scenes written in Python. `books.py` makes the blank notebooks and empty shelf for the app, `shelf.py` makes the notebooks on the shelf, `desk.py` the open notebook, `kit.py` holds what they share.
Nothing here is part of eru or of the website; only the finished pictures are, in `site/img/` and `assets/`.

You need Python 3.11, `pip install bpy==5.0.1`, and Playwright with the Reenie Beanie font (`npm i @fontsource/reenie-beanie`) for the handwriting.

| Picture | Command |
|---|---|
| `shelf.webp`, `shelf-small.webp` | `python shelf.py 2560 1600 40 out.png` |
| `spines.webp` | `python shelf.py 2000 875 40 out.png spines` |
| `covers.webp` | `python shelf.py 1400 1000 40 out.png covers` |
| handwritten pages | `node pages.js`, which writes `tex/left.png` and `tex/right.png` |
| `desk.webp` | `python desk.py 1760 1100 40 out.png` |
| `notebook-blank.webp` | like `notebook.webp`, with only the lines on the two pages in `tex/` |
| `notebook.webp` | `python desk.py 1760 1100 40 out.png close` |
| `assets/room.webp` | `python books.py room 2880 1040 16 out.png` |
| `assets/spines.webp` | `python books.py spines 2400 900 24 out.png` |
| `assets/covers.webp` | `python books.py covers 5400 720 16 out.png` |

The spines and covers come out as twelve in a row. Cut each one out along its edges, scale it to 40 by 136 (spines) or 308 by 444 (covers),
and put them side by side without gaps.

The numbers are width, height and quality. Try a new view at 640 by 400 with quality 10 first: that takes seconds, the big one takes minutes.
Save the results as WebP, quality 82.

`bit.ttf` is Bitter SemiBold with its outlines merged, for the names on the spines. Copyright 2011 The Bitter Project Authors
(https://github.com/solmatas/BitterPro), SIL Open Font License 1.1 (`bit-LICENSE.txt`). The subjects and the notes are made up.

The website and the app are built out of blue blocks now (`site/blocks.js`) and show none of these pictures. The scripts stay in case the shelf comes back.
