"""Make the logo files the app and the Windows installer use, from branding/Amatla-logo.png.

Run from the repository root:  python app/packaging/make_brand_images.py   (needs Pillow)

- app/assets/amatla-logo-512.png, -128.png  logo with transparent corners (built into the app)
- app/packaging/amatla.ico                  installer, shortcut and uninstall icon
- app/packaging/wizard-small-*.bmp          logo at the top right of the installer pages
- app/packaging/wizard-large-*.bmp          panel on the welcome and finish pages
"""
from pathlib import Path
from PIL import Image

ROOT = Path(__file__).resolve().parents[2]
SRC = ROOT / "branding" / "Amatla-logo.png"
ASSETS = ROOT / "app" / "assets"
PKG = ROOT / "app" / "packaging"
BLUE = (76, 179, 249)


def logo() -> Image.Image:
    """The logo with its white corners made transparent."""
    im = Image.open(SRC).convert("RGBA")
    w, h = im.size
    px = im.load()
    r_max = 140  # the rounded corners fit in this square
    for y in range(h):
        for x in range(w):
            if min(x, w - 1 - x) >= r_max or min(y, h - 1 - y) >= r_max:
                continue
            r = px[x, y][0]
            a = max(0.0, min(1.0, (253 - r) / (253 - BLUE[0])))
            px[x, y] = (*BLUE, round(a * 255))
    return im


def on(bg, im: Image.Image, size, box) -> Image.Image:
    """`im` resized to `box` and centered on a `size` canvas of color `bg` (no alpha, for BMP)."""
    canvas = Image.new("RGB", size, bg)
    small = im.resize(box, Image.LANCZOS)
    canvas.paste(small, ((size[0] - box[0]) // 2, (size[1] - box[1]) // 2), small)
    return canvas


def main():
    im = logo()
    ASSETS.mkdir(exist_ok=True)
    for n in (512, 128):
        im.resize((n, n), Image.LANCZOS).save(ASSETS / f"amatla-logo-{n}.png", optimize=True)

    im.resize((256, 256), Image.LANCZOS).save(
        PKG / "amatla.ico", sizes=[(16, 16), (24, 24), (32, 32), (48, 48), (64, 64), (128, 128), (256, 256)]
    )

    # Inno Setup picks the size that fits the screen scaling (100% … 200%).
    for scale, n in [(100, 55), (125, 69), (150, 83), (175, 96), (200, 110)]:
        on((255, 255, 255), im, (n, n), (n, n)).save(PKG / f"wizard-small-{scale}.bmp")
    # The large panel uses the logo's inside (no rounded corners), so its blue blends with the panel.
    inner = im.crop((140, 0, im.width - 140, im.height))
    edge = inner.convert("RGB").resize((1, 1), Image.BOX, box=(0, 0, 20, inner.height)).getpixel((0, 0))
    for scale in (100, 125, 150, 175, 200):
        w, h = round(164 * scale / 100), round(314 * scale / 100)
        bw = round(w * 0.9)
        on(edge, inner, (w, h), (bw, round(bw * inner.height / inner.width))).save(PKG / f"wizard-large-{scale}.bmp")


if __name__ == "__main__":
    main()
