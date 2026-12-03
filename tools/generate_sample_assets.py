#!/usr/bin/env python3
# SPDX-License-Identifier: MIT
"""Generate Storegen's synthetic sample-app screenshots.

Nothing here is derived from a real app: every pixel is drawn from simple
shapes so the sample can live in a public MIT repository.
"""

from __future__ import annotations

import shutil
import struct
import zlib
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
APP = ROOT / "examples" / "sample-app" / "store-assets"
SHOTS = APP / "screenshots"

BG = (7, 11, 20)
BG2 = (13, 23, 39)
TEXT = (247, 250, 255)
MUTED = (154, 168, 188)
ACCENT = (57, 208, 255)
PURPLE = (167, 139, 250)
GREEN = (52, 211, 153)
CARD = (18, 27, 43)


class Canvas:
    def __init__(self, width: int, height: int):
        self.width = width
        self.height = height
        self.rows = [bytearray(width * 3) for _ in range(height)]

    def fill(self, colour: tuple[int, int, int]) -> None:
        row = bytes(colour) * self.width
        for y in range(self.height):
            self.rows[y][:] = row

    def vertical_gradient(self, top: tuple[int, int, int], bottom: tuple[int, int, int]) -> None:
        for y in range(self.height):
            t = y / max(1, self.height - 1)
            colour = tuple(round(top[i] + (bottom[i] - top[i]) * t) for i in range(3))
            self.rows[y][:] = bytes(colour) * self.width

    def rect(self, x: int, y: int, w: int, h: int, colour: tuple[int, int, int]) -> None:
        x0, y0 = max(0, x), max(0, y)
        x1, y1 = min(self.width, x + w), min(self.height, y + h)
        if x0 >= x1 or y0 >= y1:
            return
        row = bytes(colour) * (x1 - x0)
        for yy in range(y0, y1):
            self.rows[yy][x0 * 3 : x1 * 3] = row

    def circle(self, cx: int, cy: int, r: int, colour: tuple[int, int, int]) -> None:
        r2 = r * r
        for y in range(max(0, cy - r), min(self.height, cy + r + 1)):
            dy = y - cy
            span = int((r2 - dy * dy) ** 0.5)
            self.rect(cx - span, y, span * 2 + 1, 1, colour)

    def png(self) -> bytes:
        raw = bytearray()
        for row in self.rows:
            raw.append(0)
            raw.extend(row)
        def chunk(kind: bytes, payload: bytes) -> bytes:
            return struct.pack(">I", len(payload)) + kind + payload + struct.pack(">I", zlib.crc32(kind + payload) & 0xFFFFFFFF)
        header = struct.pack(">IIBBBBB", self.width, self.height, 8, 2, 0, 0, 0)
        return b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", header) + chunk(b"IDAT", zlib.compress(bytes(raw), 9)) + chunk(b"IEND", b"")


def draw_ui(width: int, height: int, variant: int) -> Canvas:
    c = Canvas(width, height)
    c.vertical_gradient(BG2, BG)
    pad = round(width * 0.075)
    # A soft glow band.
    c.circle(round(width * 0.78), round(height * 0.12), round(width * 0.42), (16, 44, 67))
    c.circle(round(width * 0.15), round(height * 0.55), round(width * 0.30), (12, 28, 45))
    # Status bar.
    c.rect(pad, round(height * 0.035), round(width * 0.12), round(height * 0.012), (210, 220, 235))
    for i in range(3):
        c.rect(width - pad - i * round(width * 0.035), round(height * 0.035), round(width * 0.022), round(height * 0.012), (150, 164, 184))
    # App chrome.
    top = round(height * 0.09)
    c.circle(pad + round(width * 0.045), top + round(width * 0.045), round(width * 0.045), ACCENT)
    c.rect(pad + round(width * 0.11), top + round(width * 0.018), round(width * 0.34), round(height * 0.013), TEXT)
    c.rect(pad + round(width * 0.11), top + round(width * 0.060), round(width * 0.24), round(height * 0.009), MUTED)
    c.circle(width - pad - round(width * 0.035), top + round(width * 0.035), round(width * 0.035), CARD)

    # Hero card / chart varies by slide.
    y = round(height * 0.22)
    c.rect(pad, y, width - pad * 2, round(height * 0.27), CARD)
    c.rect(pad + round(width * 0.05), y + round(height * 0.035), round(width * 0.28), round(height * 0.012), ACCENT)
    c.rect(pad + round(width * 0.05), y + round(height * 0.065), round(width * 0.50), round(height * 0.010), TEXT)
    if variant % 3 == 0:
        # A simple sparkline.
        points = [(pad + round(width * 0.06) + i * round((width - pad * 2 - width * 0.12) / 8), y + round(height * (0.19 - 0.035 * ((i * 37 + variant * 11) % 5) / 4))) for i in range(9)]
        for i in range(len(points) - 1):
            x0, y0 = points[i]
            x1, y1 = points[i + 1]
            steps = max(1, x1 - x0)
            for s in range(steps):
                t = s / steps
                c.rect(round(x0 + (x1 - x0) * t), round(y0 + (y1 - y0) * t), 5, 5, ACCENT)
    else:
        for i in range(7):
            h = round(height * (0.035 + 0.075 * ((i * 13 + variant * 7) % 5) / 4))
            c.rect(pad + round(width * 0.06) + i * round(width * 0.095), y + round(height * 0.24) - h, round(width * 0.052), h, ACCENT if i % 2 == 0 else PURPLE)

    # List rows.
    list_top = round(height * 0.53)
    for i in range(4):
        row = list_top + i * round(height * 0.095)
        c.rect(pad, row, width - pad * 2, round(height * 0.075), (15, 23, 37))
        c.circle(pad + round(width * 0.045), row + round(height * 0.0375), round(width * 0.023), (ACCENT, PURPLE, GREEN, ACCENT)[i % 4])
        c.rect(pad + round(width * 0.09), row + round(height * 0.018), round(width * (0.24 + 0.06 * (i % 3))), round(height * 0.010), TEXT)
        c.rect(pad + round(width * 0.09), row + round(height * 0.043), round(width * (0.16 + 0.05 * (i % 2))), round(height * 0.008), MUTED)
        c.rect(width - pad - round(width * 0.07), row + round(height * 0.031), round(width * 0.035), round(height * 0.009), ACCENT)

    # Bottom navigation.
    nav_y = height - round(height * 0.07)
    c.rect(0, nav_y, width, round(height * 0.07), (10, 16, 27))
    for i in range(4):
        x = round(width * (0.125 + i * 0.25))
        c.circle(x, nav_y + round(height * 0.026), round(width * 0.018), ACCENT if i == (variant % 4) else MUTED)
        c.rect(x - round(width * 0.022), nav_y + round(height * 0.050), round(width * 0.044), round(height * 0.005), MUTED)
    return c


def draw_icon(size: int) -> Canvas:
    c = Canvas(size, size)
    c.vertical_gradient((16, 45, 70), (6, 10, 18))
    c.circle(round(size * 0.74), round(size * 0.24), round(size * 0.46), (20, 67, 95))
    c.circle(round(size * 0.50), round(size * 0.50), round(size * 0.27), (8, 14, 24))
    c.circle(round(size * 0.50), round(size * 0.50), round(size * 0.22), ACCENT)
    c.circle(round(size * 0.50), round(size * 0.50), round(size * 0.14), (8, 14, 24))
    c.rect(round(size * 0.50), round(size * 0.36), round(size * 0.055), round(size * 0.28), ACCENT)
    return c


def main() -> None:
    SHOTS.mkdir(parents=True, exist_ok=True)
    phone = {i: draw_ui(1080, 2400, i).png() for i in range(7)}
    tablet = {i: draw_ui(1200, 1920, i).png() for i in range(7)}
    iphone = {i: draw_ui(1320, 2868, i).png() for i in range(7)}

    names = ["home", "insights", "history", "network", "compare", "settings", "sync"]
    for device, images in (("phone", phone), ("tablet-7", tablet), ("iphone-6.9", iphone)):
        platform = "ios" if device == "iphone-6.9" else "android"
        locales = ["en-US", "de-DE", "hi-IN"] if platform == "android" else ["en-US"]
        for locale in locales:
            target = SHOTS / platform / device / locale
            target.mkdir(parents=True, exist_ok=True)
            for i, name in enumerate(names, start=1):
                (target / f"{i:02}-{name}.png").write_bytes(images[i - 1])

    (SHOTS / "icon.png").write_bytes(draw_icon(1024).png())
    shutil.copyfile(SHOTS / "icon.png", SHOTS / "icon-ios.png")

    print(f"wrote synthetic screenshots under {SHOTS}")


if __name__ == "__main__":
    main()