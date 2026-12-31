package tinydroid;

import android.graphics.ImageFormat;
import android.graphics.Rect;
import android.hardware.*;
import android.hardware.camera2.*;
import android.hardware.camera2.impl.*;
import android.hardware.camera2.params.*;
import android.hardware.camera2.utils.SubmitInfo;
import android.os.*;
import android.util.*;
import android.view.Surface;
import java.util.*;

import static tinydroid.Sys.tr;

/** The camera of the computer as the cameras of a phone. Apps look for one at the back (to scan something) and one at the front (to be seen), so a single one is both of them. This is the
 *  service that android.hardware.camera2 talks to; the first interface is in OldCamera. How pictures are turned and cut is in core/src/fw/camera.rs. */
abstract class Cameras extends ICameraService.Stub {
    /** How many cameras the computer has */
    static native int there();
    private static native boolean open(int camera, int w, int h);
    private static native void off();
    /** 1: there is a new picture, 0: not yet, -1: there will be none any more */
    private static native int look();
    /** Who shows what comes into it (0 an ImageReader, 1 a SurfaceTexture, 2 the screen, -1 nobody), width, height, format */
    static native int[] what(Surface s);
    /** Can it take one more picture? */
    static native boolean room(Surface s);
    /** `lies`: so many quarters clockwise and it stands upright. `turn`: whoever shows it turns it so far. */
    static native boolean put(Surface s, long at, int w, int h, int lies, boolean mirror, int turn);
    static native byte[] jpeg(int w, int h, int lies, boolean mirror, int quality);
    static native boolean file(Surface s, long at, byte[] jpeg);
    static native boolean bytes(byte[] to, int w, int h, int lies, boolean planar);
    /** {width, height} of what the camera gives */
    static native int[] size();

    static final int[][] SIZES = { { 1920, 1080 }, { 1440, 1080 }, { 1280, 960 }, { 1280, 720 }, { 960, 720 }, { 960, 540 }, { 800, 600 }, { 720, 480 }, { 640, 480 }, { 640, 360 }, { 352, 288 }, { 320, 240 }, { 176, 144 } };
    static final int FRONT = 1, WIDE = 1920, HIGH = 1080;
    static int count() { return there() > 0 ? 2 : 0; }
    /** The first camera is the one that looks at people: only a second one can be at the back of something. */
    private static int real(int id) { return id == FRONT || there() < 2 ? 0 : 1; }
    /** The sensor lies across in a phone, and along in a tablet: quarters of a turn */
    static int mounted(int id) { int[] d = Sys.display(); boolean tall = d[1] > d[0] == (d[4] % 2 == 0); return !tall ? 0 : id == FRONT ? 3 : 1; }
    /** A phone that is turned turns its camera with it, and that is what apps reckon with; the camera of a computer stays where it is. So its picture lies so many quarters from upright. */
    static int lies(int id) { int r = Sys.display()[4]; return (mounted(id) + (id == FRONT ? r : -r)) & 3; }
    static boolean may() { Pm p = Pm.get(); return p.app != null && p.perm("android.permission.CAMERA", p.app.packageName) == 0; }

    /** Somebody who looks through the camera, with the thread that hands the pictures over. There is one at a time, as there is one camera. */
    abstract static class Eye extends Thread {
        private static Eye now;
        final int id;
        private boolean on, shut; private int w, h;
        Eye(int id) { super("Camera"); this.id = id; }
        /** False: somebody else looks already. */
        static boolean begin(Eye e) { synchronized (Eye.class) { if (now != null) return false; now = e; } e.start(); return true; }
        /** Nobody may look any more. */
        static void shut() { Eye e; synchronized (Eye.class) { e = now; } if (e != null) { e.lost(); e.end(); } }
        /** Does anybody want pictures now, and how big? Null: no. Called with the lock of this object. */
        abstract int[] wants();
        abstract boolean ready();
        abstract void seen(long at);
        /** It is gone, or another program has it. */
        abstract void lost();
        void quiet() { }
        final synchronized void stir() { notifyAll(); }
        final void end() {
            synchronized (this) { if (shut) return; shut = true; notifyAll(); }
            // the light goes out before the app hears that the camera is closed, and the next one can begin at once
            synchronized (Eye.class) { if (now == this) { now = null; if (on) off(); on = false; } }
        }
        final synchronized boolean over() { return shut; }
        private boolean light(int[] s) {
            synchronized (Eye.class) {
                if (now != this) return false;
                if (on && w >= s[0] && h >= s[1]) return true;
                if (on) off();
                on = open(real(id), w = Math.max(s[0], 640), h = Math.max(s[1], 480));
                return on;
            }
        }
        @Override public void run() {
            long since = 0, idle = 0;
            boolean told = true;
            while (!over()) {
                int[] s;
                synchronized (this) { s = wants(); }
                long t = SystemClock.uptimeMillis();
                if (s == null) {
                    if (!told) { told = true; idle = t; quiet(); }
                    // between two looks it stays on for a moment: to begin takes longer than that
                    if (on && t - idle > 3000) synchronized (Eye.class) { if (now == this) off(); on = false; }
                    synchronized (this) { if (!shut && wants() == null) try { wait(on ? 500 : 0); } catch (InterruptedException e) { } }
                    since = 0;
                    continue;
                }
                told = false;
                if (since == 0) since = t;
                boolean lit = light(s);
                int k = !lit ? -1 : !ready() ? 0 : look();
                if (over()) return;
                if (k == 1) { since = SystemClock.uptimeMillis(); seen(System.nanoTime()); }
                // (Windows may take seconds to begin; an app that does not take its pictures is not the camera's fault)
                else if (k < 0 || t - since > 15000 && ready()) { Store.toast(tr("The camera can't be used. Another program may have it, or the computer does not allow it.")); lost(); end(); return; }
                else SystemClock.sleep(4);
            }
        }
        /** One picture into a surface, as this camera would give it at the back of a phone or in front. False: it had no room. */
        final boolean give(Surface s, long at, int[] to, int turned, int quality) {
            int w = Math.max(to[1], to[2]), h = Math.min(to[1], to[2]), lies = lies(id), m = mounted(id);
            boolean front = id == FRONT;
            if (h < 2) { w = 1280; h = 720; }
            if (to[0] == 0 && to[3] == ImageFormat.JPEG) {
                boolean up = turned / 90 % 2 != 0;
                byte[] b = jpeg(up ? to[2] : to[1], up ? to[1] : to[2], lies - turned / 90 & 3, false, quality);
                return b != null && file(s, at, b);
            }
            if (to[0] == 0) return put(s, at, to[1], to[2], lies, false, 0);
            while (w > 1920) { w /= 2; h /= 2; }
            // what people see of themselves is a mirror
            int real = front ? m - Sys.display()[4] & 3 : lies;
            if (to[0] == 1) return put(s, at, w, h, real, front, m);
            return put(s, at, real % 2 != 0 ? h : w, real % 2 != 0 ? w : h, 0, front, 0);
        }
    }

    // ---- the service ----
    public int getNumberOfCameras(int type) { return count(); }
    public CameraStatus[] addListener(ICameraServiceListener l) {
        CameraStatus[] a = new CameraStatus[count()];
        for (int i = 0; i < a.length; i++) { a[i] = new CameraStatus(); a[i].cameraId = String.valueOf(i); a[i].status = ICameraServiceListener.STATUS_PRESENT; a[i].unavailablePhysicalCameras = new String[0]; }
        return a;
    }
    public android.hardware.camera2.utils.ConcurrentCameraIdCombination[] getConcurrentCameraIds() { return new android.hardware.camera2.utils.ConcurrentCameraIdCombination[0]; }
    public boolean isConcurrentSessionConfigurationSupported(android.hardware.camera2.utils.CameraIdAndSessionConfiguration[] c) { return false; }
    public boolean supportsCameraApi(String id, int api) { return true; }
    public boolean isHiddenPhysicalCamera(String id) { return false; }
    public void setTorchMode(String id, boolean on, IBinder who) { throw new ServiceSpecificException(ERROR_ILLEGAL_ARGUMENT, "Camera " + id + " has no flash"); }
    private static int number(String id) { if ("0".equals(id) || "1".equals(id)) { int n = id.charAt(0) - '0'; if (n < count()) return n; } throw new ServiceSpecificException(ERROR_ILLEGAL_ARGUMENT, "Unknown camera ID " + id); }
    public CameraMetadataNative getCameraCharacteristics(String id) { return about(number(id)); }
    public ICameraDeviceUser connectDevice(ICameraDeviceCallbacks cb, String id, String pkg, String feature, int uid) {
        int n = number(id);
        if (!may()) throw new ServiceSpecificException(ERROR_PERMISSION_DENIED, "Caller \"" + pkg + "\" cannot open camera \"" + id + "\" without camera permission");
        Device d = Sys.implement(Device.class);
        d.begin(n, cb);
        if (!Eye.begin(d.eye)) throw new ServiceSpecificException(ERROR_MAX_CAMERAS_IN_USE, "The camera is in use");
        return d;
    }

    private static final int PRIVATE = 0x22, YUV = 0x23, BLOB = 0x21;
    static CameraMetadataNative about(int id) {
        CameraMetadataNative m = new CameraMetadataNative();
        ArrayList<StreamConfiguration> c = new ArrayList<>(); ArrayList<StreamConfigurationDuration> d = new ArrayList<>(), stall = new ArrayList<>();
        for (int f : new int[] { PRIVATE, YUV, BLOB }) for (int[] s : SIZES) { c.add(new StreamConfiguration(f, s[0], s[1], false)); d.add(new StreamConfigurationDuration(f, s[0], s[1], 33333333L)); stall.add(new StreamConfigurationDuration(f, s[0], s[1], f == BLOB ? 100000000L : 0)); }
        m.set(CameraCharacteristics.SCALER_AVAILABLE_STREAM_CONFIGURATIONS, c.toArray(new StreamConfiguration[0]));
        m.set(CameraCharacteristics.SCALER_AVAILABLE_MIN_FRAME_DURATIONS, d.toArray(new StreamConfigurationDuration[0]));
        m.set(CameraCharacteristics.SCALER_AVAILABLE_STALL_DURATIONS, stall.toArray(new StreamConfigurationDuration[0]));
        m.set(CameraCharacteristics.INFO_SUPPORTED_HARDWARE_LEVEL, CameraMetadata.INFO_SUPPORTED_HARDWARE_LEVEL_LIMITED);
        m.set(CameraCharacteristics.LENS_FACING, id == FRONT ? CameraMetadata.LENS_FACING_FRONT : CameraMetadata.LENS_FACING_BACK);
        m.set(CameraCharacteristics.SENSOR_ORIENTATION, mounted(id) * 90);
        m.set(CameraCharacteristics.FLASH_INFO_AVAILABLE, false);
        Rect all = new Rect(0, 0, WIDE, HIGH);
        m.set(CameraCharacteristics.SENSOR_INFO_ACTIVE_ARRAY_SIZE, all);
        m.set(CameraCharacteristics.SENSOR_INFO_PRE_CORRECTION_ACTIVE_ARRAY_SIZE, all);
        m.set(CameraCharacteristics.SENSOR_INFO_PIXEL_ARRAY_SIZE, new Size(WIDE, HIGH));
        m.set(CameraCharacteristics.SENSOR_INFO_PHYSICAL_SIZE, new SizeF(4.8f, 2.7f));
        m.set(CameraCharacteristics.SENSOR_INFO_TIMESTAMP_SOURCE, CameraMetadata.SENSOR_INFO_TIMESTAMP_SOURCE_UNKNOWN);
        m.set(CameraCharacteristics.LENS_INFO_AVAILABLE_FOCAL_LENGTHS, new float[] { 4f });
        m.set(CameraCharacteristics.LENS_INFO_AVAILABLE_APERTURES, new float[] { 2f });
        m.set(CameraCharacteristics.LENS_INFO_MINIMUM_FOCUS_DISTANCE, 0f);
        m.set(CameraCharacteristics.LENS_INFO_AVAILABLE_OPTICAL_STABILIZATION, new int[] { 0 });
        m.set(CameraCharacteristics.CONTROL_AVAILABLE_MODES, new int[] { CameraMetadata.CONTROL_MODE_AUTO });
        m.set(CameraCharacteristics.CONTROL_AE_AVAILABLE_MODES, new int[] { CameraMetadata.CONTROL_AE_MODE_ON });
        m.set(CameraCharacteristics.CONTROL_AE_AVAILABLE_ANTIBANDING_MODES, new int[] { CameraMetadata.CONTROL_AE_ANTIBANDING_MODE_AUTO });
        m.set(CameraCharacteristics.CONTROL_AE_AVAILABLE_TARGET_FPS_RANGES, new Range[] { new Range<>(15, 30), new Range<>(30, 30) });
        m.set(CameraCharacteristics.CONTROL_AE_COMPENSATION_RANGE, new Range<>(0, 0));
        m.set(CameraCharacteristics.CONTROL_AE_COMPENSATION_STEP, new Rational(1, 3));
        m.set(CameraCharacteristics.CONTROL_AE_LOCK_AVAILABLE, false);
        m.set(CameraCharacteristics.CONTROL_AWB_LOCK_AVAILABLE, false);
        m.set(CameraCharacteristics.CONTROL_AF_AVAILABLE_MODES, new int[] { CameraMetadata.CONTROL_AF_MODE_OFF });
        m.set(CameraCharacteristics.CONTROL_AWB_AVAILABLE_MODES, new int[] { CameraMetadata.CONTROL_AWB_MODE_AUTO });
        m.set(CameraCharacteristics.CONTROL_AVAILABLE_SCENE_MODES, new int[] { 0 });
        m.set(CameraCharacteristics.CONTROL_AVAILABLE_EFFECTS, new int[] { 0 });
        m.set(CameraCharacteristics.CONTROL_AVAILABLE_VIDEO_STABILIZATION_MODES, new int[] { 0 });
        m.set(CameraCharacteristics.CONTROL_MAX_REGIONS, new int[] { 0, 0, 0 });
        m.set(CameraCharacteristics.SCALER_AVAILABLE_MAX_DIGITAL_ZOOM, 1f);
        m.set(CameraCharacteristics.SCALER_CROPPING_TYPE, CameraMetadata.SCALER_CROPPING_TYPE_CENTER_ONLY);
        m.set(CameraCharacteristics.STATISTICS_INFO_AVAILABLE_FACE_DETECT_MODES, new int[] { 0 });
        m.set(CameraCharacteristics.STATISTICS_INFO_MAX_FACE_COUNT, 0);
        m.set(CameraCharacteristics.EDGE_AVAILABLE_EDGE_MODES, new int[] { 0 });
        m.set(CameraCharacteristics.NOISE_REDUCTION_AVAILABLE_NOISE_REDUCTION_MODES, new int[] { 0 });
        m.set(CameraCharacteristics.COLOR_CORRECTION_AVAILABLE_ABERRATION_MODES, new int[] { 0 });
        m.set(CameraCharacteristics.JPEG_AVAILABLE_THUMBNAIL_SIZES, new Size[] { new Size(0, 0) });
        m.set(CameraCharacteristics.REQUEST_AVAILABLE_CAPABILITIES, new int[] { CameraMetadata.REQUEST_AVAILABLE_CAPABILITIES_BACKWARD_COMPATIBLE });
        m.set(CameraCharacteristics.REQUEST_MAX_NUM_OUTPUT_STREAMS, new int[] { 0, 3, 1 });
        m.set(CameraCharacteristics.REQUEST_PIPELINE_MAX_DEPTH, (byte) 4);
        m.set(CameraCharacteristics.REQUEST_PARTIAL_RESULT_COUNT, 1);
        m.set(CameraCharacteristics.SYNC_MAX_LATENCY, CameraMetadata.SYNC_MAX_LATENCY_UNKNOWN);
        int[] ask = CameraData.tags(first(CameraDevice.TEMPLATE_PREVIEW));
        CameraMetadataNative r = first(CameraDevice.TEMPLATE_PREVIEW); answer(r, 0, 0, 0);
        m.set(CameraCharacteristics.REQUEST_AVAILABLE_REQUEST_KEYS, ask);
        m.set(CameraCharacteristics.REQUEST_AVAILABLE_RESULT_KEYS, CameraData.tags(r));
        m.set(CameraCharacteristics.REQUEST_AVAILABLE_SESSION_KEYS, new int[0]);
        m.set(CameraCharacteristics.REQUEST_AVAILABLE_CHARACTERISTICS_KEYS, CameraData.tags(m, "android.request.availableCharacteristicsKeys"));
        return m;
    }
    /** What a request says before an app has changed anything */
    static CameraMetadataNative first(int template) {
        CameraMetadataNative m = new CameraMetadataNative();
        m.set(CaptureRequest.CONTROL_CAPTURE_INTENT, template);
        m.set(CaptureRequest.CONTROL_MODE, CameraMetadata.CONTROL_MODE_AUTO);
        m.set(CaptureRequest.CONTROL_AE_MODE, CameraMetadata.CONTROL_AE_MODE_ON);
        m.set(CaptureRequest.CONTROL_AE_ANTIBANDING_MODE, CameraMetadata.CONTROL_AE_ANTIBANDING_MODE_AUTO);
        m.set(CaptureRequest.CONTROL_AE_EXPOSURE_COMPENSATION, 0);
        m.set(CaptureRequest.CONTROL_AE_LOCK, false);
        m.set(CaptureRequest.CONTROL_AE_PRECAPTURE_TRIGGER, 0);
        m.set(CaptureRequest.CONTROL_AE_TARGET_FPS_RANGE, new Range<>(15, 30));
        m.set(CaptureRequest.CONTROL_AF_MODE, CameraMetadata.CONTROL_AF_MODE_OFF);
        m.set(CaptureRequest.CONTROL_AF_TRIGGER, 0);
        m.set(CaptureRequest.CONTROL_AWB_MODE, CameraMetadata.CONTROL_AWB_MODE_AUTO);
        m.set(CaptureRequest.CONTROL_AWB_LOCK, false);
        m.set(CaptureRequest.CONTROL_EFFECT_MODE, 0);
        m.set(CaptureRequest.CONTROL_SCENE_MODE, 0);
        m.set(CaptureRequest.CONTROL_VIDEO_STABILIZATION_MODE, 0);
        m.set(CaptureRequest.FLASH_MODE, 0);
        m.set(CaptureRequest.JPEG_ORIENTATION, 0);
        m.set(CaptureRequest.JPEG_QUALITY, (byte) 92);
        m.set(CaptureRequest.JPEG_THUMBNAIL_SIZE, new Size(0, 0));
        m.set(CaptureRequest.LENS_FOCAL_LENGTH, 4f);
        m.set(CaptureRequest.LENS_FOCUS_DISTANCE, 0f);
        m.set(CaptureRequest.SCALER_CROP_REGION, new Rect(0, 0, WIDE, HIGH));
        m.set(CaptureRequest.STATISTICS_FACE_DETECT_MODE, 0);
        return m;
    }
    /** And what was true for the picture that came of it. The camera of a computer sees to brightness and sharpness by itself, so whoever asks for that hears that it is done. */
    static void answer(CameraMetadataNative m, long at, int af, int ae) {
        m.set(CaptureResult.SENSOR_TIMESTAMP, at);
        m.set(CaptureResult.CONTROL_AF_STATE, af);
        m.set(CaptureResult.CONTROL_AE_STATE, ae);
        m.set(CaptureResult.CONTROL_AWB_STATE, CameraMetadata.CONTROL_AWB_STATE_CONVERGED);
        m.set(CaptureResult.LENS_STATE, CameraMetadata.LENS_STATE_STATIONARY);
        m.set(CaptureResult.FLASH_STATE, CameraMetadata.FLASH_STATE_UNAVAILABLE);
        m.set(CaptureResult.REQUEST_PIPELINE_DEPTH, (byte) 1);
    }

    /** One picture that was asked for: the request, the number of the call that brought it, and its place in that */
    private static final class Shot { final CaptureRequest r; final int id, sub; Shot(CaptureRequest r, int id, int sub) { this.r = r; this.id = id; this.sub = sub; } }

    /** A camera that an app has opened */
    abstract static class Device extends ICameraDeviceUser.Stub {
        private static final long NONE = -1;
        private int id; private ICameraDeviceCallbacks cb; Eye eye;
        private final SparseArray<OutputConfiguration> streams = new SparseArray<>();
        // (with the lock of `eye`)
        private final ArrayDeque<Shot> queue = new ArrayDeque<>();
        private Shot[] again; private int calls, stream, af; private long number, last = NONE;

        void begin(int id, ICameraDeviceCallbacks cb) {
            this.id = id; this.cb = cb;
            eye = new Eye(id) {
                int[] wants() {
                    if (queue.isEmpty() && again == null) return null;
                    int w = 0, h = 0;
                    synchronized (streams) { for (int i = 0; i < streams.size(); i++) for (Surface s : streams.valueAt(i).getSurfaces()) { int[] k = what(s); w = Math.max(w, Math.max(k[1], k[2])); h = Math.max(h, Math.min(k[1], k[2])); } }
                    return new int[] { Math.min(w, WIDE), Math.min(h, HIGH) };
                }
                private Shot next() { synchronized (this) { if (queue.isEmpty() && again != null) { Collections.addAll(queue, again); last = number + again.length - 1; } return queue.peek(); } }
                boolean ready() { Shot s = next(); if (s == null) return false; for (Surface t : s.r.getTargets()) if (!room(t)) return false; return true; }
                void seen(long at) { Shot s; long n; synchronized (this) { s = queue.poll(); if (s == null) return; n = number++; } show(s, n, at); }
                void quiet() { try { cb.onDeviceIdle(); } catch (RemoteException e) { } }
                void lost() { try { cb.onDeviceError(ICameraDeviceCallbacks.ERROR_CAMERA_DEVICE, about(new Shot(null, -1, 0), -1)); } catch (RemoteException e) { } }
            };
        }
        private static CaptureResultExtras about(Shot s, long n) { return new CaptureResultExtras(s.id, s.sub, 0, 0, n, 1, -1, null, n - 1, NONE, NONE); }
        private void show(Shot s, long n, long at) {
            CameraMetadataNative m = s.r.getNativeCopy();
            CaptureResultExtras x = about(s, n);
            Integer f = m.get(CaptureRequest.CONTROL_AF_TRIGGER), p = m.get(CaptureRequest.CONTROL_AE_PRECAPTURE_TRIGGER), o = m.get(CaptureRequest.JPEG_ORIENTATION);
            Byte q = m.get(CaptureRequest.JPEG_QUALITY);
            if (f != null && f != 0) af = f == CameraMetadata.CONTROL_AF_TRIGGER_START ? CameraMetadata.CONTROL_AF_STATE_FOCUSED_LOCKED : 0;
            answer(m, at, af, p != null && p == CameraMetadata.CONTROL_AE_PRECAPTURE_TRIGGER_START ? CameraMetadata.CONTROL_AE_STATE_PRECAPTURE : CameraMetadata.CONTROL_AE_STATE_CONVERGED);
            try {
                cb.onCaptureStarted(x, at);
                for (Surface t : s.r.getTargets()) { int[] k = what(t); if (k[0] >= 0) eye.give(t, at, k, o == null ? 0 : o, q == null ? 92 : q); }
                cb.onResultReceived(m, x, new PhysicalCaptureResultInfo[0]);
            } catch (RemoteException e) { }
        }
        private void alive() { if (eye.over()) throw new ServiceSpecificException(ERROR_DISCONNECTED, "Camera " + id + " is closed"); }
        public SubmitInfo submitRequest(CaptureRequest r, boolean on) { return submitRequestList(new CaptureRequest[] { r }, on); }
        public SubmitInfo submitRequestList(CaptureRequest[] r, boolean on) {
            alive();
            for (CaptureRequest q : r) if (q.getTargets().isEmpty()) throw new ServiceSpecificException(ERROR_ILLEGAL_ARGUMENT, "Request must have at least one Surface");
            synchronized (eye) {
                int n = calls++;
                Shot[] s = new Shot[r.length];
                for (int i = 0; i < s.length; i++) s[i] = new Shot(r[i], n, i);
                long end;
                if (on) { again = s; end = last; last = NONE; } else { Collections.addAll(queue, s); end = number + queue.size() - 1; }
                eye.stir();
                return new SubmitInfo(n, end);
            }
        }
        public long cancelRequest(int n) { synchronized (eye) { if (again == null || again[0].id != n) throw new ServiceSpecificException(ERROR_ILLEGAL_ARGUMENT, "No repeating request " + n); again = null; long e = last; last = NONE; return e; } }
        public long flush() {
            ArrayList<Shot> gone; long n, e;
            synchronized (eye) { gone = new ArrayList<>(queue); queue.clear(); n = number; number += gone.size(); again = null; e = last; last = NONE; }
            for (Shot s : gone) try { cb.onDeviceError(ICameraDeviceCallbacks.ERROR_CAMERA_REQUEST, about(s, n++)); } catch (RemoteException x) { }
            return e;
        }
        public void beginConfigure() { alive(); }
        public int[] endConfigure(int mode, CameraMetadataNative session) { alive(); return new int[0]; }
        public int createStream(OutputConfiguration c) { alive(); synchronized (streams) { streams.put(stream, c); return stream++; } }
        public void deleteStream(int n) { synchronized (streams) { streams.remove(n); } }
        public void updateOutputConfiguration(int n, OutputConfiguration c) { synchronized (streams) { streams.put(n, c); } }
        public void finalizeOutputConfigurations(int n, OutputConfiguration c) { updateOutputConfiguration(n, c); }
        public boolean isSessionConfigurationSupported(SessionConfiguration c) { return c.getSessionType() != SessionConfiguration.SESSION_HIGH_SPEED && c.getInputConfiguration() == null; }
        public CameraMetadataNative createDefaultRequest(int template) { alive(); return first(template); }
        public CameraMetadataNative getCameraInfo() { return Cameras.about(id); }
        public void prepare(int n) { try { cb.onPrepared(n); } catch (RemoteException e) { } }
        public void prepare2(int max, int n) { prepare(n); }
        public void disconnect() { eye.end(); }
    }
}
