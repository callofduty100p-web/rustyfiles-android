#!/usr/bin/env python3
"""Renders PNG previews of the RustyFiles logo from the same geometry as
branding/logo.svg and android/app/src/main/res/drawable/ic_launcher_fg.xml.

No third-party packages: pure-Python supersampled rasterizer + zlib PNG writer.
Usage: python3 branding/render_preview.py [out-dir]
"""
import math
import struct
import sys
import zlib
from pathlib import Path


def cubic(p0, p1, p2, p3, steps=16):
    pts = []
    for i in range(1, steps + 1):
        t = i / steps
        mt = 1 - t
        x = mt**3 * p0[0] + 3 * mt**2 * t * p1[0] + 3 * mt * t**2 * p2[0] + t**3 * p3[0]
        y = mt**3 * p0[1] + 3 * mt**2 * t * p1[1] + 3 * mt * t**2 * p2[1] + t**3 * p3[1]
        pts.append((x, y))
    return pts


def path_to_poly(segments):
    """segments: list of ('M',(x,y)) | ('L',(x,y)) | ('C',c1,c2,end) | ('Z',)."""
    pts = []
    cur = None
    for seg in segments:
        op = seg[0]
        if op == "M":
            cur = seg[1]
            pts.append(cur)
        elif op == "L":
            cur = seg[1]
            pts.append(cur)
        elif op == "C":
            pts.extend(cubic(cur, seg[1], seg[2], seg[3]))
            cur = seg[3]
        elif op == "Z":
            pass
    return pts


def inside_poly(x, y, pts):
    c = False
    j = len(pts) - 1
    for i in range(len(pts)):
        xi, yi = pts[i]
        xj, yj = pts[j]
        if (yi > y) != (yj > y):
            xint = (xj - xi) * (y - yi) / (yj - yi) + xi
            if x < xint:
                c = not c
        j = i
    return c


def inside_rounded_rect(x, y, x0, y0, x1, y1, r):
    if x < x0 or x > x1 or y < y0 or y > y1:
        return False
    cx = min(max(x, x0 + r), x1 - r)
    cy = min(max(y, y0 + r), y1 - r)
    dx, dy = x - cx, y - cy
    return dx * dx + dy * dy <= r * r


BACK = path_to_poly([
    ("M", (36, 31)), ("L", (46.5, 31)),
    ("C", (49.3, 31), (51.2, 32.1), (52.8, 34.4)),
    ("L", (54.6, 37)), ("L", (73, 37)),
    ("C", (76.3, 37), (79, 39.7), (79, 43)),
    ("L", (79, 48)), ("L", (29, 48)), ("L", (29, 38)),
    ("C", (29, 34.1), (32.1, 31), (36, 31)),
])
R_OUTER = path_to_poly([
    ("M", (41, 51)), ("L", (56.8, 51)),
    ("C", (62.6, 51), (66.5, 54.1), (66.5, 58.5)),
    ("C", (66.5, 62.2), (64.3, 64.8), (60.6, 65.8)),
    ("L", (67.5, 73)), ("L", (60.5, 73)), ("L", (54.5, 66.4)),
    ("L", (47, 66.4)), ("L", (47, 73)), ("L", (41, 73)),
])
R_HOLE = path_to_poly([
    ("M", (47, 56.4)), ("L", (47, 61.2)), ("L", (55.9, 61.2)),
    ("C", (58.6, 61.2), (60.4, 59.9), (60.4, 58.8)),
    ("C", (60.4, 57.7), (58.6, 56.4), (55.9, 56.4)),
])
MONO_BODY = path_to_poly([
    ("M", (36, 31)), ("L", (46.5, 31)),
    ("C", (49.3, 31), (51.2, 32.1), (52.8, 34.4)),
    ("L", (54.6, 37)), ("L", (73, 37)),
    ("C", (76.3, 37), (79, 39.7), (79, 43)),
    ("L", (79, 72)),
    ("C", (79, 75.3), (76.3, 78), (73, 78)),
    ("L", (35, 78)),
    ("C", (31.7, 78), (29, 75.3), (29, 72)),
    ("L", (29, 38)),
    ("C", (29, 34.1), (32.1, 31), (36, 31)),
])


def hex_rgba(h):
    h = h.lstrip("#")
    return (int(h[0:2], 16), int(h[2:4], 16), int(h[4:6], 16), 255)


def render(size, out, *, rounded_bg=True):
    ss = 3
    W = size * ss
    scale = W / 108.0
    # RGBA float layers at supersampled resolution
    buf = [[0.0, 0.0, 0.0, 0.0] for _ in range(W * W)]

    def paint(shape_fn, color, bbox=(20, 88)):
        r, g, b, a = hex_rgba(color)
        x0 = max(0, int(bbox[0] * scale)); x1 = min(W, int(bbox[1] * scale))
        y0 = max(0, int(bbox[0] * scale)); y1 = min(W, int(bbox[1] * scale))
        for py in range(y0, y1):
            y = (py + 0.5) / scale
            row = py * W
            for px in range(x0, x1):
                x = (px + 0.5) / scale
                if shape_fn(x, y):
                    p = buf[row + px]
                    p[0], p[1], p[2], p[3] = float(r), float(g), float(b), 255.0

    if rounded_bg:
        paint(lambda x, y: inside_rounded_rect(x, y, 0, 0, 108, 108, 24), "#E8622C", (0, 108))
    paint(lambda x, y: inside_poly(x, y, BACK), "#FFD2B3")
    paint(lambda x, y: inside_rounded_rect(x, y, 29, 45, 79, 78, 6.5), "#FFF7F0")
    paint(lambda x, y: inside_poly(x, y, R_OUTER) and not inside_poly(x, y, R_HOLE), "#231A16")

    raw = bytearray()
    for y in range(size):
        raw.append(0)
        for x in range(size):
            r = g = b = a = 0.0
            for sy in range(ss):
                row = (y * ss + sy) * W
                for sx in range(ss):
                    p = buf[row + x * ss + sx]
                    r += p[0]; g += p[1]; b += p[2]; a += p[3]
            n = ss * ss
            raw.extend((int(r / n + 0.5), int(g / n + 0.5), int(b / n + 0.5), int(a / n + 0.5)))

    def chunk(tag, data):
        return struct.pack(">I", len(data)) + tag + data + struct.pack(">I", zlib.crc32(tag + data) & 0xFFFFFFFF)

    png = b"\x89PNG\r\n\x1a\n"
    png += chunk(b"IHDR", struct.pack(">IIBBBBB", size, size, 8, 6, 0, 0, 0))
    png += chunk(b"IDAT", zlib.compress(bytes(raw), 9))
    png += chunk(b"IEND", b"")
    Path(out).write_bytes(png)
    print(f"wrote {out} ({size}x{size})")


def render_mono(size, out):
    ss = 3
    W = size * ss
    scale = W / 108.0
    buf = [0.0] * (W * W)

    # even-odd over body + R outer + R hole
    for py in range(int(20 * scale), int(88 * scale)):
        y = (py + 0.5) / scale
        row = py * W
        for px in range(int(20 * scale), int(88 * scale)):
            x = (px + 0.5) / scale
            inside_count = (
                inside_poly(x, y, MONO_BODY)
                + inside_poly(x, y, R_OUTER)
                + inside_poly(x, y, R_HOLE)
            )
            if inside_count % 2 == 1:
                buf[row + px] = 255.0

    def chunk(tag, data):
        return struct.pack(">I", len(data)) + tag + data + struct.pack(">I", zlib.crc32(tag + data) & 0xFFFFFFFF)

    png = b"\x89PNG\r\n\x1a\n"
    png += chunk(b"IHDR", struct.pack(">IIBBBBB", size, size, 8, 6, 0, 0, 0))
    # Preview only: composite the tintable white mark over the warm charcoal tile.
    raw = bytearray()
    for y in range(size):
        raw.append(0)
        for x in range(size):
            v = 0.0
            for sy in range(ss):
                row = (y * ss + sy) * W
                for sx in range(ss):
                    v += buf[row + x * ss + sx]
            alpha = v / (ss * ss) / 255.0
            raw.extend((
                int(35 + (255 - 35) * alpha + 0.5),
                int(26 + (255 - 26) * alpha + 0.5),
                int(22 + (255 - 22) * alpha + 0.5),
                255,
            ))
    png += chunk(b"IDAT", zlib.compress(bytes(raw), 9))
    png += chunk(b"IEND", b"")
    Path(out).write_bytes(png)
    print(f"wrote {out} ({size}x{size})")


if __name__ == "__main__":
    out_dir = Path(sys.argv[1]) if len(sys.argv) > 1 else Path(__file__).parent
    out_dir.mkdir(parents=True, exist_ok=True)
    render(512, out_dir / "logo-preview.png", rounded_bg=True)
    render_mono(512, out_dir / "logo-monochrome-preview.png")
