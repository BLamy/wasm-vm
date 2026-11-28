#!/usr/bin/env python3
"""E5-T46 verifier: minimal PNG decoder (8-bit RGB/RGBA, non-interlaced) and a diff of two screenshots:
count of differing pixels and their bounding box; optional pixel probes. Usage: pngdiff.py A B [x,y ...]"""
import sys, zlib, struct
def load(p):
    d = open(p, 'rb').read(); assert d[:8] == b'\x89PNG\r\n\x1a\n'
    i, idat = 8, b''
    while i < len(d):
        n, t = struct.unpack('>I4s', d[i:i+8]); c = d[i+8:i+8+n]; i += 12 + n
        if t == b'IHDR': w, h, bd, ct, _, _, il = struct.unpack('>IIBBBBB', c)
        elif t == b'IDAT': idat += c
    assert bd == 8 and il == 0 and ct in (2, 6), (bd, ct, il)
    bpp = 3 if ct == 2 else 4; raw = zlib.decompress(idat); stride = w * bpp
    rows, prev, o = [], bytearray(stride), 0
    for y in range(h):
        f = raw[o]; line = bytearray(raw[o+1:o+1+stride]); o += 1 + stride
        for x in range(stride):
            a = line[x-bpp] if x >= bpp else 0; b = prev[x]; c = prev[x-bpp] if x >= bpp else 0
            if f == 1: line[x] = (line[x] + a) & 255
            elif f == 2: line[x] = (line[x] + b) & 255
            elif f == 3: line[x] = (line[x] + (a + b) // 2) & 255
            elif f == 4:
                pa, pb, pc = abs(b - c), abs(a - c), abs(a + b - 2 * c)
                line[x] = (line[x] + (a if pa <= pb and pa <= pc else b if pb <= pc else c)) & 255
        rows.append(bytes(line)); prev = line
    return w, h, bpp, rows
def px(img, x, y):
    w, h, bpp, rows = img; return tuple(rows[y][x*bpp:x*bpp+3])
A, B = load(sys.argv[1]), load(sys.argv[2])
assert A[:2] == B[:2]
n, box = 0, [10**9, 10**9, -1, -1]
for y in range(A[1]):
    if A[3][y] == B[3][y] and A[2] == B[2]: continue
    for x in range(A[0]):
        if px(A, x, y) != px(B, x, y):
            n += 1; box = [min(box[0], x), min(box[1], y), max(box[2], x), max(box[3], y)]
print(f"{sys.argv[1]} vs {sys.argv[2]}: {n} differing pixels" + (f", bbox x {box[0]}-{box[2]} y {box[1]}-{box[3]}" if n else ""))
for a in sys.argv[3:]:
    x, y = map(int, a.split(',')); print(f"  ({x},{y}) A={px(A,x,y)} B={px(B,x,y)}")
