package tes.kamera;

import android.app.Activity;
import android.content.Intent;
import android.content.pm.PackageManager;
import android.graphics.*;
import android.hardware.Camera;
import android.hardware.camera2.*;
import android.hardware.camera2.params.StreamConfigurationMap;
import android.media.*;
import android.os.*;
import android.provider.MediaStore;
import android.util.*;
import android.view.*;
import android.widget.*;
import java.util.*;
import java.util.concurrent.*;

/** What apps do with a camera, with the drawing that TINYDROID_CAMERA=test shows (host/src/camera.rs): light at the top left, red on the left, blue on the right. */
public class Main extends Activity {
    static final String T = "Suite";
    TextureView view; SurfaceView screen; Handler h;
    void ok(String what, boolean yes, Object more) { Log.i(T, what + ": " + (yes ? "ok" : "FAILED " + more)); }
    interface Test { void run() throws Exception; }
    void run(String what, Test t) { try { t.run(); } catch (Throwable e) { Log.e(T, what + ": FAILED " + e, e); } }

    @Override protected void onCreate(Bundle b) {
        super.onCreate(b);
        LinearLayout l = new LinearLayout(this); l.setOrientation(LinearLayout.VERTICAL);
        l.addView(view = new TextureView(this), new LinearLayout.LayoutParams(-1, 0, 1)); l.addView(screen = new SurfaceView(this), new LinearLayout.LayoutParams(-1, 0, 1));
        screen.getHolder().setFixedSize(1280, 720);
        setContentView(l);
        HandlerThread t = new HandlerThread("tes"); t.start(); h = new Handler(t.getLooper());
        if (getIntent().getStringExtra("mode") != null || SystemProperty("debug.tes").equals("denied")) { new Thread(this::denied).start(); return; }
        if (SystemProperty("debug.tes").equals("page")) { photo(); return; }
        String[] want = { "android.permission.CAMERA", "android.permission.RECORD_AUDIO" };
        if (checkSelfPermission(want[0]) != 0 || checkSelfPermission(want[1]) != 0) requestPermissions(want, 1); else begin();
    }
    static String SystemProperty(String k) { try { return (String) Class.forName("android.os.SystemProperties").getMethod("get", String.class).invoke(null, k); } catch (ReflectiveOperationException e) { return ""; } }
    @Override public void onRequestPermissionsResult(int r, String[] p, int[] g) { ok("permission", g.length == 2 && g[0] == 0 && g[1] == 0, Arrays.toString(g)); begin(); }
    void begin() { new Thread(() -> { SystemClock.sleep(300); run("about", this::about); run("camera2 back", () -> two("0")); run("camera2 front", () -> two("1")); run("old back", () -> old(0)); run("old front", () -> old(1)); run("one at a time", this::twice); run("microphone", this::mic); run("photo", this::photo); }).start(); }
    void denied() {
        CameraManager m = getSystemService(CameraManager.class);
        try { m.openCamera("0", new CameraDevice.StateCallback() { public void onOpened(CameraDevice d) { ok("denied", false, "opened"); } public void onDisconnected(CameraDevice d) { } public void onError(CameraDevice d, int e) { } }, h); ok("denied", false, "no exception"); }
        catch (SecurityException e) { ok("denied", true, ""); } catch (Exception e) { ok("denied", false, e); }
        try { Camera.open(0).release(); ok("denied old", false, "opened"); } catch (RuntimeException e) { ok("denied old", true, ""); }
        AudioRecord r = new AudioRecord(MediaRecorder.AudioSource.MIC, 16000, AudioFormat.CHANNEL_IN_MONO, AudioFormat.ENCODING_PCM_16BIT, 4096);
        ok("denied mic", r.getState() == AudioRecord.STATE_UNINITIALIZED, r.getState());
        Log.i(T, "done");
    }

    void about() throws Exception {
        PackageManager p = getPackageManager();
        ok("features", p.hasSystemFeature("android.hardware.camera") && p.hasSystemFeature("android.hardware.camera.any") && p.hasSystemFeature("android.hardware.camera.front") && !p.hasSystemFeature("android.hardware.camera.flash"), "");
        CameraManager m = getSystemService(CameraManager.class);
        ok("list", Arrays.equals(m.getCameraIdList(), new String[] { "0", "1" }), Arrays.toString(m.getCameraIdList()));
        for (String id : m.getCameraIdList()) {
            CameraCharacteristics c = m.getCameraCharacteristics(id);
            StreamConfigurationMap s = c.get(CameraCharacteristics.SCALER_STREAM_CONFIGURATION_MAP);
            ok("facing " + id, c.get(CameraCharacteristics.LENS_FACING) == ("0".equals(id) ? 1 : 0), "");
            ok("sizes " + id, Arrays.asList(s.getOutputSizes(SurfaceTexture.class)).contains(new Size(1280, 720)) && Arrays.asList(s.getOutputSizes(ImageFormat.JPEG)).contains(new Size(1920, 1080)) && s.getOutputSizes(ImageFormat.YUV_420_888).length > 5 && s.getOutputMinFrameDuration(SurfaceHolder.class, new Size(640, 480)) == 33333333L, Arrays.toString(s.getOutputSizes(SurfaceTexture.class)));
            ok("ranges " + id, c.get(CameraCharacteristics.CONTROL_AE_AVAILABLE_TARGET_FPS_RANGES)[0].equals(new Range<>(15, 30)) && c.get(CameraCharacteristics.SENSOR_INFO_ACTIVE_ARRAY_SIZE).equals(new Rect(0, 0, 1920, 1080)) && c.get(CameraCharacteristics.SENSOR_INFO_PHYSICAL_SIZE).getWidth() > 4 && !c.get(CameraCharacteristics.FLASH_INFO_AVAILABLE) && c.get(CameraCharacteristics.CONTROL_MAX_REGIONS_AF) == 0, "");
            ok("keys " + id, c.getKeys().contains(CameraCharacteristics.LENS_FACING) && c.getAvailableCaptureRequestKeys().contains(CaptureRequest.JPEG_ORIENTATION) && c.getAvailableCaptureResultKeys().contains(CaptureResult.SENSOR_TIMESTAMP), c.getKeys().size());
        }
        try { m.getCameraCharacteristics("7"); ok("no such camera", false, ""); } catch (IllegalArgumentException e) { ok("no such camera", true, ""); }
    }
    int turn() { return getWindowManager().getDefaultDisplay().getRotation(); }
    /** The place of the light in an upright picture: is it at the top on the left? `at`: brightness at a place, both from 0 to 1. {top left, top right, bottom left, bottom right} beside the code */
    interface At { int at(float x, float y); }
    static String where(At a) { int[] v = { a.at(.4f, .1f), a.at(.6f, .1f), a.at(.4f, .9f), a.at(.6f, .9f) }; StringBuilder s = new StringBuilder(); for (int x : v) s.append(x > 170 ? 'L' : '.'); return s.toString(); }
    /** The same, for a picture that has to be turned clockwise by so many degrees */
    static At turned(At a, int deg) { return deg == 0 ? a : deg == 90 ? (x, y) -> a.at(y, 1 - x) : deg == 180 ? (x, y) -> a.at(1 - x, 1 - y) : (x, y) -> a.at(1 - y, x); }
    static At of(Bitmap b) { return (x, y) -> Color.green(b.getPixel((int) (x * b.getWidth()), (int) (y * b.getHeight()))); }
    /** Red on the left, or on the right? */
    static String side(Bitmap b) { int l = b.getPixel(b.getWidth() / 4, b.getHeight() * 9 / 10), r = b.getPixel(b.getWidth() * 3 / 4, b.getHeight() * 9 / 10); return Color.red(l) > Color.blue(l) + 40 && Color.blue(r) > Color.red(r) + 40 ? "red left" : Color.blue(l) > Color.red(l) + 40 && Color.red(r) > Color.blue(r) + 40 ? "red right" : Integer.toHexString(l) + " " + Integer.toHexString(r); }

    void two(String id) throws Exception {
        boolean front = "1".equals(id);
        CameraManager m = getSystemService(CameraManager.class);
        CameraCharacteristics c = m.getCameraCharacteristics(id);
        int so = c.get(CameraCharacteristics.SENSOR_ORIENTATION), up = (so + (front ? turn() : -turn()) * 90 + 360) % 360;
        BlockingQueue<Object> q = new LinkedBlockingQueue<>();
        m.openCamera(id, new CameraDevice.StateCallback() { public void onOpened(CameraDevice d) { q.add(d); } public void onDisconnected(CameraDevice d) { q.add("gone"); } public void onError(CameraDevice d, int e) { q.add("error " + e); } public void onClosed(CameraDevice d) { q.add("closed"); } }, h);
        CameraDevice d = (CameraDevice) q.poll(5, TimeUnit.SECONDS);
        ImageReader yuv = ImageReader.newInstance(1280, 720, ImageFormat.YUV_420_888, 2), jpg = ImageReader.newInstance(1920, 1080, ImageFormat.JPEG, 1);
        SurfaceTexture st = view.getSurfaceTexture(); st.setDefaultBufferSize(1280, 720);
        Surface see = new Surface(st), other = screen.getHolder().getSurface();
        BlockingQueue<String> got = new LinkedBlockingQueue<>();
        yuv.setOnImageAvailableListener(r -> { try (Image i = r.acquireLatestImage()) { if (i == null) return; Image.Plane[] p = i.getPlanes(); java.nio.ByteBuffer y = p[0].getBuffer(); int rs = p[0].getRowStride(); At a = (px, py) -> y.get((int) (py * 720) * rs + (int) (px * 1280)) & 255; got.offer(i.getWidth() + "x" + i.getHeight() + " " + where(turned(a, up))); } }, h);
        BlockingQueue<Object> photo = new LinkedBlockingQueue<>();
        jpg.setOnImageAvailableListener(r -> { try (Image i = r.acquireNextImage()) { java.nio.ByteBuffer y = i.getPlanes()[0].getBuffer(); byte[] b = new byte[y.remaining()]; y.get(b); photo.add(b); } }, h);
        d.createCaptureSession(Arrays.asList(see, other, yuv.getSurface(), jpg.getSurface()), new CameraCaptureSession.StateCallback() { public void onConfigured(CameraCaptureSession s) { q.add(s); } public void onConfigureFailed(CameraCaptureSession s) { q.add("failed"); } }, h);
        CameraCaptureSession s = (CameraCaptureSession) q.poll(5, TimeUnit.SECONDS);
        CaptureRequest.Builder r = d.createCaptureRequest(CameraDevice.TEMPLATE_PREVIEW);
        r.addTarget(see); r.addTarget(other); r.addTarget(yuv.getSurface());
        r.set(CaptureRequest.CONTROL_AF_MODE, CaptureRequest.CONTROL_AF_MODE_CONTINUOUS_PICTURE);
        int[] n = { 0 }; long[] at = { 0, 0 }; TotalCaptureResult[] last = { null };
        CountDownLatch many = new CountDownLatch(30);
        s.setRepeatingRequest(r.build(), new CameraCaptureSession.CaptureCallback() { public void onCaptureCompleted(CameraCaptureSession x, CaptureRequest y, TotalCaptureResult z) { n[0]++; if (at[0] == 0) at[0] = SystemClock.uptimeMillis(); at[1] = SystemClock.uptimeMillis(); last[0] = z; many.countDown(); } }, h);
        ok("frames " + id, many.await(8, TimeUnit.SECONDS), n[0]);
        ok("speed " + id, (n[0] - 1) * 1000f / Math.max(1, at[1] - at[0]) > 20, (n[0] - 1) * 1000f / Math.max(1, at[1] - at[0]) + " a second");
        ok("result " + id, last[0].get(CaptureResult.SENSOR_TIMESTAMP) > 0 && last[0].get(CaptureResult.CONTROL_AE_STATE) == 2 && last[0].get(CaptureResult.CONTROL_AF_MODE) == 4 && last[0].getFrameNumber() >= 29, last[0].getFrameNumber());
        String f = null; for (String x; (x = got.poll(1, TimeUnit.SECONDS)) != null;) { f = x; if (got.isEmpty()) break; }
        ok("yuv upright " + id, "1280x720 L...".equals(f), f);
        SystemClock.sleep(200);
        Bitmap[] b = { null }; CountDownLatch have = new CountDownLatch(1); runOnUiThread(() -> { b[0] = view.getBitmap(); have.countDown(); }); have.await();
        // what people see of themselves is a mirror
        ok("preview " + id, where(of(b[0])).equals(front ? ".L.." : "L...") && side(b[0]).equals(front ? "red right" : "red left"), where(of(b[0])) + " " + side(b[0]));
        Bitmap scr = Bitmap.createBitmap(screen.getWidth(), screen.getHeight(), Bitmap.Config.ARGB_8888); BlockingQueue<Integer> pc = new LinkedBlockingQueue<>();
        PixelCopy.request(screen, scr, pc::add, h); Integer res = pc.poll(3, TimeUnit.SECONDS);
        ok("screen " + id, res != null && res == 0 && where(of(scr)).equals(front ? ".L.." : "L..."), res + " " + where(of(scr)) + " " + side(scr));
        // a photo, turned as apps are told to
        CaptureRequest.Builder p = d.createCaptureRequest(CameraDevice.TEMPLATE_STILL_CAPTURE); p.addTarget(jpg.getSurface()); p.set(CaptureRequest.JPEG_ORIENTATION, up); p.setTag("photo");
        BlockingQueue<Object> done = new LinkedBlockingQueue<>();
        s.capture(p.build(), new CameraCaptureSession.CaptureCallback() { public void onCaptureCompleted(CameraCaptureSession x, CaptureRequest y, TotalCaptureResult z) { done.add(y.getTag()); } public void onCaptureFailed(CameraCaptureSession x, CaptureRequest y, CaptureFailure z) { done.add("failed"); } }, h);
        byte[] file = (byte[]) photo.poll(5, TimeUnit.SECONDS);
        ok("captured " + id, "photo".equals(done.poll(3, TimeUnit.SECONDS)), "");
        jpeg("jpeg " + id, file, up % 180 == 0 ? 1920 : 1080, up % 180 == 0 ? 1080 : 1920);
        s.stopRepeating(); SystemClock.sleep(200); int k = n[0]; SystemClock.sleep(300);
        ok("stops " + id, n[0] == k, n[0] - k);
        d.close();
        ok("closed " + id, "closed".equals(q.poll(3, TimeUnit.SECONDS)), "");
        yuv.close(); jpg.close(); see.release();
    }
    void jpeg(String what, byte[] file, int w, int h) {
        Bitmap b = file == null ? null : BitmapFactory.decodeByteArray(file, 0, file.length);
        ok(what, b != null && b.getWidth() == w && b.getHeight() == h && where(of(b)).equals("L...") && side(b).equals("red left"), b == null ? "nothing" : b.getWidth() + "x" + b.getHeight() + " " + where(of(b)) + " " + side(b));
    }
    void old(int id) throws Exception {
        boolean front = id == 1;
        Camera.CameraInfo i = new Camera.CameraInfo(); Camera.getCameraInfo(id, i);
        int up = (i.orientation + (front ? turn() : -turn()) * 90 + 360) % 360, show = front ? (360 - up) % 360 : up;
        Camera[] c = { null }; CountDownLatch l = new CountDownLatch(1);
        h.post(() -> { try { c[0] = Camera.open(id); } catch (RuntimeException e) { Log.e(T, "open", e); } l.countDown(); }); l.await();
        ok("old open " + id, c[0] != null && Camera.getNumberOfCameras() == 2 && i.facing == id, "");
        Camera.Parameters p = c[0].getParameters();
        ok("old sizes " + id, p.getSupportedPreviewSizes().size() > 5 && p.getSupportedPreviewFpsRange().get(1)[1] == 30000 && p.getSupportedFocusModes().contains("fixed") && p.getSupportedFlashModes() == null, "");
        p.setPreviewSize(640, 480); p.setPictureSize(1280, 720); p.setRotation(up);
        c[0].setParameters(p); c[0].setDisplayOrientation(show);
        SurfaceTexture st = view.getSurfaceTexture(); c[0].setPreviewTexture(st);
        CountDownLatch many = new CountDownLatch(20); String[] f = { null };
        c[0].setPreviewCallbackWithBuffer((b, x) -> { At a = (px, py) -> b[(int) (py * 480) * 640 + (int) (px * 640)] & 255; f[0] = b.length + " " + where(turned(a, up)); many.countDown(); x.addCallbackBuffer(b); });
        for (int k = 0; k < 2; k++) c[0].addCallbackBuffer(new byte[640 * 480 * 3 / 2]);
        c[0].startPreview();
        ok("old frames " + id, many.await(6, TimeUnit.SECONDS), many.getCount());
        ok("old bytes " + id, "460800 L...".equals(f[0]), f[0]);
        Bitmap[] b = { null }; CountDownLatch have = new CountDownLatch(1); runOnUiThread(() -> { b[0] = view.getBitmap(); have.countDown(); }); have.await();
        ok("old preview " + id, where(of(b[0])).equals(front ? ".L.." : "L..."), where(of(b[0])) + " " + side(b[0]));
        BlockingQueue<Object> q = new LinkedBlockingQueue<>();
        c[0].autoFocus((yes, x) -> q.add(yes)); ok("old focus " + id, Boolean.TRUE.equals(q.poll(2, TimeUnit.SECONDS)), "");
        c[0].takePicture(() -> q.add("shutter"), null, (d, x) -> q.add(d));
        ok("old shutter " + id, "shutter".equals(q.poll(3, TimeUnit.SECONDS)), "");
        jpeg("old photo " + id, (byte[]) q.poll(3, TimeUnit.SECONDS), up % 180 == 0 ? 1280 : 720, up % 180 == 0 ? 720 : 1280);
        c[0].release();
    }
    void twice() throws Exception {
        Camera a = Camera.open(0);
        try { Camera.open(1).release(); ok("one at a time", false, "both"); } catch (RuntimeException e) { ok("one at a time", true, ""); }
        a.release(); a = Camera.open(1); a.release(); ok("again", true, "");
    }
    /** A tone of 440 Hz (TINYDROID_MIC=test), as apps for calls record it */
    void mic() throws Exception {
        ok("mic feature", getPackageManager().hasSystemFeature("android.hardware.microphone"), "");
        for (int rate : new int[] { 16000, 44100, 48000 }) {
            int min = AudioRecord.getMinBufferSize(rate, AudioFormat.CHANNEL_IN_MONO, AudioFormat.ENCODING_PCM_16BIT);
            AudioRecord r = new AudioRecord(MediaRecorder.AudioSource.VOICE_COMMUNICATION, rate, AudioFormat.CHANNEL_IN_MONO, AudioFormat.ENCODING_PCM_16BIT, min * 2);
            ok("mic made " + rate, r.getState() == AudioRecord.STATE_INITIALIZED && r.getSampleRate() == rate && r.getAudioSessionId() != 0, r.getState());
            r.startRecording();
            short[] b = new short[rate / 100]; int up = 0, max = 0, n = 0; short last = 0; long t = SystemClock.uptimeMillis();
            for (int k = 0; k < 100; k++) { int g = r.read(b, 0, b.length); n += g; for (int i = 0; i < g; i++) { if (last < 0 && b[i] >= 0) up++; last = b[i]; max = Math.max(max, last); } }
            t = SystemClock.uptimeMillis() - t;
            ok("mic tone " + rate, n == rate / 100 * 100 && Math.abs(up - 440) < 5 && max > 9000 && t > 900 && t < 1300, n + " samples, " + up + " Hz, up to " + max + ", " + t + " ms");
            java.nio.ByteBuffer d = java.nio.ByteBuffer.allocateDirect(640); int g = r.read(d, 640); ok("mic direct " + rate, g == 640, g);
            r.stop(); r.release();
        }
    }
    void photo() { Intent i = new Intent(MediaStore.ACTION_IMAGE_CAPTURE); ok("photo page", i.resolveActivity(getPackageManager()) != null, ""); runOnUiThread(() -> startActivityForResult(i, 5)); Log.i(T, "waiting for a photo"); }
    @Override protected void onActivityResult(int r, int c, Intent d) {
        Bitmap b = c == RESULT_OK && d != null ? (Bitmap) d.getParcelableExtra("data") : null;
        ok("photo", b != null && b.getWidth() > b.getHeight() && where(of(b)).equals("L...") && side(b).equals("red left"), c + " " + (b == null ? "" : b.getWidth() + "x" + b.getHeight() + " " + where(of(b)) + " " + side(b)));
        Log.i(T, "done");
    }
}
