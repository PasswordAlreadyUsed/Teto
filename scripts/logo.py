"""Makes every size of the app's icon from assets/app/logo.png.

    python scripts/logo.py

Needs Pillow. Run it again after the logo changes, and commit what it writes.
"""

from pathlib import Path

from PIL import Image

ASSETS = Path(__file__).resolve().parent.parent / "assets"
# Below this a pixel is a leftover of the drawing, not a part of it.
FAINT = 8
# The room left around the logo, in parts of the side.
MARGIN = 0.03


def drawing():
    """The logo without its empty borders, nor the faint specks around it."""
    image = Image.open(ASSETS / "app/logo.png").convert("RGBA")
    solid = image.getchannel("A").point(lambda alpha: 255 if alpha > 40 else 0)
    left, top, right, bottom = solid.getbbox()
    image.putalpha(image.getchannel("A").point(lambda alpha: alpha if alpha > FAINT else 0))
    return image.crop((max(left - 2, 0), top, right + 2, bottom))


def icon(logo, side):
    """The logo in the middle of a transparent square."""
    height = max(round(side * (1 - 2 * MARGIN)), 1)
    width = max(round(logo.width * height / logo.height), 1)
    square = Image.new("RGBA", (side, side))
    small = logo.resize((width, height), Image.LANCZOS)
    square.alpha_composite(small, ((side - width) // 2, (side - height) // 2))
    return square


def shape(logo, side):
    """The outline alone, in black, which macOS colours like the rest of its menu bar."""
    alpha = icon(logo, side).getchannel("A")
    black = Image.new("RGBA", (side, side))
    black.putalpha(alpha)
    return black


def main():
    logo = drawing()
    icon(logo, 256).save(ASSETS / "app/teto.png", optimize=True)
    for side in (16, 22, 24, 32, 48, 64, 128, 256, 512):
        folder = ASSETS / f"linux/icons/hicolor/{side}x{side}/apps"
        icon(logo, side).save(folder / "teto.png", optimize=True)
    sides = (16, 20, 24, 32, 40, 48, 64, 96, 128, 256)
    icons = [icon(logo, side) for side in sides]
    icons[-1].save(ASSETS / "app/teto.ico", sizes=[(side, side) for side in sides], append_images=icons[:-1])
    icon(logo, 1024).save(ASSETS / "macos/teto.icns")
    icon(logo, 1024).save(ASSETS / "macos/teto.icon/Assets/glyph.png", optimize=True)
    for side in (18, 36):
        shape(logo, side).save(ASSETS / f"tray/template-{side}.png", optimize=True)


if __name__ == "__main__":
    main()
