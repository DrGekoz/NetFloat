"""Derive every icon NetFloat ships from the generated source mark.

Source stays untouched in assets/icon-source/. Every derivative is clamped to a
single flat colour after the final resize, because LANCZOS reintroduces
off-colour antialiased edges; the mark is trimmed on its alpha bounding box and
padded square so it sits centred at every size.
"""

from pathlib import Path

from PIL import Image

ROOT = Path(r"F:\aaaaaVIBECODING\NetFloat")
SOURCE = ROOT / "assets" / "icon-source" / "netfloat-mark-bars.png"
ASSETS = ROOT / "assets"
TAURI_ICONS = ROOT / "src-tauri" / "icons"

INK = (237, 237, 237)  # #EDEDED, the mark's flat colour
DARK = (21, 26, 33)  # #151A21, for light taskbars

ALPHA_FLOOR = 12


def clamp_colour(image: Image.Image, colour: tuple[int, int, int]) -> Image.Image:
    """Force visible pixels to one colour; zero RGB where alpha is clear."""
    image = image.convert("RGBA")
    pixels = image.load()
    width, height = image.size
    for y in range(height):
        for x in range(width):
            if pixels[x, y][3] < ALPHA_FLOOR:
                pixels[x, y] = (0, 0, 0, 0)
            else:
                pixels[x, y] = (*colour, pixels[x, y][3])
    return image


def square_mark(image: Image.Image, size: int, colour: tuple[int, int, int]) -> Image.Image:
    """Trim to the visible mark, fit it centred into a square, then re-clamp."""
    alpha = image.getchannel("A").point(lambda v: 255 if v > 8 else 0)
    box = alpha.getbbox()
    if box is None:
        raise SystemExit("mark has no visible pixels")
    trimmed = image.crop(box)
    side = max(trimmed.size)
    canvas = Image.new("RGBA", (side, side), (0, 0, 0, 0))
    canvas.paste(trimmed, ((side - trimmed.width) // 2, (side - trimmed.height) // 2))
    resized = canvas.resize((size, size), Image.LANCZOS)
    return clamp_colour(resized, colour)


def visible_colours(image: Image.Image) -> set[tuple[int, int, int]]:
    raw = image.convert("RGBA").tobytes()
    colours = set()
    for i in range(0, len(raw), 4):
        if raw[i + 3] >= ALPHA_FLOOR:
            colours.add((raw[i], raw[i + 1], raw[i + 2]))
    return colours


def assert_clean(image: Image.Image, label: str) -> None:
    alpha = image.getchannel("A")
    low, high = alpha.getextrema()
    assert (low, high) == (0, 255), f"{label}: alpha extrema {low, high}"
    colours = visible_colours(image)
    assert len(colours) == 1, f"{label}: {len(colours)} visible colours {sorted(colours)[:4]}"
    print(f"  {label:<32} {image.size[0]:>4}x{image.size[1]:<4} alpha=(0,255)  {colours.pop()}")


def main() -> None:
    if not SOURCE.exists():
        raise SystemExit(f"source mark missing: {SOURCE}")

    ASSETS.mkdir(exist_ok=True)
    TAURI_ICONS.mkdir(exist_ok=True)

    source = Image.open(SOURCE).convert("RGBA")

    print("repo and readme assets:")
    for size in (1024, 512, 256, 128, 64, 32, 16):
        out = square_mark(source, size, INK)
        out.save(ASSETS / f"netfloat-mark-{size}.png")
        assert_clean(out, f"netfloat-mark-{size}.png")

    print("tray (light and dark taskbar):")
    for size in (32, 16):
        out = square_mark(source, size, INK)
        out.save(ASSETS / f"netfloat-mark-tray-light-{size}.png")
        assert_clean(out, f"netfloat-mark-tray-light-{size}.png")
        out = square_mark(source, size, DARK)
        out.save(ASSETS / f"netfloat-mark-tray-dark-{size}.png")
        assert_clean(out, f"netfloat-mark-tray-dark-{size}.png")

    print("tauri window icons:")
    tauri_map = {
        "32x32.png": 32,
        "128x128.png": 128,
        "128x128@2x.png": 256,
        "icon.png": 512,
        "Square30x30Logo.png": 30,
        "Square44x44Logo.png": 44,
        "Square71x71Logo.png": 71,
        "Square89x89Logo.png": 89,
        "Square107x107Logo.png": 107,
        "Square142x142Logo.png": 142,
        "Square150x150Logo.png": 150,
        "Square284x284Logo.png": 284,
        "Square310x310Logo.png": 310,
        "StoreLogo.png": 50,
    }
    for name, size in tauri_map.items():
        out = square_mark(source, size, INK)
        out.save(TAURI_ICONS / name)
        assert_clean(out, name)

    ico_sizes = [(16, 16), (24, 24), (32, 32), (48, 48), (64, 64), (128, 128), (256, 256)]
    ico = square_mark(source, 256, INK)
    ico.save(TAURI_ICONS / "icon.ico", sizes=ico_sizes)
    print(f"  {'icon.ico':<32}    7 sizes        (16..256)")

    print("\nsource kept untouched:", SOURCE)


if __name__ == "__main__":
    main()
