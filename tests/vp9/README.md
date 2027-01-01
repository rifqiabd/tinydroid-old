Streams that ffmpeg cannot make, for `tests/vp9.sh`, and the MD5 of the pictures that `vpxdec --i420 --rawvideo` of libvpx 1.14.1 makes of them. They were made with the encoder of libvpx from computed pictures.

- `sizes`, `sizes-live`: the size changes every four pictures, without a new key picture; the live one has the settings for calls
- `alone`: in the middle a picture that is made from no other one but is no key picture. It is hidden at first and shown later.
