"""Printed graphics for prop recipes (mastheads, sign faces, stickers),
drawn with PIL so a recipe stays one self-contained script. Every label
gets a little wear: faded ink, scuffs, dirt at the bottom."""
import math, random
from PIL import Image, ImageDraw, ImageFilter, ImageFont

SANS = '/usr/share/fonts/truetype/dejavu/DejaVuSans-Bold.ttf'
SANS_C = '/usr/share/fonts/truetype/dejavu/../liberation/LiberationSans-Bold.ttf'
SERIF = '/usr/share/fonts/truetype/dejavu/DejaVuSerif-Bold.ttf'
SERIF_C = '/usr/share/fonts/truetype/dejavu/../liberation/LiberationSerif-Bold.ttf'
REG = '/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf'

def font(path, px):
    return ImageFont.truetype(path, int(px))

def fit_text(draw, box, text, path, fill, max_px=None, anchor='mm'):
    """Largest font size for `text` inside box (x0, y0, x1, y1), centred."""
    x0, y0, x1, y1 = box
    px = max_px or (y1 - y0)
    while px > 4:
        f = font(path, px)
        l, t, r, b = draw.textbbox((0, 0), text, font=f, anchor='lt')
        if r - l <= x1 - x0 and b - t <= y1 - y0: break
        px -= 1
    draw.text((x0 if anchor[0] == 'l' else (x0 + x1) / 2, (y0 + y1) / 2), text, font=f, fill=fill, anchor=anchor)
    return f

def wear(img, seed, amount=1.0, dirt_bottom=0.15):
    """Fade, scuff and dirty a label in place-ish (returns a new image)."""
    rnd = random.Random(seed)
    w, h = img.size
    img = img.convert('RGB')
    # Sun fade: blend a little toward warm grey.
    fade = Image.new('RGB', (w, h), (200, 196, 186))
    img = Image.blend(img, fade, 0.06 * amount)
    d = ImageDraw.Draw(img, 'RGBA')
    # Scuffs: short light strokes.
    for _ in range(int(40 * amount)):
        x, y = rnd.uniform(0, w), rnd.uniform(0, h)
        a = rnd.uniform(0, math.pi); L = rnd.uniform(0.01, 0.06) * w
        d.line([(x, y), (x + L * math.cos(a), y + L * math.sin(a))], fill=(235, 232, 225, rnd.randint(30, 90)), width=max(1, w // 400))
    # Dirt: speckles, denser at the bottom.
    for _ in range(int(900 * amount)):
        x = rnd.uniform(0, w); y = h * (1 - rnd.random() ** 2.5)
        r = rnd.uniform(0.5, 2.0) * w / 600
        d.ellipse([x - r, y - r, x + r, y + r], fill=(40, 34, 26, rnd.randint(20, 70)))
    if dirt_bottom > 0:
        grad = Image.linear_gradient('L').resize((w, h))
        grad = grad.point(lambda v: int(max(0, v - 255 * (1 - dirt_bottom)) / dirt_bottom * 0.45) if dirt_bottom else 0)
        img = Image.composite(Image.new('RGB', (w, h), (60, 52, 40)), img, grad)
    return img.filter(ImageFilter.GaussianBlur(w / 1400))

def newspaper(path, seed=1, size=(620, 560), title='COURIER'):
    """A folded front page seen through a news box window."""
    rnd = random.Random(seed)
    w, h = size
    img = Image.new('RGB', size, (226, 222, 210))
    d = ImageDraw.Draw(img)
    fit_text(d, (20, 12, w - 20, 92), title, SERIF, (20, 20, 22))
    d.line([(20, 100), (w - 20, 100)], fill=(30, 30, 30), width=3)
    d.line([(20, 106), (w - 20, 106)], fill=(30, 30, 30), width=1)
    fit_text(d, (24, 120, w - 24, 190), 'HARBOR BRIDGE REOPENS', SANS_C, (15, 15, 15))
    # Photo block with soft shapes.
    px0, py0, px1, py1 = 24, 205, int(w * 0.62), 470
    photo = Image.new('RGB', (px1 - px0, py1 - py0), (90, 96, 104))
    pd = ImageDraw.Draw(photo)
    for _ in range(14):
        x, y = rnd.uniform(0, photo.width), rnd.uniform(0, photo.height)
        r = rnd.uniform(15, 70); g = rnd.randint(40, 170)
        pd.ellipse([x - r, y - r * 0.7, x + r, y + r * 0.7], fill=(g, g + rnd.randint(-10, 10), g + rnd.randint(0, 25)))
    img.paste(photo.filter(ImageFilter.GaussianBlur(6)), (px0, py0))
    # Columns of body text as grey lines.
    def column(x0, x1, y0, y1):
        y = y0
        while y < y1:
            L = x1 - x0 if rnd.random() > 0.12 else (x1 - x0) * rnd.uniform(0.3, 0.8)
            d.line([(x0, y), (x0 + L, y)], fill=(110, 108, 104), width=3)
            y += 9
    column(px1 + 14, w - 24, 205, h - 20)
    column(24, px1, 482, h - 20)
    return wear(img, seed, 0.5, 0.0).save(path)

def masthead(path, name, tagline, bg, ink, seed=2, size=(800, 560), serif=True):
    """A news box's front advertising card."""
    w, h = size
    img = Image.new('RGB', size, bg)
    d = ImageDraw.Draw(img)
    d.rectangle([14, 14, w - 15, h - 15], outline=ink, width=8)
    words = name.split()
    top = fit_text(d, (50, 60, w - 50, 230), words[0], SANS if not serif else SERIF, ink)
    if len(words) > 1:
        d.rectangle([50, 250, w - 50, 420], fill=ink)
        fit_text(d, (70, 262, w - 70, 408), ' '.join(words[1:]), SANS, bg)
    fit_text(d, (60, 445, w - 60, 520), tagline, SANS_C, ink)
    return wear(img, seed, 1.0).save(path)

def strip(path, text, bg, ink, seed=3, size=(800, 90), path_font=SANS_C):
    w, h = size
    img = Image.new('RGB', size, bg)
    d = ImageDraw.Draw(img)
    fit_text(d, (20, 10, w - 20, h - 10), text, path_font, ink)
    return wear(img, seed, 0.6, 0.0).save(path)

def sticker(path, text, bg, ink, seed=4, size=(300, 300), round_=False):
    w, h = size
    img = Image.new('RGB', size, bg)
    d = ImageDraw.Draw(img)
    fit_text(d, (20, 20, w - 20, h - 20), text, SANS_C, ink)
    return wear(img, seed, 1.5, 0.0).save(path)

def octagon(cx, cy, r_flat, rot=math.pi / 8):
    """Regular octagon with flats horizontal and vertical (r_flat: centre to flat)."""
    R = r_flat / math.cos(math.pi / 8)
    return [(cx + R * math.cos(rot + k * math.pi / 4), cy + R * math.sin(rot + k * math.pi / 4)) for k in range(8)]

def stop_face(path, seed=11, size=1024, red=(146, 16, 26)):
    """MUTCD R1-1, 30 in: red octagon, 3/4 in white border 1/2 in in from
    the edge, 10 in white legend. The square image spans the sign's flats."""
    S = size * 2
    img = Image.new('RGB', (S, S), (200, 200, 200))
    d = ImageDraw.Draw(img)
    u = S / 30.0                                  # pixels per inch
    d.polygon(octagon(S / 2, S / 2, 15 * u), fill=red)
    d.polygon(octagon(S / 2, S / 2, 14.5 * u), fill=(236, 236, 232))
    d.polygon(octagon(S / 2, S / 2, 13.75 * u), fill=red)
    # Legend: a heavy sans, squeezed to the narrow highway alphabet.
    f = font(SANS, 12 * u)
    l, t, r, b = d.textbbox((0, 0), 'STOP', font=f, anchor='lt')
    txt = Image.new('L', (r - l + 20, b - t + 20), 0)
    ImageDraw.Draw(txt).text((10 - l, 10 - t), 'STOP', font=f, fill=255, anchor='lt')
    txt = txt.crop(txt.getbbox())
    txt = txt.resize((int(20 * u), int(10 * u)), Image.LANCZOS)
    img.paste((236, 236, 232), (int(S / 2 - txt.width / 2), int(S / 2 - txt.height / 2)), txt)
    img = img.resize((size, size), Image.LANCZOS)
    # Sun-faded sheeting is blotchy and pinker at the top.
    rnd = random.Random(seed)
    blot = Image.new('L', (32, 32))
    blot.putdata([rnd.randint(0, 255) for _ in range(32 * 32)])
    blot = blot.resize((size, size), Image.BICUBIC).filter(ImageFilter.GaussianBlur(size / 40))
    grad = Image.linear_gradient('L').resize((size, size)).point(lambda v: 255 - v)
    mask = Image.blend(blot, grad, 0.5).point(lambda v: int(max(0, v - 110) * 0.35))
    img = Image.composite(Image.new('RGB', (size, size), (190, 95, 95)), img, mask)
    return wear(img, seed, 0.8, 0.08).save(path)
