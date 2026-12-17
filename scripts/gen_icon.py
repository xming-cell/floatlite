"""生成 FloatLite 应用图标（assets/icon.ico）与设计稿预览图。

图标与主标识同一构造：24 单位圆角方块，圆角 8，白色气泡宽 16；
不使用渐变、三点、描边或投影。16–128 条目写成 32bpp DIB，
256 条目写 PNG（Vista+ 支持）；运行期 win::load_icon 仍从 32px DIB 取图标。
"""
from pathlib import Path

from PIL import Image, ImageDraw

ROOT = Path(__file__).resolve().parent.parent
OUT = ROOT / "assets" / "icon.ico"
PREVIEW_DIR = ROOT / "frontend" / "design" / "preview" / "app-icon"
SIZES = (16, 20, 24, 32, 40, 48, 64, 128, 256)

ACCENT = (14, 124, 107, 255)
ACCENT_INK = (255, 255, 255, 255)
# 24 单位网格上的气泡路径：M4 4h16v12.5h-8.6L7 20.5v-4H4z
BUBBLE = ((4, 4), (20, 4), (20, 16.5), (11.4, 16.5), (7, 20.5), (7, 16.5), (4, 16.5))


def icon_margin(size: int) -> float:
    """小尺寸收掉透明边距；大尺寸留出约 4% 的呼吸空间。"""
    if size <= 16:
        return 0.0
    return round(size * 0.04)


def draw_icon(size: int) -> Image.Image:
    scale = 16
    canvas = size * scale
    img = Image.new("RGBA", (canvas, canvas), (0, 0, 0, 0))
    draw = ImageDraw.Draw(img)
    margin = icon_margin(size) * scale
    tile = canvas - 2 * margin
    radius = tile * 8 / 24
    draw.rounded_rectangle(
        [margin, margin, margin + tile, margin + tile],
        radius=radius,
        fill=ACCENT,
    )
    points = [
        (margin + x / 24 * tile, margin + y / 24 * tile) for x, y in BUBBLE
    ]
    draw.polygon(points, fill=ACCENT_INK)
    return img.resize((size, size), Image.LANCZOS)


def dib_entry(img: Image.Image) -> bytes:
    width, height = img.size
    pixels = img.load()
    xor = bytearray()
    for y in range(height - 1, -1, -1):
        for x in range(width):
            r, g, b, a = pixels[x, y]
            xor += bytes((b, g, r, a))
    stride = ((width + 31) // 32) * 4
    and_mask = bytes(stride * height)
    header = (
        40
        .to_bytes(4, "little")
        + width.to_bytes(4, "little", signed=True)
        + (height * 2).to_bytes(4, "little", signed=True)
        + (1).to_bytes(2, "little")
        + (32).to_bytes(2, "little")
        + (0).to_bytes(4, "little")
        + (len(xor) + len(and_mask)).to_bytes(4, "little")
        + bytes(16)
    )
    return header + bytes(xor) + and_mask


def png_entry(img: Image.Image) -> bytes:
    import io

    buf = io.BytesIO()
    img.save(buf, format="PNG", optimize=True)
    return buf.getvalue()


def main() -> None:
    images = {size: draw_icon(size) for size in SIZES}
    entries = [
        (size, png_entry(images[size]) if size == 256 else dib_entry(images[size]))
        for size in SIZES
    ]
    count = len(entries)
    offset = 6 + 16 * count
    directory = bytearray()
    directory += (0).to_bytes(2, "little") + (1).to_bytes(2, "little") + count.to_bytes(2, "little")
    payload = bytearray()
    for size, data in entries:
        directory += bytes((size if size < 256 else 0, size if size < 256 else 0, 0, 0))
        directory += (1).to_bytes(2, "little") + (32).to_bytes(2, "little")
        directory += len(data).to_bytes(4, "little") + offset.to_bytes(4, "little")
        payload += data
        offset += len(data)
    OUT.parent.mkdir(parents=True, exist_ok=True)
    OUT.write_bytes(bytes(directory + payload))
    PREVIEW_DIR.mkdir(parents=True, exist_ok=True)
    for size, img in images.items():
        img.save(PREVIEW_DIR / f"{size}.png", optimize=True)
    print(f"wrote {OUT} ({OUT.stat().st_size} bytes, {count} entries)")
    print(f"wrote previews to {PREVIEW_DIR}")


if __name__ == "__main__":
    main()
