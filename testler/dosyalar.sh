#!/bin/bash
# dosya_turleri testi için örnek dosyalar üretir (ffmpeg gerekir).
cd "$(dirname "$0")/.."; o=target/ornekler; mkdir -p $o
f() { ffmpeg -y -v error -f s16le -ar 16000 -ac 1 -i testler/ornek.pcm "$@"; }
f -ar 48000 -ac 2 $o/konusma.wav; f -ar 44100 $o/konusma.mp3; f $o/konusma.m4a; f -c:a libopus $o/konusma.ogg
f -c:a libopus $o/konusma.opus; f $o/konusma.flac; f -c:a libopus $o/konusma.webm
f -f lavfi -i color=size=64x64:rate=10 -shortest "$o/konusma türkçe ad.mp4"
f -f lavfi -i color=size=64x64:rate=10 -shortest $o/konusma.mkv
f -c:a libopencore_amrnb -ar 8000 $o/konusma.amr 2>/dev/null || rm -f $o/konusma.amr
ffmpeg -y -v error -f lavfi -i anullsrc=r=16000:cl=mono -t 5 $o/sessiz.wav
ffmpeg -y -v error -f lavfi -i color=size=64x64:rate=10 -t 2 $o/sessizvideo.mp4
echo "bu bir ses degil" > $o/bozuk.mp3; : > $o/bos.wav
