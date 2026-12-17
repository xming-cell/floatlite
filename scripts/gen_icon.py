"""生成 FloatLite 应用图标（assets/icon.ico）与设计稿预览图。

002 图标改版（2026-12-17，D014）：桌面 / 应用图标不再沿用界面内的单气泡主标识，
改为独立设计的“双气泡”叠层图案；仍只使用松石色与白气泡两种主色。
界面内 .mark 主标识与面板样式保持不变。

默认输出：
- assets/icon.ico：9 档（16–128 32bpp DIB，256 PNG）；
- frontend/design/preview/app-icon/{size}.png：默认（推荐）采用稿。

可选：
- --variant <double-bubble|stack|spark|ring> 生成候选稿；
- --candidates 为 4 个候选各写一套 preview/app-icon-candidates/<variant>/；
- --out / --preview-dir 可改输出位置（用于试画，不覆盖资产）。
"""
from __future__ import annotations

import argparse
from pathlib import Path

from PIL import Image, ImageDraw

ROOT = Path(__file__).resolve().parent.parent
OUT = ROOT / "assets" / "icon.ico"
PREVIEW_DIR = ROOT / "frontend" / "design" / "preview" / "app-icon"
CANDIDATE_DIR = ROOT / "frontend" / "design" / "preview" / "app-icon-candidates"
SIZES = (16, 20, 24, 32, 40, 48, 64, 128, 256)
VARIANTS = ("double-bubble", "stack", "spark", "ring")
PRIMARY = "double-bubble"

# 松石色（保持与界面 token 一致的色相，只做同色系明暗层次）
ACCENT = (14, 124, 107, 255)
ACCENT_TOP = (20, 146, 126, 255)
ACCENT_BOTTOM = (11, 106, 92, 255)
ACCENT_LIGHT_TOP = (48, 172, 153, 255)
ACCENT_LIGHT_BOTTOM = (27, 139, 122, 255)
WHITE = (255, 255, 255, 255)

# 界面内 .mark 的 24 单位气泡路径：M4 4h16v12.5h-8.6L7 20.5v-4H4z
BUBBLE = ((4, 4), (20, 4), (20, 16.5), (11.4, 16.5), (7, 20.5), (7, 16.5), (4, 16.5))


def icon_margin(size: int) -> float:
    """小尺寸收掉透明边距；大尺寸留出约 4% 的呼吸空间。"""
    if size <= 16:
        return 0.0
    return round(size * 0.04)


def linear_gradient(size: int, top, bottom) -> Image.Image:
    img = Image.new("RGBA", (size, size), (0, 0, 0, 0))
    draw = ImageDraw.Draw(img)
    for y in range(size):
        t = y / max(size - 1, 1)
        color = tuple(round(top[i] + (bottom[i] - top[i]) * t) for i in range(3)) + (255,)
        draw.line([(0, y), (size, y)], fill=color)
    return img


def gradient_tile(img: Image.Image, box, radius: float, top, bottom) -> None:
    """在 img 上画一个带纵向渐变填充的圆角方块（box 为超采样后的像素坐标）。"""
    x0, y0, x1, y1 = box
    mask = Image.new("L", img.size, 0)
    ImageDraw.Draw(mask).rounded_rectangle([x0, y0, x1, y1], radius=radius, fill=255)
    grad = linear_gradient(img.size[0], top, bottom)
    img.paste(grad, (0, 0), mask)


def gradient_disc(img: Image.Image, box, top, bottom) -> None:
    x0, y0, x1, y1 = box
    mask = Image.new("L", img.size, 0)
    ImageDraw.Draw(mask).ellipse([x0, y0, x1, y1], fill=255)
    grad = linear_gradient(img.size[0], top, bottom)
    img.paste(grad, (0, 0), mask)


def transform(x0: float, y0: float, scale: float):
    """把 24 网格的气泡路径放进 (x0, y0) 处、宽 16 * scale 的缩放框。"""
    return tuple((x0 + (px - 4) * scale, y0 + (py - 4) * scale) for px, py in BUBBLE)


def expand_polygon(points, factor: float):
    cx = sum(p[0] for p in points) / len(points)
    cy = sum(p[1] for p in points) / len(points)
    return tuple((cx + (px - cx) * factor, cy + (py - cy) * factor) for px, py in points)


def draw_polygon(draw: ImageDraw.ImageDraw, origin: float, unit: float, points, fill) -> None:
    draw.polygon([(round(origin + x * unit), round(origin + y * unit)) for x, y in points], fill=fill)


def star(cx: float, cy: float, outer: float, inner: float):
    """四角星芒：AI 的识别符号。"""
    pts = []
    for i in range(8):
        import math

        angle = -math.pi / 2 + i * math.pi / 4
        radius = outer if i % 2 == 0 else inner
        pts.append((cx + math.cos(angle) * radius, cy + math.sin(angle) * radius))
    return tuple(pts)


def draw_icon(size: int, variant: str = PRIMARY) -> Image.Image:
    if variant not in VARIANTS:
        raise ValueError(f"unknown variant: {variant}")
    scale = 16
    canvas = size * scale
    img = Image.new("RGBA", (canvas, canvas), (0, 0, 0, 0))
    draw = ImageDraw.Draw(img)
    margin = icon_margin(size) * scale
    tile = canvas - 2 * margin
    unit = tile / 24.0
    origin = margin
    tile_radius = unit * 8

    def tile_box() -> tuple[float, float, float, float]:
        return (origin, origin, origin + tile, origin + tile)

    if variant == "double-bubble":
        # 主气泡在左下，小气泡在右上；浅色间隙把两枚气泡分开。
        draw.rounded_rectangle(tile_box(), radius=tile_radius, fill=ACCENT)
        small = transform(15.0, 2.2, 0.40)
        draw_polygon(draw, origin, unit, small, WHITE)
        front = transform(2.8, 7.6, 0.80)
        draw_polygon(draw, origin, unit, expand_polygon(front, 1.12), ACCENT)
        draw_polygon(draw, origin, unit, front, WHITE)
    elif variant == "stack":
        # 叠层浮窗：后层浅松石 + 前层深松石 + 白气泡。
        gradient_tile(img, (origin + 2.4 * unit, origin + 1.8 * unit, origin + 21.0 * unit, origin + 20.4 * unit), tile_radius * 0.76, ACCENT_LIGHT_TOP, ACCENT_LIGHT_BOTTOM)
        gradient_tile(img, (origin + 4.2 * unit, origin + 4.8 * unit, origin + 21.2 * unit, origin + 21.8 * unit), tile_radius * 0.74, ACCENT_TOP, ACCENT_BOTTOM)
        draw_polygon(draw, origin, unit, transform(7.0, 8.3, 0.7125), WHITE)
    elif variant == "spark":
        gradient_tile(img, tile_box(), tile_radius, ACCENT_TOP, ACCENT_BOTTOM)
        draw_polygon(draw, origin, unit, transform(3.6, 5.2, 0.87), WHITE)
        draw_polygon(draw, origin, unit, star(19.7, 4.9, 2.7, 0.78), WHITE)
    else:  # ring
        gradient_disc(img, (origin + 1.2 * unit, origin + 1.2 * unit, origin + 22.8 * unit, origin + 22.8 * unit), ACCENT_TOP, ACCENT_BOTTOM)
        draw_polygon(draw, origin, unit, transform(5.2, 5.2, 0.85), WHITE)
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
        40 .to_bytes(4, "little")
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


def write_ico(out: Path, images: dict[int, Image.Image]) -> None:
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
    out.parent.mkdir(parents=True, exist_ok=True)
    out.write_bytes(bytes(directory + payload))


def write_preview(directory: Path, images: dict[int, Image.Image]) -> None:
    directory.mkdir(parents=True, exist_ok=True)
    for size, img in images.items():
        img.save(directory / f"{size}.png", optimize=True)


def main() -> None:
    parser = argparse.ArgumentParser(description="生成 FloatLite 图标与预览")
    parser.add_argument("--variant", choices=VARIANTS, default=PRIMARY)
    parser.add_argument("--out", type=Path, default=OUT)
    parser.add_argument("--preview-dir", type=Path, default=PREVIEW_DIR)
    parser.add_argument("--candidates", action="store_true", help="写入全部候选稿预览（不写 ICO）")
    args = parser.parse_args()

    if args.candidates:
        for variant in VARIANTS:
            images = {size: draw_icon(size, variant) for size in SIZES}
            write_preview(CANDIDATE_DIR / variant, images)
            print(f"wrote candidate previews: {variant}")
        return

    images = {size: draw_icon(size, args.variant) for size in SIZES}
    write_ico(args.out, images)
    write_preview(args.preview_dir, images)
    print(f"wrote {args.out} ({args.out.stat().st_size} bytes, {len(SIZES)} entries, variant={args.variant})")
    print(f"wrote previews to {args.preview_dir}")


if __name__ == "__main__":
    main()
