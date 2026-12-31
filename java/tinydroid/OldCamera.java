package tinydroid;

import android.graphics.SurfaceTexture;
import android.hardware.Camera;
import android.view.Surface;
import java.lang.reflect.Method;
import java.util.*;

/** android.hardware.Camera, the interface that Android began with and that many apps still use to scan codes: what its native half does, over Cameras. */
final class OldCamera extends Cameras.Eye {
    private static final int ERROR = 1, SHUTTER = 2, FOCUS = 4, FRAME = 0x10, RAW = 0x80, JPEG = 0x100;
    private static final WeakHashMap<Camera, OldCamera> all = new WeakHashMap<>();
    private static Method post;
    private final Object ref; // what postEventFromNative wants
    private final TreeMap<String, String> p = new TreeMap<>();
    // (with the lock of this object)
    private Surface to; private boolean on, frames, own, wanted; private int shoot = -1, turn; private final ArrayDeque<byte[]> room = new ArrayDeque<>();

    private OldCamera(Object ref, int id) {
        super(id);
        this.ref = ref;
        StringBuilder s = new StringBuilder();
        for (int[] k : Cameras.SIZES) s.append(s.length() > 0 ? "," : "").append(k[0]).append('x').append(k[1]);
        for (String kv : ("preview-size=640x480;preview-size-values=" + s + ";picture-size=1920x1080;picture-size-values=" + s + ";video-size-values=" + s + ";preferred-preview-size-for-video=1280x720;preview-format=yuv420sp;preview-format-values=yuv420sp,yuv420p;picture-format=jpeg;picture-format-values=jpeg;"
            + "preview-frame-rate=30;preview-frame-rate-values=15,30;preview-fps-range=15000,30000;preview-fps-range-values=(15000,30000),(30000,30000);focus-mode=fixed;focus-mode-values=fixed;focal-length=4;horizontal-view-angle=62;vertical-view-angle=37;focus-distances=0.5,1,Infinity;"
            + "jpeg-quality=92;jpeg-thumbnail-quality=90;jpeg-thumbnail-width=0;jpeg-thumbnail-height=0;jpeg-thumbnail-size-values=0x0;rotation=0;whitebalance=auto;whitebalance-values=auto;effect=none;effect-values=none;antibanding=auto;antibanding-values=auto;"
            + "exposure-compensation=0;max-exposure-compensation=0;min-exposure-compensation=0;exposure-compensation-step=0;zoom=0;max-zoom=0;zoom-supported=false;smooth-zoom-supported=false;max-num-focus-areas=0;max-num-metering-areas=0;max-num-detected-faces-hw=0;max-num-detected-faces-sw=0;"
            + "auto-exposure-lock-supported=false;auto-whitebalance-lock-supported=false;video-snapshot-supported=false;video-stabilization-supported=false;recording-hint=false").split(";")) { int i = kv.indexOf('='); p.put(kv.substring(0, i), kv.substring(i + 1)); }
    }
    private void tell(int what, int a, Object o) {
        try {
            if (post == null) { post = Camera.class.getDeclaredMethod("postEventFromNative", Object.class, int.class, int.class, int.class, Object.class); post.setAccessible(true); }
            post.invoke(null, ref, what, a, 0, o);
        } catch (ReflectiveOperationException e) { android.util.Log.e("tinydroid", "camera", e); }
    }
    private static OldCamera of(Camera c) { synchronized (all) { OldCamera o = all.get(c); if (o == null) throw new RuntimeException("Camera is being used after Camera.release() was called"); return o; } }
    private int[] size(String key) { try { String[] s = p.get(key).split("x"); return new int[] { Integer.parseInt(s[0]), Integer.parseInt(s[1]) }; } catch (RuntimeException e) { return new int[] { 640, 480 }; } }

    // ---- what is seen ----
    int[] wants() { if (!on && shoot < 0) return null; int[] a = size("preview-size"), b = size("picture-size"); return shoot >= 0 || b[0] <= 1920 ? new int[] { Math.max(a[0], b[0]), Math.max(a[1], b[1]) } : a; }
    boolean ready() { return true; }
    void lost() { tell(ERROR, 100, null); }
    void seen(long at) {
        Surface s; byte[] b = null; boolean send, pic; int[] z; int t; boolean planar;
        synchronized (this) {
            pic = shoot >= 0; s = on ? to : null; z = size("preview-size"); t = turn; planar = "yuv420p".equals(p.get("preview-format"));
            send = on && frames && wanted && (!own || !room.isEmpty());
            if (send) if (own) b = room.poll(); else wanted = false;
            if (pic) { shoot = -1; on = false; }
        }
        int lies = Cameras.lies(id);
        if (s != null) {
            int[] k = Cameras.what(s);
            // a mirror first, and then turned as the app has said
            boolean front = id == Cameras.FRONT;
            if (k[0] > 0) Cameras.put(s, at, z[0], z[1], front ? -lies & 3 : lies, front, t);
        }
        if (send) {
            int ls = planar ? z[0] + 15 & ~15 : z[0], cs = planar ? ls / 2 + 15 & ~15 : ls / 2;
            if (b == null) b = new byte[(ls + cs) * z[1]];
            if (Cameras.bytes(b, z[0], z[1], lies, planar)) tell(FRAME, 0, b); else android.util.Log.e("tinydroid", "camera: a buffer of " + b.length + " bytes is too small for " + z[0] + "x" + z[1]);
        }
        if (pic) {
            int[] w = size("picture-size"); int r = 0, q = 92;
            try { r = Integer.parseInt(p.get("rotation")) / 90 & 3; q = Integer.parseInt(p.get("jpeg-quality")); } catch (RuntimeException e) { }
            byte[] j = Cameras.jpeg(r % 2 != 0 ? w[1] : w[0], r % 2 != 0 ? w[0] : w[1], lies - r & 3, false, q);
            tell(SHUTTER, 0, null); tell(RAW, 0, null); tell(JPEG, 0, j);
        }
    }

    // ---- the natives of Camera ----
    static int getNumberOfCameras() { return Cameras.count(); }
    static void _getCameraInfo(int id, Camera.CameraInfo i) { if (id < 0 || id >= Cameras.count()) throw new RuntimeException("Fail to get camera info"); i.facing = id == Cameras.FRONT ? 1 : 0; i.orientation = Cameras.mounted(id) * 90; i.canDisableShutterSound = true; }
    static int native_setup(Camera c, Object ref, int id, int hal, String pkg) {
        // (numbers of Linux: no such device, not allowed, in use)
        if (id < 0 || id >= Cameras.count()) return -19;
        if (!Cameras.may()) return -13;
        OldCamera o = new OldCamera(ref, id);
        if (!begin(o)) return -16;
        synchronized (all) { all.put(c, o); }
        return 0;
    }
    static void native_release(Camera c) { OldCamera o; synchronized (all) { o = all.remove(c); } if (o != null) o.end(); }
    static String native_getParameters(Camera c) { OldCamera o = of(c); synchronized (o) { StringBuilder s = new StringBuilder(); for (Map.Entry<String, String> e : o.p.entrySet()) s.append(s.length() > 0 ? ";" : "").append(e.getKey()).append('=').append(e.getValue()); return s.toString(); } }
    static void native_setParameters(Camera c, String s) {
        OldCamera o = of(c);
        TreeMap<String, String> n = new TreeMap<>();
        for (String kv : s.split(";")) { int i = kv.indexOf('='); if (i > 0) n.put(kv.substring(0, i), kv.substring(i + 1)); }
        for (String k : new String[] { "preview-size", "picture-size" }) { String v = n.get(k); if (v == null || !("," + o.p.get(k + "-values") + ",").contains("," + v + ",")) throw new RuntimeException("setParameters failed"); }
        synchronized (o) { o.p.putAll(n); o.stir(); }
    }
    static void setPreviewSurface(Camera c, Surface s) { OldCamera o = of(c); synchronized (o) { o.to = s; } }
    static void setPreviewTexture(Camera c, SurfaceTexture t) { setPreviewSurface(c, t == null ? null : new Surface(t)); }
    static void startPreview(Camera c) { OldCamera o = of(c); synchronized (o) { o.on = true; o.stir(); } }
    static void _stopPreview(Camera c) { OldCamera o = of(c); synchronized (o) { o.on = false; } }
    static boolean previewEnabled(Camera c) { OldCamera o = of(c); synchronized (o) { return o.on; } }
    static void setHasPreviewCallback(Camera c, boolean yes, boolean own) { OldCamera o = of(c); synchronized (o) { o.frames = o.wanted = yes; o.own = own; if (!own) o.room.clear(); } }
    static void _addCallbackBuffer(Camera c, byte[] b, int what) { OldCamera o = of(c); synchronized (o) { if (what == FRAME) o.room.add(b); } }
    static void setPreviewCallbackSurface(Camera c, Surface s) { if (s != null) throw new RuntimeException("setPreviewCallbackSurface failed"); }
    static void native_takePicture(Camera c, int what) { OldCamera o = of(c); synchronized (o) { if (!o.on) throw new RuntimeException("takePicture failed"); o.shoot = what; o.stir(); } }
    static void native_autoFocus(Camera c) { of(c).tell(FOCUS, 1, null); }
    static void native_cancelAutoFocus(Camera c) { of(c); }
    static void setDisplayOrientation(Camera c, int degrees) { OldCamera o = of(c); if (degrees < 0 || degrees > 270 || degrees % 90 != 0) throw new RuntimeException("set display orientation failed"); synchronized (o) { o.turn = degrees / 90; } }
    static boolean _enableShutterSound(Camera c, boolean yes) { return true; }
    static void enableFocusMoveCallback(Camera c, int yes) { }
    static void _startFaceDetection(Camera c, int type) { throw new IllegalArgumentException("invalid face detection type=" + type); }
    static void _stopFaceDetection(Camera c) { }
    static int getAudioRestriction(Camera c) { return 0; }
    static void setAudioRestriction(Camera c, int mode) { }
    static void lock(Camera c) { of(c); }
    static void unlock(Camera c) { of(c); }
    static void reconnect(Camera c) { of(c); }
    static void startSmoothZoom(Camera c, int to) { throw new IllegalArgumentException("invalid zoom value=" + to); }
    static void stopSmoothZoom(Camera c) { }
}
