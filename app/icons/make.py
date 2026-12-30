"""Makes icon.ico and icon.png from the app icon of the identity.

    python app/icons/make.py "path/to/eden identity"

Windows shows icons as they are, so the corners are rounded here. In small sizes
the sun fills more of the tile, or its rays would blur. Needs Pillow.
"""
import io, struct, sys
from pathlib import Path
from PIL import Image, ImageDraw

here = Path(__file__).parent
art = Image.open(Path(sys.argv[1]) / "logo/app-icon/eden-app-icon-night.png").convert("RGB")


def tile(size):
    # The sun is 676 of 1024 wide. Cropping makes it larger, never redrawn.
    keep = 1024 if size > 48 else 860 if size > 24 else 760
    edge = (1024 - keep) // 2
    image = art.crop((edge, edge, edge + keep, edge + keep)).convert("RGBA")
    mask = Image.new("L", (keep, keep))
    ImageDraw.Draw(mask).rounded_rectangle((0, 0, keep - 1, keep - 1), keep * 0.22, fill=255)
    image.putalpha(mask)
    return image.resize((size, size), Image.Resampling.LANCZOS)


sizes = [16, 20, 24, 32, 40, 48, 64, 128, 256]
files = []
for size in sizes:
    out = io.BytesIO()
    tile(size).save(out, "PNG", optimize=True)
    files.append(out.getvalue())
at = 6 + 16 * len(sizes)
head = struct.pack("<HHH", 0, 1, len(sizes))
for size, data in zip(sizes, files):
    head += struct.pack("<BBBBHHII", size % 256, size % 256, 0, 0, 1, 32, len(data), at)
    at += len(data)
(here / "icon.ico").write_bytes(head + b"".join(files))
(here / "icon.png").write_bytes(files[-1])
