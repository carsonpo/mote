#!/bin/sh
# Makes tests/fixtures/mp4: files written by ffmpeg, and for each a list of
# its packets as ffprobe reads them (track, offset, size, decode time, show
# time, duration, key), which is what the mp4 battery's index should say.
# Run by hand when the set should change; the tests only read what it left.
set -e
cd "$(dirname "$0")"
mkdir -p mp4
cd mp4
rm -f ./*.mp4 ./*.mov ./*.txt ./*.wav
ff() { ffmpeg -hide_banner -loglevel error -y "$@"; }
pic="-f lavfi -i testsrc2=size=160x120:rate=30:duration=1.5"
tone="-f lavfi -i sine=frequency=440:sample_rate=48000:duration=1.5"
x264="-c:v libx264 -preset veryfast -pix_fmt yuv420p -b:v 60k -g 15"
# B-frames, so decode order is not show order; stereo AAC; the index first.
ff $pic $tone $x264 -bf 2 -c:a aac -b:a 48k -ac 2 -movflags +faststart plain.mp4
# QuickTime, 24 frames a second, no B-frames, mono at 44.1 kHz, index last.
ff -f lavfi -i testsrc2=size=160x120:rate=24:duration=1.5 -f lavfi -i sine=frequency=330:sample_rate=44100:duration=1.5 \
  $x264 -bf 0 -c:a aac -b:a 32k -ac 1 flat.mov
# Held on its side, as a phone writes it.
ff -display_rotation 90 -i plain.mp4 -c copy turned.mp4
ff $pic $x264 -bf 2 silent.mp4
# Audio that is not AAC.
ff $pic -f lavfi -i sine=frequency=440:sample_rate=8000:duration=1.5 $x264 -bf 0 -c:a pcm_s16le -ac 1 pcm.mov
# Fragmented: the index names the tracks and holds no samples.
ff $pic $x264 -bf 0 -movflags frag_keyframe+empty_moov pieces.mp4
ff $pic -c:v libx265 -preset ultrafast -x265-params log-level=error -tag:v hvc1 -pix_fmt yuv420p -b:v 60k hevc.mp4
# Frame N is a flat grey of 16 + 3N, and the sound is silence but for a
# tenth of a second of tone from 1.0 s: for testing that the right frame is
# shown and that sound stays where it was.
ff -f lavfi -i "color=black:size=160x120:rate=30:duration=2.1,geq=lum='16+3*N':cb=128:cr=128" \
  -f lavfi -i "aevalsrc=sin(2*PI*1000*t)*between(t\,1\,1.1)*0.5:s=48000:d=2.1" \
  -c:v libx264 -preset veryfast -pix_fmt yuv420p -crf 12 -g 12 -bf 2 -c:a aac -b:a 64k -ac 2 count.mp4
# Half a second of 660 Hz on its own, for a film's sound track.
ff -f lavfi -i "sine=frequency=660:sample_rate=16000:duration=0.5" -ac 1 -c:a pcm_s16le tone.wav
for f in plain.mp4 flat.mov turned.mp4 silent.mp4 hevc.mp4; do
  ffprobe -v error -show_entries packet=stream_index,pos,size,dts,pts,duration,flags -of csv=p=0 "$f" |
    awk -F, '{ print $1, $6, $5, $3, $2, $4, ($7 ~ /K/) ? 1 : 0 }' > "${f%.*}.txt"
done
ls -l
