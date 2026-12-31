package tinydroid;

import android.app.Activity;
import android.content.*;
import android.graphics.*;
import android.net.Uri;
import android.os.Bundle;
import android.view.*;
import android.widget.*;
import java.io.*;

import static tinydroid.Sys.tr;

/** The camera app, for apps that ask it for one photo (MediaStore.ACTION_IMAGE_CAPTURE). It shows what the camera of the computer sees, whole and not as in a mirror. */
public final class Shoot extends Activity implements TextureView.SurfaceTextureListener {
    private TextureView view; private ImageView still; private Button left, right; private Surface to; private Look eye; private byte[] pic; private int wide, high;

    private final class Look extends Cameras.Eye {
        private boolean shoot;
        Look() { super(Cameras.FRONT); }
        int[] wants() { return to == null || pic != null ? null : new int[] { Cameras.WIDE, Cameras.HIGH }; }
        boolean ready() { return true; }
        void lost() { runOnUiThread(Shoot.this::finish); }
        void seen(long at) {
            int[] s = Cameras.size();
            if (s[0] != wide || s[1] != high) runOnUiThread(() -> { wide = s[0]; high = s[1]; fit(); });
            Surface t; boolean now;
            synchronized (this) { t = to; now = shoot; shoot = false; }
            if (t != null) Cameras.put(t, at, s[0], s[1], 0, false, 0);
            if (now) { byte[] b = Cameras.jpeg(s[0], s[1], 0, false, 92); runOnUiThread(() -> taken(b)); }
        }
    }
    @Override protected void onCreate(Bundle b) {
        super.onCreate(b);
        setResult(RESULT_CANCELED);
        // (a TextureView shows nothing otherwise)
        getWindow().addFlags(WindowManager.LayoutParams.FLAG_HARDWARE_ACCELERATED);
        float d = getResources().getDisplayMetrics().density;
        LinearLayout root = new LinearLayout(this), foot = new LinearLayout(this);
        root.setOrientation(LinearLayout.VERTICAL); root.setBackgroundColor(0xff101010); root.setFitsSystemWindows(true);
        getWindow().setStatusBarColor(0xff101010);
        FrameLayout f = new FrameLayout(this);
        f.addView(view = new TextureView(this), new FrameLayout.LayoutParams(-1, -1, Gravity.CENTER));
        f.addView(still = new ImageView(this), new FrameLayout.LayoutParams(-1, -1));
        f.addOnLayoutChangeListener((v, l, t, r, o, ol, ot, or, oo) -> { if (r - l != or - ol || o - t != oo - ot) v.post(this::fit); });
        view.setSurfaceTextureListener(this);
        root.addView(f, new LinearLayout.LayoutParams(-1, 0, 1));
        foot.setPadding((int) (8 * d), (int) (8 * d), (int) (8 * d), (int) (8 * d));
        for (int k = 0; k < 2; k++) { Button x = new Button(this, null, android.R.attr.borderlessButtonStyle); x.setTextColor(0xff8ab4f8); foot.addView(x, new LinearLayout.LayoutParams(0, -2, 1)); if (k == 0) left = x; else right = x; }
        root.addView(foot, new LinearLayout.LayoutParams(-1, -2));
        setContentView(root);
        // an app that may use the camera has been asked about it; for any other one the light does not go on by itself
        if (Cameras.may()) look(); else say(tr("Cancel"), this::finish, tr("Turn on the camera"), this::look);
    }
    private void say(String a, Runnable x, String b, Runnable y) { left.setText(a); left.setOnClickListener(v -> x.run()); right.setText(b); right.setOnClickListener(v -> y.run()); }
    private void look() {
        pic = null; still.setImageDrawable(null);
        if (eye == null || eye.over()) { eye = new Look(); if (!Cameras.Eye.begin(eye)) { eye = null; Store.toast(tr("The camera can't be used. Another program may have it, or the computer does not allow it.")); finish(); return; } }
        eye.stir();
        say(tr("Cancel"), this::finish, tr("Take photo"), () -> { Look e = eye; if (e != null) synchronized (e) { e.shoot = true; } });
    }
    private void taken(byte[] b) {
        if (b == null || isFinishing()) return;
        pic = b;
        BitmapFactory.Options o = new BitmapFactory.Options(); o.inSampleSize = Math.max(1, wide / 1280);
        still.setImageBitmap(BitmapFactory.decodeByteArray(b, 0, b.length, o));
        say(tr("Take again"), this::look, tr("Done"), this::done);
    }
    /** As big as there is room for it, in its shape */
    private void fit() {
        View f = (View) view.getParent();
        if (wide == 0 || f.getWidth() == 0) return;
        float k = Math.min((float) f.getWidth() / wide, (float) f.getHeight() / high);
        view.setLayoutParams(new FrameLayout.LayoutParams(Math.max(1, Math.round(wide * k)), Math.max(1, Math.round(high * k)), Gravity.CENTER));
    }
    private void done() {
        Uri u = getIntent().getParcelableExtra(android.provider.MediaStore.EXTRA_OUTPUT);
        Intent back = new Intent();
        if (u != null) {
            try (OutputStream s = getContentResolver().openOutputStream(u, "wt")) { s.write(pic); }
            catch (IOException | RuntimeException e) { android.util.Log.w("tinydroid", "photo", e); Store.toast(tr("The picture can't be saved")); return; }
        } else {
            // without a place for the photo an app gets a small one
            BitmapFactory.Options o = new BitmapFactory.Options(); o.inSampleSize = Math.max(1, Integer.highestOneBit(Math.max(1, wide / 240)));
            back.setAction("inline-data").putExtra("data", BitmapFactory.decodeByteArray(pic, 0, pic.length, o));
        }
        setResult(RESULT_OK, back);
        finish();
    }
    @Override protected void onStop() { super.onStop(); if (eye != null) eye.end(); eye = null; }
    @Override protected void onRestart() { super.onRestart(); if (pic == null && Cameras.may()) look(); else if (pic == null) say(tr("Cancel"), this::finish, tr("Turn on the camera"), this::look); }
    private void surface(Surface s) { Look e = eye; to = s; if (e != null) e.stir(); }
    @Override public void onSurfaceTextureAvailable(SurfaceTexture t, int w, int h) { surface(new Surface(t)); }
    @Override public void onSurfaceTextureSizeChanged(SurfaceTexture t, int w, int h) { }
    @Override public boolean onSurfaceTextureDestroyed(SurfaceTexture t) { surface(null); return true; }
    @Override public void onSurfaceTextureUpdated(SurfaceTexture t) { }
}
