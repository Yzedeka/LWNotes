"""Generate LW Notes Windows icons into assets/. Requires Pillow."""

from pathlib import Path

from PIL import Image, ImageDraw

ROOT = Path(__file__).resolve().parent.parent
ASSETS = ROOT / "assets"
ASSETS.mkdir(parents=True, exist_ok=True)

YELLOW = (251, 192, 45, 255)
INK = (24, 22, 15, 255)


def rounded_line(draw, start, end, width):
    draw.line([start, end], fill=INK, width=width)
    radius = width / 2
    for x, y in (start, end):
        draw.ellipse((x - radius, y - radius, x + radius, y + radius), fill=INK)


def draw_mark_icon(size):
    """The note-style icon: golden tile with +, −, × like the sticky note itself."""
    scale = size / 512
    image = Image.new("RGBA", (size, size), (0, 0, 0, 0))
    draw = ImageDraw.Draw(image)
    draw.rounded_rectangle((0, 0, size - 1, size - 1), radius=max(2, round(104 * scale)), fill=YELLOW)
    stroke = max(2, round(27 * scale))

    cx = cy = 92 * scale
    arm = 62 * scale
    rounded_line(draw, (cx - arm, cy), (cx + arm, cy), stroke)
    rounded_line(draw, (cx, cy - arm), (cx, cy + arm), stroke)
    rounded_line(draw, (326 * scale, 92 * scale), (382 * scale, 92 * scale), stroke)
    x0, y0, x1, y1 = 428 * scale, 62 * scale, 482 * scale, 116 * scale
    rounded_line(draw, (x0, y0), (x1, y1), stroke)
    rounded_line(draw, (x1, y0), (x0, y1), stroke)
    return image


def draw_tray_icon(size=64):
    """A simpler, bolder tile so the tray icon stays legible at 16 px."""
    image = Image.new("RGBA", (size, size), (0, 0, 0, 0))
    draw = ImageDraw.Draw(image)
    draw.rounded_rectangle((1, 1, size - 2, size - 2), radius=round(size * 0.25), fill=YELLOW)
    stroke = round(size * 0.145)
    c = size / 2
    arm = size * 0.27
    rounded_line(draw, (c - arm, c), (c + arm, c), stroke)
    rounded_line(draw, (c, c - arm), (c, c + arm), stroke)
    return image


def main():
    draw_mark_icon(512).save(ASSETS / "icon.png")
    draw_mark_icon(256).save(
        ASSETS / "icon.ico",
        format="ICO",
        sizes=[(16, 16), (24, 24), (32, 32), (48, 48), (64, 64), (128, 128), (256, 256)],
    )
    draw_tray_icon(256).save(
        ASSETS / "tray.ico",
        format="ICO",
        sizes=[(16, 16), (20, 20), (24, 24), (32, 32), (48, 48), (64, 64)],
    )
    draw_tray_icon(64).save(ASSETS / "tray.png")
    print(f"Icons written to {ASSETS}")


if __name__ == "__main__":
    main()
