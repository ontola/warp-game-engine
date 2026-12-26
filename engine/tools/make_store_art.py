#!/usr/bin/env python3
"""Cover, icon and screenshots of some games from pictures of their check scripts.

    python3 engine/tools/make_store_art.py SHOTS [GAME...]

SHOTS holds one folder per check script, named GAME-SCRIPT, with the pictures
`warp script games/GAME games/GAME/scripts/SCRIPT.json --out SHOTS/GAME-SCRIPT`
wrote (pocket-aces with --players 4). Crops are left, top, right, bottom in
parts of the picture.
"""
import pathlib
import sys

from PIL import Image, ImageDraw, ImageFont

GAMES = pathlib.Path(__file__).resolve().parents[2] / "games"
FALLBACK = GAMES / "goose-trail/fonts/Cinzel-Bold.ttf"
ART = {
    "volley-trouble": {
        "title": "VOLLEY\nTROUBLE", "font": None,
        "cover": ("shots/act.png", (0.60, 0.12, 0.98, 1.0)),
        "icon": ("shots/act.png", (0.69, 0.33, 0.95, 0.80)),
        "shots": ["shots/b.png", "shots/e.png", "shots/a.png", "shots/f.png"],
    },
    "bubble-buddies": {
        "title": "BUBBLE\nBUDDIES", "font": None,
        "cover": ("shots/a.png", (0.05, 0.08, 0.50, 1.0)),
        "icon": ("shots/a.png", (0.09, 0.45, 0.33, 0.95)),
        "shots": ["shots/a.png", "shots/d.png", "shots/f.png", "shots/b.png"],
    },
    "neon-trails": {
        "title": "NEON\nTRAILS", "font": None,
        "cover": ("shots/c.png", (0.25, 0.0, 0.75, 1.0)),
        "icon": ("shots/c.png", (0.05, 0.35, 0.32, 0.83)),
        "shots": ["shots/c.png", "shots/d.png", "shots/b.png", "shots/e.png"],
    },
    "goose-trail": {
        "title": "GOOSE\nTRAIL", "font": "fonts/Cinzel-Bold.ttf",
        "cover": ("shots/06-inn.png", (0.29, 0.22, 0.71, 1.0)),
        "icon": ("shots/06-inn.png", (0.37, 0.48, 0.60, 0.89)),
        "shots": ["shots/05-bridge.png", "shots/10-skeleton.png", "shots/07-maze.png", "shots/11-win.png"],
    },
    "hexstead": {
        "title": "HEX\nSTEAD", "font": "fonts/AlegreyaSC-Bold.ttf",
        "cover": ("look/low.png", (0.28, 0.02, 0.70, 0.77)),
        "icon": ("look/dice.png", (0.70, 0.34, 0.995, 0.86)),
        "shots": ["look/low.png", "roll/r2.png", "look/dice.png"],
    },
    "hidden-armies": {
        "title": "HIDDEN\nARMIES", "font": "fonts/Cinzel-Bold.ttf",
        "cover": ("battles/dragon-hero.png", (0.35, 0.19, 0.63, 0.83)),
        "icon": ("battles/dragon-hero.png", (0.42, 0.20, 0.58, 0.485)),
        "shots": ["battles/dragon-fire.png", "battles/melee-shatter.png", "battles/trap-boom.png", "shots/03-midgame.png"],
    },
    "pocket-aces": {
        "title": "POCKET\nACES", "font": None,
        "cover": ("shots/03-play.png", (0.29, 0.09, 0.71, 0.84)),
        "icon": ("shots/05-play.png", (0.36, 0.20, 0.66, 0.73)),
        "shots": ["shots/02-deal.png", "shots/07-play.png", "shots/08-play.png", "shots/03-play.png"],
    },
    "hollowhearth": {
        "title": "HOLLOW\nHEARTH", "font": None,
        "cover": ("biomes/keeper.png", (0.14, 0.0, 0.69, 0.98)),
        "icon": ("biomes/keeper.png", (0.24, 0.06, 0.58, 0.66)),
        "shots": ["biomes/01-attack.png", "biomes/02-attack.png", "biomes/06-attack.png", "biomes/07-attack.png"],
    },
}


def cropped(path: pathlib.Path, box, size) -> Image.Image:
    image = Image.open(path).convert("RGB")
    w, h = image.size
    left, top, right, bottom = box[0] * w, box[1] * h, box[2] * w, box[3] * h
    # Trim the longer side so the picture is not stretched.
    want, width, height = size[0] / size[1], right - left, bottom - top
    if width / height > want:
        left, right = left + (width - height * want) / 2, right - (width - height * want) / 2
    else:
        top, bottom = top + (height - width / want) / 2, bottom - (height - width / want) / 2
    return image.resize(size, Image.LANCZOS, box=(left, top, right, bottom))


def titled(cover: Image.Image, title: str, font_path: pathlib.Path) -> Image.Image:
    w, h = cover.size
    shade = Image.new("L", (1, h))
    for y in range(h):
        shade.putpixel((0, y), int(225 * max(0.0, (y / h - 0.55) / 0.45)))
    cover = Image.composite(Image.new("RGB", cover.size, (12, 9, 8)), cover, shade.resize(cover.size))
    size = 88
    while True:
        font = ImageFont.truetype(str(font_path), size)
        draw = ImageDraw.Draw(cover)
        box = draw.multiline_textbbox((0, 0), title, font=font, spacing=0, align="center")
        if box[2] - box[0] <= w * 0.86:
            break
        size -= 2
    draw.multiline_text(((w - box[2] - box[0]) / 2, h - 30 - box[3]), title, font=font, fill=(250, 232, 190),
                        spacing=0, align="center", stroke_width=3, stroke_fill=(40, 22, 10))
    return cover


def main() -> None:
    shots = pathlib.Path(sys.argv[1])
    for game in sys.argv[2:] or ART:
        art = ART[game]
        out = GAMES / game / "assets/gamenight"
        (out / "screenshots").mkdir(parents=True, exist_ok=True)

        def source(name: str) -> pathlib.Path:
            script, picture = name.split("/")
            return shots / f"{game}-{script}" / picture

        font = GAMES / game / art["font"] if art["font"] else FALLBACK
        titled(cropped(source(art["cover"][0]), art["cover"][1], (360, 480)), art["title"], font).save(out / "cover.png")
        cropped(source(art["icon"][0]), art["icon"][1], (128, 128)).save(out / "icon.png")
        for i, name in enumerate(art["shots"], 1):
            picture = cropped(source(name), (0, 0, 1, 1), (1280, 720))
            picture.save(out / "screenshots" / f"{i}-{name.split('/')[1]}")
            if i == 1:
                picture.save(out / "gameplay.png")
        (out / "README.md").write_text(
            "# Store media\n\n`gamenight-publish.py store` uploads these to the store page of `%s`.\n"
            "All are the game itself, rendered without a GPU: the pictures by\n"
            "`engine/tools/make_store_art.py` from its check scripts, `preview.mp4` and\n"
            "`preview.jpg` from `../../preview.json` with `gamenight-publish.py clip`.\n" % game)


if __name__ == "__main__":
    main()
