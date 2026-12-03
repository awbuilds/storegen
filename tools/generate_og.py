#!/usr/bin/env python3
# SPDX-License-Identifier: MIT
"""Generate the website's social card from Storegen's own sample renders."""
from pathlib import Path
from PIL import Image, ImageDraw, ImageFont

ROOT = Path(__file__).resolve().parents[1]
ASSETS = ROOT / "website" / "assets"
OUT = ASSETS / "og.png"
W, H = 1200, 630
img = Image.new("RGB", (W, H), (7, 11, 20))
draw = ImageDraw.Draw(img, "RGBA")
for y in range(H):
    t = y / H
    draw.line([(0, y), (W, y)], fill=(int(7 + 6 * t), int(11 + 16 * t), int(20 + 22 * t), 255))
glow = Image.new("RGBA", (W, H), (0, 0, 0, 0))
gd = ImageDraw.Draw(glow)
for radius in range(420, 0, -8):
    gd.ellipse([W - 280 - radius, -240 - radius, W - 280 + radius, -240 + radius], fill=(57, 208, 255, int(14 * (1 - radius / 420))))
img = Image.alpha_composite(img.convert("RGBA"), glow).convert("RGB")
draw = ImageDraw.Draw(img, "RGBA")
for x in range(0, W, 60):
    draw.line([(x, 0), (x, H)], fill=(255, 255, 255, 8), width=1)
for y in range(0, H, 60):
    draw.line([(0, y), (W, y)], fill=(255, 255, 255, 8), width=1)
font_path = ASSETS / "Inter-Variable.ttf"
def font(size, weight=400):
    f = ImageFont.truetype(str(font_path), size)
    try:
        f.set_variation_by_axes([weight])
    except Exception:
        pass
    return f
accent, text, muted = (57, 208, 255), (247, 250, 255), (154, 168, 188)
draw.rounded_rectangle([64, 58, 112, 106], radius=16, fill=(11, 18, 32), outline=(57, 208, 255, 120), width=2)
draw.ellipse([76, 70, 100, 94], outline=accent, width=5)
draw.rectangle([87, 70, 89, 94], fill=accent)
draw.text((128, 57), "STOREGEN", font=font(24, 750), fill=text)
draw.text((64, 170), "Store screenshots,", font=font(62, 800), fill=text)
draw.text((64, 244), "without the browser.", font=font(62, 800), fill=text)
draw.text((64, 348), "Native, deterministic marketing assets", font=font(22, 430), fill=muted)
draw.text((64, 380), "for Google Play and the App Store.", font=font(22, 430), fill=muted)
draw.rounded_rectangle([64, 438, 418, 494], radius=14, fill=(12, 22, 36), outline=(57, 208, 255, 90), width=1)
draw.text((88, 452), "cargo install --git ... storegen", font=font(20, 520), fill=accent)
draw.text((64, 540), "MIT  ·  Rust + Rune  ·  Offline by default", font=font(20, 520), fill=muted)
def paste_phone(path, box, angle=0):
    phone = Image.open(path).convert("RGBA")
    target_w, target_h = box[2] - box[0], box[3] - box[1]
    scale = max(target_w / phone.width, target_h / phone.height)
    phone = phone.resize((max(1, int(phone.width * scale)), max(1, int(phone.height * scale))), Image.LANCZOS)
    phone = phone.crop(((phone.width - target_w)//2, (phone.height - target_h)//2, (phone.width - target_w)//2 + target_w, (phone.height - target_h)//2 + target_h))
    phone = phone.rotate(angle, expand=True, resample=Image.BICUBIC)
    mask = Image.new("L", phone.size, 0)
    ImageDraw.Draw(mask).rounded_rectangle([0, 0, phone.width, phone.height], radius=28, fill=255)
    shadow = Image.new("RGBA", phone.size, (0, 0, 0, 0))
    ImageDraw.Draw(shadow).rounded_rectangle([0, 0, phone.width, phone.height], radius=28, fill=(0, 0, 0, 120))
    img.paste(shadow, (box[0] + 18, box[1] + 18), mask)
    img.paste(phone, (box[0], box[1]), mask)
paste_phone(ASSETS / "gallery" / "home.png", (742, 78, 942, 434), -4)
paste_phone(ASSETS / "gallery" / "insights.png", (946, 150, 1146, 506), 5)
OUT.parent.mkdir(parents=True, exist_ok=True)
img.save(OUT, optimize=True)
print(OUT, OUT.stat().st_size)