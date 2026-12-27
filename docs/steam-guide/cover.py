"""Draws cover.png, the cover image of the Steam guide.

    python docs/steam-guide/cover.py

Needs only Python and Microsoft Edge or Google Chrome. The picture is written as an
SVG, and the browser turns it into a PNG without opening a window.
"""

import math
import subprocess
import sys
import tempfile
from pathlib import Path

# What to change most likely: text, centre, baseline, font size, width, colour.
LINES = [
    ("OFFLINE", 512, 766, 236, 850, "url(#red)"),
    ("MOD", 540, 976, 216, 440, "url(#blue)"),
]
BACKGROUND = ("#b3152a", "#561a6e", "#1d35c4")  # left, middle, right
OUTLINE = "#140a26"
SIZE = 1024

BOMB = (512, 400)
SPARK = (742, 112)

BROWSERS = [
    r"C:\Program Files (x86)\Microsoft\Edge\Application\msedge.exe",
    r"C:\Program Files\Microsoft\Edge\Application\msedge.exe",
    r"C:\Program Files\Google\Chrome\Application\chrome.exe",
]


def point(center, radius, angle):
    x, y = center
    return f"{x + radius * math.cos(angle):.1f},{y + radius * math.sin(angle):.1f}"


def rays():
    step = 2 * math.pi / 24
    x, y = BOMB
    return "".join(
        f'<polygon points="{x},{y} {point(BOMB, 1100, step * i)} {point(BOMB, 1100, step * (i + 0.5))}"/>'
        for i in range(24)
    )


def explosion(scale, inner):
    """The star behind the bomb. Its spikes differ in length."""
    points = []
    for i in range(16):
        angle = 0.12 + 2 * math.pi * i / 16
        degrees = math.degrees(angle) % 360
        radius = [480, 400, 445, 385][i % 4]
        if 240 < degrees < 300:
            radius = min(radius, 372)  # stay inside the picture
        if 290 < degrees < 335:
            radius = 335  # leave room for the spark
        points.append(point(BOMB, inner + (radius - 318) * scale, angle))
        points.append(point(BOMB, inner, angle + math.pi / 16))
    return " ".join(points)


def spark(long, short, inner):
    points = []
    for i in range(10):
        angle = 0.2 + 2 * math.pi * i / 10
        points.append(point(SPARK, short if i % 2 else long, angle))
        points.append(point(SPARK, inner, angle + math.pi / 10))
    return " ".join(points)


def lettering(text, x, y, size, width, fill):
    """The same text three times: shadow, white edge, colour."""
    base = (
        f'x="{x}" y="{y}" font-size="{size}" textLength="{width}" '
        'lengthAdjust="spacingAndGlyphs" text-anchor="middle"'
    )
    return (
        f'<text {base} stroke="{OUTLINE}" stroke-width="58" fill="{OUTLINE}" transform="translate(0,10)">{text}</text>'
        f'<text {base} stroke="#fff" stroke-width="26" fill="#fff">{text}</text>'
        f'<text {base} fill="{fill}">{text}</text>'
    )


def svg():
    left, middle, right = BACKGROUND
    x, y = BOMB
    fuse = f"M610 190 C640 95 690 150 {SPARK[0]} {SPARK[1]}"
    return f'''<svg xmlns="http://www.w3.org/2000/svg" width="{SIZE}" height="{SIZE}" viewBox="0 0 1024 1024">
<defs>
  <linearGradient id="background"><stop offset="0" stop-color="{left}"/><stop offset=".5" stop-color="{middle}"/><stop offset="1" stop-color="{right}"/></linearGradient>
  <radialGradient id="dark-edges" cx=".5" cy=".4" r=".75"><stop offset=".45" stop-color="#0a0418" stop-opacity="0"/><stop offset="1" stop-color="#0a0418" stop-opacity=".75"/></radialGradient>
  <radialGradient id="bomb" cx=".36" cy=".3" r=".8"><stop offset="0" stop-color="#6d6f86"/><stop offset=".35" stop-color="#34344a"/><stop offset="1" stop-color="#0d0c18"/></radialGradient>
  <linearGradient id="gold" x2="0" y2="1"><stop offset="0" stop-color="#fff27a"/><stop offset="1" stop-color="#ffb01f"/></linearGradient>
  <linearGradient id="red" x2="0" y2="1"><stop offset="0" stop-color="#ff4a3d"/><stop offset="1" stop-color="#c30d22"/></linearGradient>
  <linearGradient id="blue" x2="0" y2="1"><stop offset="0" stop-color="#23a5ec"/><stop offset="1" stop-color="#0b4fb3"/></linearGradient>
</defs>

<!-- Background -->
<rect width="1024" height="1024" fill="url(#background)"/>
<g fill="#fff" opacity=".09">{rays()}</g>
<rect width="1024" height="1024" fill="url(#dark-edges)"/>

<!-- Explosion -->
<polygon points="{explosion(1, 318)}" fill="{OUTLINE}" stroke="{OUTLINE}" stroke-width="26" stroke-linejoin="round"/>
<polygon points="{explosion(1, 318)}" fill="url(#red)"/>
<polygon points="{explosion(0.86, 290)}" fill="url(#gold)"/>

<!-- Fuse, cap, bomb, reflections, play button -->
<g stroke-linecap="round" fill="none">
  <path d="{fuse}" stroke="{OUTLINE}" stroke-width="44"/>
  <path d="{fuse}" stroke="#e8cfa0" stroke-width="22"/>
</g>
<g transform="rotate(24 {x} {y})">
  <rect x="440" y="128" width="144" height="90" rx="18" fill="#4b4c63" stroke="{OUTLINE}" stroke-width="18"/>
  <rect x="456" y="142" width="40" height="60" rx="10" fill="#8b8da6"/>
</g>
<circle cx="{x}" cy="{y}" r="222" fill="url(#bomb)" stroke="{OUTLINE}" stroke-width="20"/>
<ellipse cx="418" cy="290" rx="62" ry="36" transform="rotate(-42 418 290)" fill="#fff" opacity=".85"/>
<circle cx="356" cy="372" r="15" fill="#fff" opacity=".7"/>
<path d="M466 312 L466 488 L618 400 Z" fill="url(#gold)" stroke="{OUTLINE}" stroke-width="18" stroke-linejoin="round" paint-order="stroke"/>

<!-- Spark -->
<polygon points="{spark(112, 72, 40)}" fill="#ff7a1a" stroke="{OUTLINE}" stroke-width="14" stroke-linejoin="round" paint-order="stroke"/>
<polygon points="{spark(66, 42, 24)}" fill="#fff6b0"/>

<!-- Text, slightly slanted -->
<g font-family="Impact, 'Arial Black', sans-serif" stroke-linejoin="round" transform="translate(512 0) skewX(-7) translate(-420 0)">
{"".join(lettering(*line) for line in LINES)}
</g>
</svg>'''


def main():
    browser = next((b for b in BROWSERS if Path(b).is_file()), None)
    if browser is None:
        sys.exit("Microsoft Edge or Google Chrome not found, add its path to BROWSERS")
    target = Path(__file__).resolve().with_name("cover.png")
    with tempfile.TemporaryDirectory(ignore_cleanup_errors=True) as tmp:
        page = Path(tmp, "cover.html")
        shot = Path(tmp, "cover.png")
        page.write_text(f'<body style="margin:0;overflow:hidden">{svg()}</body>', encoding="utf-8")
        subprocess.run(
            [
                browser,
                "--headless",
                "--disable-gpu",
                "--hide-scrollbars",
                "--force-device-scale-factor=1",
                f"--user-data-dir={Path(tmp, 'profile')}",
                f"--window-size={SIZE},{SIZE}",
                f"--screenshot={shot}",
                page.as_uri(),
            ],
            check=True,
            capture_output=True,
            timeout=60,
        )
        if not shot.is_file():
            sys.exit("The browser did not produce an image")
        target.write_bytes(shot.read_bytes())
    print(f"Wrote {target}")


if __name__ == "__main__":
    main()
