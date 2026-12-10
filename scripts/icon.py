# Draws the app icon into src-tauri/icons: a black LED panel with its dots in a staggered grid, the play triangle lit
# white and one dot red. Sizes up to 48 px are drawn on their own (fewer, bigger dots, no unlit ones) so they stay sharp.
# Run: python scripts/icon.py   (needs Pillow)
import math
import os
from PIL import Image, ImageDraw

BG, RIM, DIM, LIT, RED = (13, 13, 13, 255), (50, 50, 50, 255), (29, 29, 29, 255), (245, 245, 245, 255), (255, 61, 51, 255)
SS = 4  # drawn this many times bigger, then scaled down, for smooth edges


def draw(size):
    k = SS
    im = Image.new("RGBA", (1024 * k, 1024 * k), (0, 0, 0, 0))
    d = ImageDraw.Draw(im)
    small = size <= 48
    m, r, rim = (40, 220, 0 if size <= 20 else 16) if small else (56, 212, 8)
    d.rounded_rectangle([m * k, m * k, (1024 - m) * k, (1024 - m) * k], radius=r * k, fill=RIM)
    d.rounded_rectangle([(m + rim) * k, (m + rim) * k, (1024 - m - rim) * k, (1024 - m - rim) * k], radius=(r - rim) * k, fill=BG)

    def dot(x, y, rad, col):
        d.ellipse([(x - rad) * k, (y - rad) * k, (x + rad) * k, (y + rad) * k], fill=col)

    if size <= 20:
        # dots blur together this small, so the triangle is solid
        h = 560
        w = h * math.sqrt(3) / 2
        x = 512 - w / 2 + w * 0.1
        d.polygon([(x * k, (512 - h / 2) * k), (x * k, (512 + h / 2) * k), ((x + w) * k, 512 * k)], fill=LIT)
        dot(1024 - m - 190, m + 190, 45, RED)
    elif small:
        n, p = 4, 196
        q = p * math.sqrt(3) / 2
        w = (n - 1) * q
        x0 = 512 - w / 2 + w * 0.1  # a touch right of center looks centered
        for i in range(n):
            for j in range(n - i):
                dot(x0 + i * q, 512 + (j - (n - i - 1) / 2) * p, p * 0.37, LIT)
        dot(1024 - m - 190, m + 190, 45, RED)
    else:
        n, p = 7, 90  # dots down the triangle's back, and their pitch
        q = p * math.sqrt(3) / 2
        rad = p * 0.33
        # columns sit at 512 + (c + .5) q, so the triangle's box lands half a column right of center
        back = -(n // 2)
        inner = m + rim + rad + 20
        rr = r - (inner - m)

        def inside(x, y):
            cx = min(max(x, inner + rr), 1024 - inner - rr)
            cy = min(max(y, inner + rr), 1024 - inner - rr)
            return (x - cx) ** 2 + (y - cy) ** 2 <= rr * rr

        lit, dim = [], []
        for c in range(-8, 8):
            x = 512 + (c + 0.5) * q
            for j in range(-8, 9):
                yr = j + (0.5 if (c - back) % 2 else 0)
                y = 512 + yr * p
                i = c - back
                if 0 <= i < n and abs(yr) <= (n - i - 1) / 2 + 1e-6:
                    lit.append((x, y))
                elif inside(x, y) and abs(yr) <= 4:
                    dim.append((x, y))
        red = max(dim, key=lambda t: t[0] - t[1])
        dim.remove(red)
        for x, y in dim:
            dot(x, y, rad, DIM)
        for x, y in lit:
            dot(x, y, rad, LIT)
        dot(*red, rad, RED)
    return im.resize((size, size), Image.LANCZOS)


if __name__ == "__main__":
    out = os.path.join(os.path.dirname(__file__), "..", "src-tauri", "icons")
    for f in sorted(os.listdir(out)):
        if f.endswith(".png"):
            draw(Image.open(os.path.join(out, f)).width).save(os.path.join(out, f))
    sizes = [16, 20, 24, 32, 40, 48, 64, 128, 256]
    imgs = [draw(s) for s in sizes]
    imgs[-1].save(os.path.join(out, "icon.ico"), sizes=[(s, s) for s in sizes], append_images=imgs[:-1])
    draw(1024).save(os.path.join(out, "icon.icns"), append_images=[draw(s) for s in (16, 32, 64, 128, 256, 512)])
