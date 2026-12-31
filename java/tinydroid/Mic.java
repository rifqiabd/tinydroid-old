package tinydroid;

import android.media.*;

/** Who may listen: the rest of AudioRecord is in core/src/fw/mic.rs. */
final class Mic {
    private Mic() { }
    /** Does the computer have a microphone? */
    static native boolean there();
    /** Nobody may listen any more: every recording stops. */
    static native void hush();
    private static native int make(AudioRecord r, int rate, int channels, int format, int bytes);
    static boolean may() { Pm p = Pm.get(); return p.app != null && p.perm("android.permission.RECORD_AUDIO", p.app.packageName) == 0; }
    private static int sessions = 0x8001;

    static int native_setup(AudioRecord r, Object ref, Object attributes, int[] rate, int mask, int indexes, int format, int bytes, int[] session, String pkg, long nothing) {
        // (AUDIORECORD_ERROR_SETUP_NATIVEINITFAILED: what an app hears that may not, or if there is nothing to record with)
        if (!may() || !there()) return -20;
        if (rate[0] <= 0) rate[0] = 48000;
        if (session[0] == 0) session[0] = sessions += 8;
        return make(r, rate[0], Math.max(1, Integer.bitCount(indexes != 0 ? indexes : mask)), format, bytes);
    }
}
