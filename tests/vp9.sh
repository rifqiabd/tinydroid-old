#!/bin/bash
# vp9.sh [names]: streams from libvpx with many settings must decode bit for bit like in ffmpeg, and those in tests/vp9 like in libvpx. VP9: the example program, if it is built already. V=1: a line for each
cd "$(dirname "$0")/.."; [ -n "$VP9" ] || cargo build --release -q -p tinydroid-core --example vp9 2>/dev/null; A=${VP9:-target/release/examples/vp9}; D=${D:-$(mktemp -d)}; J=${J:-$(nproc)}; W=" $* "
S="testsrc2=s=354x288:r=25:d=1.2,noise=alls=12:allf=t"; M="mandelbrot=s=416x240:r=30:end_pts=60,trim=end_frame=40"
t() { [ "$W" = "  " ] || [[ "$W" = *" $1 "* ]] || return; while [ $(jobs -rp | wc -l) -ge $J ]; do wait -n; done; one "$@" > $D/$1.txt 2>&1 & }
one() { # name, source, more for the encoder; without a source it is a file of ours
    local f=$D/$1.ivf r q l=
    if [ -n "$2" ]; then ffmpeg -v error -y -f lavfi -i "$2" -pix_fmt yuv420p -c:v libvpx-vp9 -threads 1 -deadline good -cpu-used 4 $3 $f < /dev/null || { echo "BAD $1: not encoded"; return; }; ffmpeg -v error -y -i $f -f rawvideo -pix_fmt yuv420p - < /dev/null | md5sum | cut -c1-32 > $D/$1.md5
    else cp tests/vp9/$1.ivf tests/vp9/$1.md5 $D/; fi
    r=$(timeout 60 $A $f $D/$1.b 2>&1 | tail -1)
    q=$(timeout 60 $A $f --player 2>&1) || echo "BAD $1 in a player: $q"
    # the same with packets missing or damaged
    case $1 in alone|sizes|tiny|live|tiles) l=$(timeout 100 $A $f --hurt 2>&1) || echo "BAD $1 with damage: $l"; q="$q; damaged: $l";; esac
    if [ "$(md5sum < $D/$1.b | cut -c1-32)" = "$(cat $D/$1.md5)" ]; then echo "ok $1: same, $r; in a player: $q"; else echo "BAD $1: DIFFERENT, $r"; fi
    rm -f $D/$1.b
}
t alone; t sizes; t sizes-live
t plain "$S" "-b:v 400k -auto-alt-ref 0 -lag-in-frames 0"
t hidden "$M" "-b:v 400k -auto-alt-ref 6 -lag-in-frames 25 -cpu-used 1"
t best "$M" "-b:v 600k -deadline best -cpu-used 0 -t 0.5"
t low "$S" "-b:v 30k"
t high "$S" "-b:v 9000k -t 0.6"
t lossless "$M" "-lossless 1 -t 0.3"
t live "$S" "-b:v 300k -deadline realtime -cpu-used 7 -error-resilient 1 -aq-mode 3"
t calls "$M" "-b:v 200k -deadline realtime -cpu-used 5 -lag-in-frames 0"
t parallel "$M" "-b:v 400k -frame-parallel 1"
for i in 1 2 4; do t aq$i "$M" "-b:v 300k -aq-mode $i"; done
t sharp "$S" "-b:v 200k -sharpness 5"
t tiles "testsrc2=s=1100x300:r=25:d=0.8" "-b:v 900k -tile-columns 2 -tile-rows 1"
t tile-rows "testsrc2=s=640x362:r=25:d=0.8" "-b:v 500k -tile-columns 1 -tile-rows 2"
t screen "$S" "-b:v 400k -tune-content screen"
t fade "testsrc2=s=320x240:r=25:d=1.6,fade=in:0:20,fade=out:20:20" "-b:v 300k"
t upright "testsrc2=s=720x1280:r=30:d=0.5" "-b:v 1500k"
for s in 2x2 16x16 34x50 66x66 130x98 200x210 8x200 321x183; do t size-$s "testsrc2=s=$s:r=25:d=0.5" "-b:v 150k"; done
t tiny "testsrc=s=50x34:r=25:d=1" "-b:v 60k"
wait; [ -n "$V" ] && cat $D/*.txt || grep -h ^BAD $D/*.txt; ok=$(cat $D/*.txt | grep -c "^ok"); bad=$(cat $D/*.txt | grep -c "^BAD")
echo "$ok same, $bad different"; [ -z "$KEEP" ] && rm -rf $D; [ $bad = 0 ]
