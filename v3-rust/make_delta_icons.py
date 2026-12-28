"""Generate AVA's one-color wordmark icon and matching tray-state icons."""

from __future__ import annotations

from pathlib import Path

from PIL import Image, ImageDraw


ASSET_DIR = Path(__file__).parent / "assets"
WHITE = (255, 255, 255, 255)
BLUE = (23, 74, 133, 255)
CORAL = (239, 91, 91, 255)
BLUE_HEX = "#174A85"
SUPERSAMPLE = 4

MARK_PATHS = [
    "M16 96 28 32 40 96",
    "M21 70H35",
    "M52 32 64 96 76 32",
    "M88 96 100 32 112 96",
    "M93 70H107",
]
MARK_STROKES = [
    [(16, 96), (28, 32), (40, 96)],
    [(21, 70), (35, 70)],
    [(52, 32), (64, 96), (76, 32)],
    [(88, 96), (100, 32), (112, 96)],
    [(93, 70), (107, 70)],
]
SVG_MARKUP = "\n".join(f'    <path d="{path}"/>' for path in MARK_PATHS)
SVG = f'''<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 128 128" fill="none">
  <rect width="128" height="128" rx="28" fill="#FFFFFF"/>
  <g stroke="{BLUE_HEX}" stroke-width="8" stroke-linecap="round" stroke-linejoin="round">
{SVG_MARKUP}
  </g>
</svg>
'''


def draw_wordmark(draw: ImageDraw.ImageDraw, size: int, scale: int, color: tuple[int, int, int, int]) -> None:
    factor = size / 128 * scale
    stroke = max(1, round(8 * factor))
    cap_radius = stroke / 2

    for path in MARK_STROKES:
        points = [(round(x * factor), round(y * factor)) for x, y in path]
        draw.line(points, fill=color, width=stroke, joint="curve")
        for x, y in (points[0], points[-1]):
            draw.ellipse(
                (round(x - cap_radius), round(y - cap_radius),
                 round(x + cap_radius), round(y + cap_radius)),
                fill=color,
            )


def render_icon(size: int, shape: str, foreground: tuple[int, int, int, int]) -> Image.Image:
    scale = SUPERSAMPLE
    canvas_size = size * scale
    image = Image.new("RGBA", (canvas_size, canvas_size), (0, 0, 0, 0))
    draw = ImageDraw.Draw(image)
    draw.rounded_rectangle(
        (0, 0, canvas_size - 1, canvas_size - 1),
        radius=28 * size / 128 * scale,
        fill=WHITE,
    )

    if shape == "mark":
        draw_wordmark(draw, size, scale, foreground)
    elif shape == "pause":
        for left, right in ((42, 56), (72, 86)):
            draw.rounded_rectangle(
                (left * size / 128 * scale, 37 * size / 128 * scale,
                 right * size / 128 * scale, 91 * size / 128 * scale),
                radius=3 * size / 128 * scale,
                fill=foreground,
            )
    elif shape == "stop":
        draw.rounded_rectangle(
            (42 * size / 128 * scale, 42 * size / 128 * scale,
             86 * size / 128 * scale, 86 * size / 128 * scale),
            radius=4 * size / 128 * scale,
            fill=foreground,
        )
    else:
        raise ValueError(f"Unknown icon shape: {shape}")

    return image.resize((size, size), Image.Resampling.LANCZOS)


def main() -> None:
    ASSET_DIR.mkdir(parents=True, exist_ok=True)
    (ASSET_DIR / "ava_delta_prism.svg").write_text(SVG, encoding="utf-8")

    app_icon = render_icon(256, "mark", BLUE)
    render_icon(512, "mark", BLUE).save(ASSET_DIR / "ava_logo_preview.png")
    app_icon.save(
        ASSET_DIR / "ava.ico",
        format="ICO",
        sizes=[(16, 16), (24, 24), (32, 32), (48, 48), (64, 64), (128, 128), (256, 256)],
    )

    states = {
        "tray_idle.rgba": ("mark", BLUE),
        "tray_play.rgba": ("mark", CORAL),
        "tray_pause.rgba": ("pause", BLUE),
        "tray_stop.rgba": ("stop", BLUE),
    }
    for filename, (shape, color) in states.items():
        (ASSET_DIR / filename).write_bytes(render_icon(32, shape, color).tobytes())

    print("Generated the AVA wordmark, app icon, preview, and four tray states.")


if __name__ == "__main__":
    main()
