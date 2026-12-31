#!/bin/bash
# kamera.sh <tinydroid binary> <image>: the camera and the microphone, with a drawing and a tone in their place (a development build has them: TINYDROID_CAMERA=test, TINYDROID_MIC=test).
# What a real camera gives comes from the system and has to be tried on a computer that has one.
B=$(realpath "$1"); I=$(realpath "$2"); cd "$(dirname "$0")/.."; T=$(mktemp -d); N=0; F=0
export TINYDROID_CAMERA=test TINYDROID_MIC=test
ok() { if eval "$2"; then N=$((N + 1)); else F=$((F + 1)); echo "FAILED: $1"; tail -${L:-6} $T/log | cut -c1-200; fi; }
A=target/kamera.apk; [ -f $A ] && [ -z "$(find tests/kamera -newer $A -type f)" ] || bash tests/apk.sh tests/kamera $A > /dev/null || exit 1
run() { local d=$T/$1 s=$2; shift 2; $B $A --sys $I --data $d --locale en-US --log 4 --script "$s" "$@" > $T/log 2>&1; }
may() { mkdir -p $T/$1/data/system/grants; printf 'android.permission.%s\n' CAMERA RECORD_AUDIO > $T/$1/data/system/grants/tes.kamera; }
all() { n=$(grep -c 'Suite: .*: ok$' $T/log); f=$(grep -c 'Suite: .*: FAILED\|panick' $T/log); N=$((N + n)); F=$((F + f)); grep 'Suite: .*: FAILED\|panick\|Crash' $T/log | sed "s/^/$1:/" | cut -c1-220; }
# somebody is asked, twice, and then everything is there
run a "wait 1500; tap 566 722; wait 700; tap 566 722; wait 13000; tap 530 1216; wait 800; tap 530 1216; wait 1500"
all tall; ok "everything was tried" "grep -q 'Suite: photo: ok' $T/log && grep -q 'Suite: permission: ok' $T/log"
ok "the light is off in the end" "[ \$(grep -c '^camera: on' $T/log) = \$(grep -c '^camera: off' $T/log) ] && [ \$(grep -c '^microphone: on' $T/log) = \$(grep -c '^microphone: off' $T/log) ]"
# a wide device
may b; run b "wait 12500; tap 960 656; wait 800; tap 960 656; wait 1500" --size 1280x720
all wide; ok "a wide device" "grep -q 'Suite: photo: ok' $T/log"
# nobody has allowed it
run c "wait 2500" --prop debug.tes=denied
all denied; ok "who may not see gets no light" "grep -q 'Suite: denied: ok' $T/log && ! grep -q '^camera: on\|^microphone: on' $T/log"
# an app that may not use the camera asks for a photo: the light goes on when somebody says so, and not before
run e "wait 1500; say before; tap 530 1216; wait 1200; tap 530 1216; wait 800; tap 530 1216; wait 1200" --prop debug.tes=page
ok "a photo for an app without the permission" "grep -q 'Suite: photo: ok' $T/log && [ \"\$(grep -oE 'before|^camera: on' $T/log | head -2 | xargs)\" = 'before camera: on' ]"
# a computer without a camera and a microphone
TINYDROID_CAMERA= TINYDROID_MIC= run d "wait 2000"; ok "without a camera nobody is asked" "grep -q 'Suite: permission: FAILED \[-1, -1\]' $T/log && grep -q 'Suite: features: FAILED' $T/log"
echo "$N ok, $F failed"; [ -n "$KEEP" ] && cp -r $T $KEEP; rm -rf $T; [ $F = 0 ]
