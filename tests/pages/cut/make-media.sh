#!/bin/sh
# Makes the three clips the example opens with (public/*.mp4). They are
# drawn and sung by ffmpeg's own generators, so nothing here is anyone's
# footage. Run by hand; the app only reads what this left.
set -e
cd "$(dirname "$0")/public"
ff() { ffmpeg -hide_banner -loglevel error -y "$@"; }
enc="-c:v libx264 -preset slow -pix_fmt yuv420p -g 30 -bf 2 -c:a aac -b:a 96k -ac 2 -movflags +faststart"
chord() { echo "aevalsrc=(sin(2*PI*$1*t)+sin(2*PI*$2*t)+sin(2*PI*$3*t))*0.12*(0.75+0.25*sin(2*PI*$4*t)):s=48000:d=$5"; }
# A dive into the Mandelbrot set.
ff -f lavfi -i "mandelbrot=size=960x540:rate=30:start_scale=2.4:end_scale=0.02:end_pts=180:maxiter=600" \
  -f lavfi -i "$(chord 110 164.81 220 0.5 6)" -t 6 -b:v 1100k $enc dive.mp4
# Slow colour.
ff -f lavfi -i "gradients=size=960x540:rate=30:c0=#ff5f6d:c1=#ffc371:c2=#24c6dc:c3=#514a9d:nb_colors=4:speed=0.02:duration=5" \
  -f lavfi -i "$(chord 261.63 329.63 392 2 5)" -b:v 500k $enc glow.mp4
# Conway's Life, left to grow.
ff -f lavfi -i "life=size=240x135:rate=30:mold=12:life_color=#7CFFCB:death_color=#0b3d2e:mold_color=#00916e:ratio=0.12:random_seed=7" \
  -f lavfi -i "$(chord 196 246.94 293.66 4 5)" -t 5 -vf "scale=960:540:flags=neighbor" -b:v 900k $enc life.mp4
ls -l
# A tune for the music track: sixteen seconds of a slow arpeggio.
ff -f lavfi -i "aevalsrc=0.22*sin(2*PI*t*(220*pow(2\,floor(mod(t*2\,8))*0.25)))*exp(-3*mod(t*2\,1))+0.08*sin(2*PI*110*t):s=44100:d=16" -ac 2 -c:a aac -b:a 64k tune.m4a
# The badge laid over the third clip: a disc with an H, on nothing (so the
# film shows through its corners). Written out as a PNG by hand.
python3 - <<'PY'
import struct, zlib
N = 240
def chunk(kind, body):
    return struct.pack(">I", len(body)) + kind + body + struct.pack(">I", zlib.crc32(kind + body))
rows = b""
for y in range(N):
    row = bytearray([0])
    for x in range(N):
        dx, dy = x - N / 2 + 0.5, y - N / 2 + 0.5
        d = (dx * dx + dy * dy) ** 0.5
        edge = max(0.0, min(1.0, N / 2 - 2 - d))            # the disc, soft at its rim
        ring = max(0.0, min(1.0, 4 - abs(d - (N / 2 - 14))))  # a white ring inside it
        h = (abs(abs(dx) - 34) < 13 and abs(dy) < 62) or (abs(dx) < 34 and abs(dy) < 12)
        white = 1.0 if h else ring
        r, g, b = (79 + (255 - 79) * white, 140 + (255 - 140) * white, 255)
        row += bytes([int(r), int(g), int(b), int(255 * edge)])
    rows += bytes(row)
png = b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", struct.pack(">IIBBBBB", N, N, 8, 6, 0, 0, 0)) + chunk(b"IDAT", zlib.compress(rows, 9)) + chunk(b"IEND", b"")
open("badge.png", "wb").write(png)
PY
ls -l badge.png
