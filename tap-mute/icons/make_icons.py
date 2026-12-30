"""Draws the thumbs-up icons. Needs Pillow. Run from this folder: python make_icons.py"""
from PIL import Image, ImageDraw

S = 1024
SIZES = [(n, n) for n in (16, 20, 24, 32, 40, 48, 64, 128, 256)]

def hand(fill, line, cuff, width):
    im = Image.new("RGBA", (S, S))
    d = ImageDraw.Draw(im)
    def blob(grow, colour):
        g = grow
        # thumb: a thick stroke from the fist up to a round tip
        for a, b, r0, r1 in [((400, 560), (520, 330), 110, 88), ((520, 330), (545, 190), 88, 80)]:
            for i in range(61):
                t = i / 60
                r = r0 + (r1 - r0) * t
                x, y = a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t
                d.ellipse((x - r - g, y - r - g, x + r + g, y + r + g), fill=colour)
        d.rounded_rectangle((300 - g, 440 - g, 720 + g, 900 + g), 80 + g, fill=colour)
    fingers = [(560, 415, 900, 545), (560, 535, 925, 665), (560, 655, 895, 785), (560, 775, 850, 900)]
    blob(width, line)
    for x0, y0, x1, y1 in fingers:
        d.rounded_rectangle((x0 - width, y0 - width, x1 + width, y1 + width), 65 + width, fill=line)
    blob(0, fill)
    for x0, y0, x1, y1 in fingers:
        d.rounded_rectangle((x0, y0, x1, y1), 62, fill=line)
        d.rounded_rectangle((x0 - 20, y0 + width // 2, x1, y1 - width // 2), 55, fill=fill)
    d.rounded_rectangle((90 - width, 440 - width, 270 + width, 920 + width), 45 + width, fill=line)
    d.rounded_rectangle((90, 440, 270, 920), 45, fill=cuff)
    return im

def badge(disc, slash):
    im = Image.new("RGBA", (S, S))
    d = ImageDraw.Draw(im)
    d.ellipse((8, 8, S - 8, S - 8), fill=disc)
    h = hand("white", disc, "white", 26).resize((700, 700), Image.LANCZOS)
    im.alpha_composite(h, (165, 135))
    if slash:
        d.line((215, 215, 809, 809), fill=disc, width=170)
        d.line((190, 190, 834, 834), fill="white", width=80)
    return im

def save(im, name):
    im.resize((256, 256), Image.LANCZOS).save(name, sizes=SIZES)

app = hand("#ffcc33", "#5a3a00", "#2f7de1", 26)
live, muted = badge("#1e9e4a", False), badge("#d3222f", True)
save(app, "app.ico"); save(live, "live.ico"); save(muted, "muted.ico")

if __name__ == "__main__":
    import sys
    if len(sys.argv) > 1:
        sheet = Image.new("RGB", (900, 340), "#e8e8e8")
        for i, im in enumerate((app, live, muted)):
            for size, x, y in ((256, 10, 10), (32, 10, 285), (16, 60, 293)):
                small = im.resize((size, size), Image.LANCZOS)
                sheet.paste(small, (i * 300 + x, y), small)
        sheet.save(sys.argv[1])
