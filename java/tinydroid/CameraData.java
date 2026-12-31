package tinydroid;

import android.hardware.camera2.*;
import android.hardware.camera2.impl.CameraMetadataNative;
import android.hardware.camera2.params.*;
import android.os.Parcel;
import java.lang.reflect.*;
import java.util.*;

/** What Android writes about a camera and its pictures: values under names (CameraMetadataNative). In a phone a library of the system keeps them as bytes under numbers, which a list of
 *  that library gives to the names. Here a name gets its number when it is first used, and what kind of number its bytes are comes from the type that the key has in Java. The framework
 *  asks for the kind and then writes and reads the bytes by itself, so nobody else has to know them. */
final class CameraData {
    private CameraData() { }
    private static final HashMap<Long, TreeMap<Integer, byte[]>> all = new HashMap<>();
    private static long last;
    private static final ArrayList<String> names = new ArrayList<>();
    private static final HashMap<String, Integer> tags = new HashMap<>();
    private static HashMap<String, Integer> kinds;
    private static final int BYTE = 0, INT = 1, FLOAT = 2, LONG = 3, DOUBLE = 4, RATIONAL = 5;

    private static synchronized TreeMap<Integer, byte[]> of(long p) { TreeMap<Integer, byte[]> m = all.get(p); if (m == null) throw new IllegalStateException("Metadata object was already closed"); return m; }

    static synchronized long nativeAllocate() { all.put(++last, new TreeMap<>()); return last; }
    static synchronized long nativeAllocateCopy(long p) { TreeMap<Integer, byte[]> m = of(p); all.put(++last, new TreeMap<>(m)); return last; }
    static synchronized void nativeClose(long p) { all.remove(p); }
    static void nativeDump(long p) { }
    static ArrayList nativeGetAllVendorKeys(long p, Class c) { return null; }
    static int nativeGetEntryCount(long p) { return of(p).size(); }
    static boolean nativeIsEmpty(long p) { return of(p).isEmpty(); }
    static int nativeSetupGlobalVendorTagDescriptor() { return 0; }
    static synchronized void nativeSwap(long a, long b) { TreeMap<Integer, byte[]> x = of(a), y = of(b); all.put(a, y); all.put(b, x); }
    static synchronized byte[] nativeReadValues(int tag, long p) { byte[] b = of(p).get(tag); return b == null ? null : b.clone(); }
    static synchronized void nativeWriteValues(int tag, byte[] b, long p) { if (b == null) of(p).remove(tag); else of(p).put(tag, b.clone()); }
    static synchronized void nativeWriteToParcel(Parcel o, long p) { TreeMap<Integer, byte[]> m = of(p); o.writeInt(m.size()); for (Map.Entry<Integer, byte[]> e : m.entrySet()) { o.writeString(names.get(e.getKey())); o.writeByteArray(e.getValue()); } }
    static synchronized void nativeReadFromParcel(Parcel i, long p) { TreeMap<Integer, byte[]> m = of(p); m.clear(); for (int n = i.readInt(); n > 0; n--) { int t = tag(i.readString()); m.put(t, i.createByteArray()); } }

    static synchronized int tag(String name) { Integer t = tags.get(name); if (t == null) { tags.put(name, t = names.size()); names.add(name); } return t; }
    static int nativeGetTagFromKey(String name, long vendor) { return tag(name); }
    static int nativeGetTagFromKeyLocal(long p, String name) { return tag(name); }
    static int nativeGetTypeFromTag(int tag, long vendor) { return nativeGetTypeFromTagLocal(0, tag); }
    static synchronized int nativeGetTypeFromTagLocal(long p, int tag) {
        if (tag < 0 || tag >= names.size()) throw new IllegalArgumentException("Tag (" + tag + ") did not exist");
        if (kinds == null) {
            kinds = new HashMap<>();
            for (Class<?> c : new Class<?>[] { CameraCharacteristics.class, CaptureRequest.class, CaptureResult.class }) for (Field f : c.getDeclaredFields()) {
                if (!Modifier.isStatic(f.getModifiers()) || !f.getType().getSimpleName().equals("Key")) continue;
                CameraMetadataNative.Key<?> k = key(f);
                if (k != null) kinds.put(k.getName(), kind(k.getTypeReference().getType()));
            }
        }
        Integer k = kinds.get(names.get(tag));
        if (k == null) throw new IllegalArgumentException("Could not find a type for " + names.get(tag));
        return k;
    }
    private static CameraMetadataNative.Key<?> key(Field f) {
        try {
            f.setAccessible(true);
            Object k = f.get(null);
            return k instanceof CameraCharacteristics.Key ? ((CameraCharacteristics.Key<?>) k).getNativeKey() : k instanceof CaptureRequest.Key ? ((CaptureRequest.Key<?>) k).getNativeKey() : k instanceof CaptureResult.Key ? ((CaptureResult.Key<?>) k).getNativeKey() : null;
        } catch (IllegalAccessException e) { return null; }
    }
    private static int kind(Type t) {
        if (t instanceof GenericArrayType) return kind(((GenericArrayType) t).getGenericComponentType());
        if (t instanceof ParameterizedType) { Type raw = ((ParameterizedType) t).getRawType(); return kind(raw == android.util.Range.class || raw == android.util.Pair.class ? ((ParameterizedType) t).getActualTypeArguments()[0] : raw); }
        if (!(t instanceof Class)) return INT;
        Class<?> c = (Class<?>) t;
        if (c.isArray()) return kind(c.getComponentType());
        if (c == boolean.class || c == Boolean.class || c == byte.class || c == Byte.class || c == String.class) return BYTE;
        if (c == float.class || c == Float.class || c == android.util.SizeF.class || c == RggbChannelVector.class || c == LensShadingMap.class) return FLOAT;
        if (c == long.class || c == Long.class || c == StreamConfigurationDuration.class) return LONG;
        if (c == double.class || c == Double.class) return DOUBLE;
        if (c == android.util.Rational.class || c == ColorSpaceTransform.class) return RATIONAL;
        return INT;
    }
    /** The numbers of everything that is in there, and of these besides */
    static synchronized int[] tags(CameraMetadataNative m, String... more) {
        TreeSet<Integer> s = new TreeSet<>(of(m.getMetadataPtr()).keySet());
        for (String n : more) s.add(tag(n));
        int[] o = new int[s.size()]; int i = 0; for (int t : s) o[i++] = t;
        return o;
    }
}
