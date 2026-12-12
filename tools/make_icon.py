"""Draws the IdleFrame icon: a framed night scene (moon over two ridges).

    python tools/make_icon.py      -> assets/icon.ico, assets/icon.png
"""
from pathlib import Path
from PIL import Image, ImageChops, ImageDraw

OUT = Path(__file__).resolve().parent.parent / "assets"


def draw(size: int) -> Image.Image:
    small = size <= 32  # fewer, bolder shapes so it still reads in the tray
    ss = 8 if size <= 64 else 4
    n = size * ss
    img = Image.new("RGBA", (n, n), (0, 0, 0, 0))

    def box(a, b, c, d):
        return [a * n, b * n, c * n, d * n]

    mask = Image.new("L", (n, n), 0)
    ImageDraw.Draw(mask).rectangle(box(0.03, 0.03, 0.97, 0.97), fill=255)

    # night sky, lighter towards the horizon
    sky = Image.new("RGBA", (n, n))
    d = ImageDraw.Draw(sky)
    for y in range(n):
        v = int(12 + 24 * y / n)
        d.line([(0, y), (n, y)], fill=(v, v, v, 255))

    # crescent moon
    moon = Image.new("L", (n, n), 0)
    md = ImageDraw.Draw(moon)
    cx, cy, r = (0.66, 0.33, 0.17) if small else (0.67, 0.31, 0.13)
    md.ellipse(box(cx - r, cy - r, cx + r, cy + r), fill=255)
    md.ellipse(box(cx - r * 1.55, cy - r * 1.2, cx + r * 0.45, cy + r * 0.8), fill=0)
    sky.paste((236, 236, 236, 255), (0, 0), moon)

    d = ImageDraw.Draw(sky)
    far = [(0, 0.68), (0.20, 0.52), (0.34, 0.60), (0.54, 0.42), (0.74, 0.62), (0.86, 0.55), (1, 0.66)]
    near = [(0, 0.86), (0.28, 0.66), (0.50, 0.82), (0.72, 0.70), (1, 0.84)]
    for ridge, shade in ((far, 150 if small else 112), (near, 72 if small else 52)):
        d.polygon([(x * n, y * n) for x, y in ridge] + [(n, n), (0, n)], fill=(shade, shade, shade, 255))

    if not small:  # frame brackets, the "Frame" in IdleFrame
        w = int(0.022 * n)
        a, b, ln = 0.15, 0.85, 0.15
        for pts in (
            [(a, a + ln), (a, a), (a + ln, a)],
            [(b - ln, b), (b, b), (b, b - ln)],
        ):
            d.line([(x * n, y * n) for x, y in pts], fill=(222, 222, 222, 255), width=w)

    img.paste(sky, (0, 0), mask)
    # hairline rim so the dark tile stands out on a dark taskbar
    rim = max(int(n * (0.05 if small else 0.012)), ss)
    edge = Image.new("RGBA", (n, n), (0, 0, 0, 0))
    ImageDraw.Draw(edge).rectangle(
        box(0.03, 0.03, 0.97, 0.97), outline=(255, 255, 255, 110 if small else 62), width=rim
    )
    img.alpha_composite(edge)
    img.putalpha(ImageChops.darker(img.getchannel("A"), mask))
    return img.resize((size, size), Image.LANCZOS)


if __name__ == "__main__":
    OUT.mkdir(exist_ok=True)
    sizes = [256, 128, 64, 48, 40, 32, 24, 20, 16]
    images = [draw(s) for s in sizes]
    images[0].save(OUT / "icon.ico", sizes=[(s, s) for s in sizes], append_images=images[1:])
    images[0].save(OUT / "icon.png", optimize=True)
