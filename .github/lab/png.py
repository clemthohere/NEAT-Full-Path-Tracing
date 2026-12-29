# NEAT by clemthohere - https://github.com/clemthohere/NEAT-Xbox-compatibility-layer
# Copyright (C) 2026 clemthohere. GPL-3.0-or-later, with the attribution term in NOTICE.md (GPLv3 section 7b). Keep this notice.
# The pictures of a run as text in its log: name, then a PNG in base 64.
import base64, glob, os, struct, sys, zlib
for f in sorted(glob.glob(sys.argv[1] + '/*.ppm')):
    b = open(f, 'rb').read(); head, px = b.split(b'\n', 1); _, w, h, _ = head.split(); w, h = int(w), int(h); px = px[:w * h * 3]
    rows = b''.join(b'\1' + bytes((px[y * w * 3 + i] - (px[y * w * 3 + i - 3] if i > 2 else 0)) & 255 for i in range(w * 3)) for y in range(h))
    part = lambda k, d: struct.pack('>I', len(d)) + k + d + struct.pack('>I', zlib.crc32(k + d))
    png = b'\x89PNG\r\n\x1a\n' + part(b'IHDR', struct.pack('>IIBBBBB', w, h, 8, 2, 0, 0, 0)) + part(b'IDAT', zlib.compress(rows, 9)) + part(b'IEND', b'')
    t = base64.b64encode(png).decode()
    print('PNG', os.path.basename(f)[:-4], len(t))
    for i in range(0, len(t), 4000): print('PNG:' + t[i:i + 4000])
for f in sorted(glob.glob(sys.argv[1] + '/*.hair')): # (numbers of hair, "told=hair": deflated, in base 64)
    t = base64.b64encode(zlib.compress(open(f, 'rb').read(), 9)).decode(); print('PNGH', os.path.basename(f)[:-5], len(t))
    for i in range(0, len(t), 4000): print('PNGH:' + t[i:i + 4000])
