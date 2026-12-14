"""生成 assets/icon.ico：每个条目都是 32bpp DIB（不依赖 PNG 解码），供 LoadIcon/CreateIconFromResourceEx 使用。"""
from pathlib import Path

from PIL import Image, ImageDraw

ROOT = Path(__file__).resolve().parent.parent
OUT = ROOT / "assets" / "icon.ico"
SIZES = (16, 24, 32, 48, 64)


def draw_icon(size: int) -> Image.Image:
    scale = 4
    s = size * scale
    img = Image.new("RGBA", (s, s), (0, 0, 0, 0))
    draw = ImageDraw.Draw(img)
    center = s / 2
    radius = s * 0.46
    for y in range(s):
        for x in range(s):
            if (x - center) ** 2 + (y - center) ** 2 <= radius ** 2:
                t = max(0.0, min(1.0, ((x + y) / s - 0.35) / 0.85))
                r = int(96 + (37 - 96) * t)
                g = int(165 + (99 - 165) * t)
                b = int(250 + (235 - 250) * t)
                img.putpixel((x, y), (r, g, b, 255))
    # 白色聊天气泡（圆角矩形）
    left, top, right, bottom = s * 0.285, s * 0.31, s * 0.715, s * 0.60
    draw.rounded_rectangle([left, top, right, bottom], radius=s * 0.085, fill=(255, 255, 252, 255))
    # 尾巴
    draw.polygon([(s * 0.365, s * 0.585), (s * 0.345, s * 0.705), (s * 0.485, s * 0.605)], fill=(255, 255, 252, 255))
    # 三个蓝点
    for cx in (0.405, 0.5, 0.595):
        dot_r = s * 0.027
        draw.ellipse([cx * s - dot_r, 0.455 * s - dot_r, cx * s + dot_r, 0.455 * s + dot_r], fill=(29, 78, 216, 255))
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


def main() -> None:
    entries = [(size, dib_entry(draw_icon(size))) for size in SIZES]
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
    print(f"wrote {OUT} ({OUT.stat().st_size} bytes, {count} entries)")


if __name__ == "__main__":
    main()
