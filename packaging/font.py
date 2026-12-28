"""Turns the outlines of Martian Mono into src/font.bin, the letters of every
screen: 128 places of 32 x 32 bytes, each the distance to the outline. The game does
not need this to build. Run it again only to change the font:

    pip install fonttools numpy pillow scipy
    python3 packaging/font.py MartianMono[wdth,wght].ttf src/font.bin
"""
import io, sys
import numpy as np
from fontTools.ttLib import TTFont
from fontTools.varLib.instancer import instantiateVariableFont
from PIL import Image, ImageDraw, ImageFont
from scipy.ndimage import distance_transform_edt as far

SIDE = 32  # texels along a cell
FINE = 24  # samples along a texel
REACH = 0.125  # cells from the outline to 0 and to 255; the shaders have it too
CAP = 0.69  # height of a capital, in cells
WIDER = 1.15  # cells are wider than letters
WEIGHT = 600

font = instantiateVariableFont(TTFont(sys.argv[1]), {"wght": WEIGHT, "wdth": 112.5})
data = io.BytesIO()
font.save(data)
data.seek(0)
n = SIDE * FINE
size = CAP * n / (font["OS/2"].sCapHeight / font["head"].unitsPerEm)
face = ImageFont.truetype(data, round(size))
out = np.zeros((128, SIDE, SIDE), np.uint8)
for c in range(33, 127):
    image = Image.new("L", (n, n), 0)
    base = n * (0.5 + CAP / 2)
    ImageDraw.Draw(image).text((n / 2, base), chr(c), 255, font=face, anchor="ms")
    image = image.transform(
        (n, n), Image.AFFINE, (1 / WIDER, 0, n / 2 * (1 - 1 / WIDER), 0, 1, 0), Image.BILINEAR
    )
    ink = np.asarray(image) > 127
    d = (far(ink) - far(~ink)) / n
    d = d.reshape(SIDE, FINE, SIDE, FINE).mean((1, 3))
    out[c] = np.clip(np.round((d / REACH * 0.5 + 0.5) * 255), 0, 255)
open(sys.argv[2], "wb").write(out.tobytes())
