# Dark backdrops and final compositing for IdleFrame's chrome themes.
#
#   python art-src/backdrop.py <theme> <chrome.png> <out.jpg> [size]
#
# Behind the path-traced chrome (chrome.py, transparent PNG) goes a near-black
# plate with:
#   * faint handwritten script in an Arabic calligraphic style, drawn here with
#     a broad pen. It is asemic: shaped like Arabic writing (connected strokes
#     on a baseline, tall alifs, bowls, swashes, nib-shaped dots) but it spells
#     nothing, so no text is misquoted or put behind the stats;
#   * for seraph and nova, an etched angel: a public-domain Gustave Dore
#     engraving from Wikimedia Commons (see art-src/web/CREDITS.md), turned to
#     pale lines on black and faded into the dark;
#   * a little grain.

import math, random, sys, os
from PIL import Image, ImageDraw, ImageFilter, ImageChops, ImageOps

theme, chrome_path, out = sys.argv[1], sys.argv[2], sys.argv[3]
N = int(sys.argv[4]) if len(sys.argv) > 4 else 3840
HERE = os.path.dirname(os.path.abspath(__file__))
rng = random.Random({"sigil": 11, "seraph": 23, "nova": 37}.get(theme, 5))

# ---- asemic Arabic-style script, drawn with a broad nib


class Pen:
    def __init__(self, draw, nib, angle):
        self.d = draw
        a = math.radians(angle)
        self.n = (math.cos(a) * nib / 2, -math.sin(a) * nib / 2)

    def path(self, pts, fill):
        nx, ny = self.n
        for (x0, y0), (x1, y1) in zip(pts, pts[1:]):
            self.d.polygon([(x0 - nx, y0 - ny), (x0 + nx, y0 + ny), (x1 + nx, y1 + ny), (x1 - nx, y1 - ny)], fill=fill)

    def dot(self, x, y, s, fill):
        self.d.polygon([(x, y - s), (x + s * 0.8, y), (x, y + s), (x - s * 0.8, y)], fill=fill)


def bez(p0, p1, p2, p3, n=18):
    out = []
    for i in range(n + 1):
        t = i / n
        u = 1 - t
        out.append((u**3 * p0[0] + 3 * u * u * t * p1[0] + 3 * u * t * t * p2[0] + t**3 * p3[0],
                    u**3 * p0[1] + 3 * u * u * t * p1[1] + 3 * u * t * t * p2[1] + t**3 * p3[1]))
    return out


def word(pen, x, y, h, fill):
    """One word, written right to left from x on baseline y; returns where it ends."""
    letters = rng.randint(2, 6)
    for i in range(letters):
        kind = rng.choices(["join", "alif", "bowl", "loop", "teeth", "rise"], [3, 2, 1.2, 1.2, 1, 1.5])[0]
        if kind == "join":
            w = h * rng.uniform(0.5, 1.4)
            pen.path(bez((x, y), (x - w * 0.3, y + h * 0.04), (x - w * 0.7, y + h * 0.04), (x - w, y)), fill)
            x -= w
        elif kind == "alif":
            top = y - h * rng.uniform(2.2, 3.0)
            lean = h * rng.uniform(0.05, 0.25)
            pen.path(bez((x, y), (x + lean * 0.2, y - h), (x + lean * 0.8, top + h), (x + lean, top)), fill)
            pen.path(bez((x, y), (x - h * 0.2, y + h * 0.05), (x - h * 0.4, y), (x - h * 0.5, y)), fill)
            x -= h * 0.5
        elif kind == "rise":
            top = y - h * rng.uniform(0.7, 1.2)
            pen.path(bez((x, y), (x - h * 0.1, y - h * 0.4), (x - h * 0.05, top), (x - h * 0.15, top)), fill)
            pen.path(bez((x, y), (x - h * 0.3, y + h * 0.05), (x - h * 0.5, y), (x - h * 0.6, y)), fill)
            x -= h * 0.6
        elif kind == "bowl":
            w = h * rng.uniform(1.0, 1.6)
            d = h * rng.uniform(0.6, 1.1)
            pen.path(bez((x, y), (x - w * 0.1, y + d * 1.3), (x - w * 0.9, y + d * 1.3), (x - w, y - h * 0.3)), fill)
            x -= w * 0.95
        elif kind == "loop":
            r = h * rng.uniform(0.3, 0.45)
            pts = [(x - r + r * math.cos(a), y - r * 0.9 + r * 0.9 * math.sin(a)) for a in [i2 / 16 * math.tau for i2 in range(17)]]
            pen.path(pts, fill)
            pen.path(bez((x - r, y), (x - r * 1.5, y + h * 0.03), (x - r * 2.2, y), (x - r * 2.6, y)), fill)
            x -= r * 2.6
        else:  # teeth
            for k in range(3):
                pen.path(bez((x, y), (x, y - h * 0.45), (x - h * 0.25, y - h * 0.45), (x - h * 0.3, y)), fill)
                x -= h * 0.3
        if rng.random() < 0.45:
            n = rng.choice([1, 1, 2, 3])
            above = rng.random() < 0.65
            for k in range(n):
                dx = x + h * (0.25 + 0.3 * k)
                dy = y - h * 1.1 if above else y + h * 0.75
                if n == 3 and k == 2:
                    dx, dy = x + h * 0.4, dy - h * 0.35 * (1 if above else -1)
                pen.dot(dx, dy, h * 0.14, fill)
    # an ending: a tail sweeping down and back, or a short stop
    if rng.random() < 0.5:
        w = h * rng.uniform(1.4, 2.6)
        pen.path(bez((x, y), (x - w * 0.3, y + h * 0.9), (x - w * 0.9, y + h * 0.8), (x - w, y - h * 0.2)), fill)
        x -= w
    return x


def script_block(img, x, y, width, lines, h, alpha, angle=0.0):
    """Lines of script, right-aligned at x, as pale ink on a transparent layer."""
    s = 2  # draw at 2x, then shrink, for clean edges
    w2, h2 = int(width * s + h * s * 8), int(lines * h * s * 4.2 + h * s * 6)
    layer = Image.new("L", (w2, h2), 0)
    pen = Pen(ImageDraw.Draw(layer), max(1.5, h * s * 0.32), 70)
    for li in range(lines):
        cx = w2 - h * s * 3
        by = h * s * 4 + li * h * s * 4.2
        end = cx - width * s * rng.uniform(0.75, 1.0)
        while cx > end:
            cx = word(pen, cx, by, h * s, 255) - h * s * rng.uniform(0.9, 1.6)
    layer = layer.resize((w2 // s, h2 // s), Image.LANCZOS)
    if angle:
        layer = layer.rotate(angle, resample=Image.BICUBIC, expand=True)
    layer = layer.point(lambda v: int(v * alpha))
    img.paste(Image.new("L", layer.size, 255), (int(x - layer.width), int(y)), layer)


def script_layer():
    ink = Image.new("L", (N, N), 0)
    k = N / 3840
    # a few lines of large calligraphy, very faint
    for _ in range(4):
        script_block(ink, rng.uniform(0.35, 1.05) * N, rng.uniform(-0.05, 0.85) * N, rng.uniform(900, 1800) * k, rng.randint(1, 2), rng.uniform(55, 90) * k, 0.13, rng.uniform(-8, 8))
    # blocks of handwriting, like notes in the margins of a page
    for _ in range(14):
        script_block(ink, rng.uniform(0.15, 1.05) * N, rng.uniform(-0.03, 0.92) * N, rng.uniform(380, 900) * k, rng.randint(3, 8), rng.uniform(13, 22) * k, 0.3, rng.uniform(-6, 6))
    return ink


# ---- an engraving turned to pale lines on black


def etched(path, height, cx, cy, strength):
    src = Image.open(path).convert("L")
    src = src.resize((int(src.width * height / src.height), height), Image.LANCZOS)
    inv = ImageOps.invert(src)
    # keep the linework, drop the broad tone
    lines = ImageChops.subtract(inv, inv.filter(ImageFilter.GaussianBlur(height / 220)), scale=1.0, offset=0)
    lines = ImageOps.autocontrast(lines, cutoff=1)
    lines = lines.point(lambda v: min(255, int(max(0, v - 40) * 1.6)))
    tone = inv.point(lambda v: int(v * 0.06))
    e = ImageChops.lighter(lines, tone)
    # fade it out well inside its own edges (no frame, no margins)
    mask = Image.new("L", e.size, 0)
    ImageDraw.Draw(mask).ellipse([e.width * 0.2, e.height * 0.17, e.width * 0.8, e.height * 0.83], fill=255)
    mask = mask.filter(ImageFilter.GaussianBlur(height / 14))
    e = ImageChops.multiply(e, mask).point(lambda v: int(v * strength))
    layer = Image.new("L", (N, N), 0)
    layer.paste(e, (int(cx - e.width / 2), int(cy - e.height / 2)))
    return layer


back = script_layer()
if theme == "seraph":
    back = ImageChops.lighter(back, etched(os.path.join(HERE, "web", "Paradiso-Canto-31.jpg"), int(N * 0.8), N * 0.6, N * 0.48, 0.42))
elif theme == "nova":
    back = ImageChops.lighter(back, etched(os.path.join(HERE, "web", "Paradise-Lost-12.jpg"), int(N * 0.8), N * 0.45, N * 0.5, 0.42))

# grain and a slight darkening to the corners
noise = Image.effect_noise((N, N), 18).point(lambda v: max(0, v - 128) // 6)
back = ImageChops.add(back, noise)
vig = Image.new("L", (N, N), 0)
ImageDraw.Draw(vig).ellipse([-N * 0.25, -N * 0.25, N * 1.25, N * 1.25], fill=255)
vig = vig.filter(ImageFilter.GaussianBlur(N / 8))
back = ImageChops.multiply(back, vig)
# pale ink tinted the faintest warm grey, on near-black
base = Image.merge("RGB", [back.point(lambda v, k=k: int(4 + v * k)) for k in (0.92, 0.9, 0.86)])

# ---- the chrome on top, with a soft shadow so it stands off the page
chrome = Image.open(chrome_path).convert("RGBA")
if chrome.size != (N, N):
    chrome = chrome.resize((N, N), Image.LANCZOS)
a = chrome.getchannel("A")
shadow = a.filter(ImageFilter.GaussianBlur(N / 300)).point(lambda v: 255 - int(v * 0.85))
base = ImageChops.multiply(base, Image.merge("RGB", [shadow] * 3))
# a touch darker than the raw render, so it doesn't glare
rgb = chrome.convert("RGB").point(lambda v: int(v * 0.82))
base.paste(rgb, (0, 0), a)
base.save(out, quality=93, optimize=True)
print("wrote", out)
