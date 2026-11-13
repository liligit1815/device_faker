package io.github.liligit1815.devicefaker.runtime;
import android.database.MatrixCursor;
import android.opengl.GLES20;
import android.opengl.GLES30;
import java.lang.reflect.Constructor;
import java.lang.reflect.InvocationTargetException;
import java.lang.reflect.Method;

public final class RuntimeSelfTest {
    private static int checks;
    public static final class Target {
        public int value(int input) { return input + 7; }
        public static String text(String input) { return "original:" + input; }
        public String throwing() { throw new IllegalArgumentException("sentinel"); }
    }
    private static void equal(Object expected, Object actual) {
        if (!expected.equals(actual)) throw new AssertionError("check " + checks + " expected=" + expected + " actual=" + actual);
        checks++;
    }
    public static String run() throws Throwable {
        String googleDex = System.getenv("DF_GOOGLE_PROBE_DEX");
        if (googleDex != null) {
            equal("waiting_for_sdk", GoogleLocationViews.status());
            byte[] sdkBytes = java.nio.file.Files.readAllBytes(java.nio.file.Paths.get(googleDex));
            for (int i = 0; i < 3; i++) {
                ClassLoader sdk = i == 0
                    ? new dalvik.system.InMemoryDexClassLoader(java.nio.ByteBuffer.wrap(sdkBytes), ClassLoader.getSystemClassLoader())
                    : new dalvik.system.PathClassLoader(i == 1 ? googleDex : "", ClassLoader.getSystemClassLoader());
                if (i == 2) {
                    equal("ready=1, incomplete=1", GoogleLocationViews.status());
                    Method extend = Class.forName("dalvik.system.BaseDexClassLoader").getDeclaredMethod("addDexPath", String.class, boolean.class);
                    extend.setAccessible(true); extend.invoke(sdk, googleDex, false);
                }
                Class<?> google = Class.forName("io.github.liligit1815.devicefaker.googleprobe.GoogleLocationSelfTest", true, sdk);
                try { System.err.println(google.getMethod("run", boolean.class, boolean.class).invoke(null,
                    "full".equals(System.getenv("DF_LOCATION_PROBE_MODE")), i == 1)); }
                catch (InvocationTargetException failure) { throw failure.getCause(); }
                equal(i == 0 ? "ready=1, incomplete=0" : i == 1 ? "ready=1, incomplete=1" : "ready=2, incomplete=1", GoogleLocationViews.status());
            }
            // At most eight SDK identities are retained for this process lifetime.
            for (int i = 0; i < 5; i++) new dalvik.system.InMemoryDexClassLoader(java.nio.ByteBuffer.wrap(sdkBytes), ClassLoader.getSystemClassLoader());
            equal("ready=7, incomplete=1", GoogleLocationViews.status());
            int hooksBeforeLimit = HookBridge.count();
            new dalvik.system.InMemoryDexClassLoader(java.nio.ByteBuffer.wrap(sdkBytes), ClassLoader.getSystemClassLoader());
            equal(hooksBeforeLimit, HookBridge.count());
            equal("ready=7, incomplete=1, loader_capacity_reached", GoogleLocationViews.status());
        }
        Method value = Target.class.getDeclaredMethod("value", int.class);
        Target target = new Target();
        equal(true, HookBridge.install(value, call -> (Integer) call.original() * 2));
        equal(24, value.invoke(target, 5));
        equal(false, HookBridge.install(value, call -> 0));
        Method text = Target.class.getDeclaredMethod("text", String.class);
        equal(true, HookBridge.install(text, call -> call.original() + ":changed"));
        equal("original:中文🙂:changed", text.invoke(null, "中文🙂"));
        Method throwing = Target.class.getDeclaredMethod("throwing");
        equal(true, HookBridge.install(throwing, HookBridge.Invocation::original));
        try { throwing.invoke(target); throw new AssertionError("expected original exception"); }
        catch (InvocationTargetException e) { equal(IllegalArgumentException.class, e.getCause().getClass()); }
        equal(true, HookBridge.remove(value));
        equal(12, value.invoke(target, 5));
        equal(true, HookBridge.remove(text));
        equal(true, HookBridge.remove(throwing));
        System.err.println(AndroidIdSelfTest.run());
        String cpuMode = System.getenv("DF_CPU_PROBE_MODE");
        boolean countChanged = cpuMode == null || "full".equals(cpuMode) || "cores".equals(cpuMode);
        equal(countChanged ? 3 : Integer.parseInt(System.getProperty("df.probe.realCpuCores")), Runtime.getRuntime().availableProcessors());
        if (cpuMode != null) {
            String cpu = new String(java.nio.file.Files.readAllBytes(java.nio.file.Paths.get("/proc/cpuinfo")), java.nio.charset.StandardCharsets.UTF_8);
            if ("full".equals(cpuMode) || "names".equals(cpuMode)) {
                equal(true, cpu.contains("DF Test CPU 中文"));
                equal(true, cpu.contains("Hardware\t: DF Test SoC"));
            }
            if (countChanged) {
                equal(3L, cpu.lines().filter(line -> line.startsWith("processor")).count());
                String online = new String(java.nio.file.Files.readAllBytes(java.nio.file.Paths.get("/sys/devices/system/cpu/online")), java.nio.charset.StandardCharsets.UTF_8);
                equal("0-2\n", online);
                equal(3L, android.system.Os.sysconf(android.system.OsConstants._SC_NPROCESSORS_ONLN));
            }
        }
        System.err.println(TelephonySelfTest.run());
        Class<?> wifiType = Class.forName("android.net.wifi.WifiInfo");
        Constructor<?> wifiCtor = wifiType.getDeclaredConstructor();
        wifiCtor.setAccessible(true);
        Object wifi = wifiCtor.newInstance();
        String netMode = System.getenv("DF_NETWORK_PROBE_MODE");
        equal("none".equals(netMode) ? android.net.wifi.WifiManager.UNKNOWN_SSID : "\"测试网络\"", wifiType.getMethod("getSSID").invoke(wifi));
        equal("none".equals(netMode) || "ipv4".equals(netMode) ? "02:00:00:00:00:00" : "02:11:22:33:44:55", wifiType.getMethod("getMacAddress").invoke(wifi));
        equal("none".equals(netMode) || "mac".equals(netMode) ? 0 : 0x0502a8c0, wifiType.getMethod("getIpAddress").invoke(wifi));
        MatrixCursor raw = new MatrixCursor(new String[]{"name", "value"});
        raw.addRow(new Object[]{"android_id", "1"});
        raw.addRow(new Object[]{"other", "unchanged"});
        RuntimeBootstrap.GsfCursor cursor = new RuntimeBootstrap.GsfCursor(raw, "123456789");
        cursor.moveToFirst();
        equal("123456789", cursor.getString(1));
        equal(123456789L, cursor.getLong(1));
        cursor.moveToNext();
        equal("unchanged", cursor.getString(1));
        cursor.close();
        equal(true, raw.isClosed());
        System.err.println(GsfSelfTest.run());
        if (System.getenv("DF_SUBSCRIPTION_PROBE_MODE") != null) System.err.println(SubscriptionSelfTest.run());
        if (System.getenv("DF_GPU_PROBE_MODE") != null) {
            boolean preserve = "preserve".equals(System.getenv("DF_GPU_PROBE_MODE"));
            equal("DF Test Vendor", GLES20.glGetString(GLES20.GL_VENDOR));
            equal("DF Test Renderer", GLES20.glGetString(GLES20.GL_RENDERER));
            if (!preserve) {
                equal("OpenGL ES 3.0 DeviceFaker", GLES20.glGetString(GLES20.GL_VERSION));
                equal("OpenGL ES GLSL ES 3.00", GLES20.glGetString(GLES20.GL_SHADING_LANGUAGE_VERSION));
            }
            int[] count = new int[1];
            GLES30.glGetIntegerv(GLES30.GL_NUM_EXTENSIONS, count, 0);
            String extensionText = GLES20.glGetString(GLES20.GL_EXTENSIONS);
            int expectedCount = extensionText.isEmpty() ? 0 : extensionText.trim().split(" +").length;
            equal(expectedCount, count[0]);
            java.nio.IntBuffer ints = java.nio.IntBuffer.allocate(1);
            GLES30.glGetIntegerv(GLES30.GL_NUM_EXTENSIONS, ints);
            equal(expectedCount, ints.get(0));
            long[] wide = new long[1];
            GLES30.glGetInteger64v(GLES30.GL_NUM_EXTENSIONS, wide, 0);
            equal((long) expectedCount, wide[0]);
            float[] floating = new float[1];
            GLES20.glGetFloatv(GLES30.GL_NUM_EXTENSIONS, floating, 0);
            equal((float) expectedCount, floating[0]);
            boolean[] booleans = new boolean[1];
            GLES20.glGetBooleanv(GLES30.GL_NUM_EXTENSIONS, booleans, 0);
            equal(expectedCount != 0, booleans[0]);
            GLES30.glGetIntegerv(GLES30.GL_MAJOR_VERSION, count, 0);
            int major = count[0];
            GLES30.glGetIntegerv(GLES30.GL_MINOR_VERSION, count, 0);
            equal(true, GLES20.glGetString(GLES20.GL_VERSION).startsWith("OpenGL ES " + major + "." + count[0]));
            StringBuilder joined = new StringBuilder();
            for (int i = 0; i < expectedCount; i++) {
                if (i != 0) joined.append(' ');
                joined.append(GLES30.glGetStringi(GLES30.GL_EXTENSIONS, i));
            }
            equal(joined.toString(), preserve ? extensionText.trim().replaceAll(" +", " ") : extensionText);
            equal(GLES20.GL_NO_ERROR, GLES20.glGetError());
        }
        if (System.getenv("DF_LOCATION_PROBE_MODE") != null) System.err.println(LocationSelfTest.run(System.getenv("DF_LOCATION_PROBE_MODE")));
        if (netMode != null) System.err.println(NetworkSelfTest.run(netMode));
        if ("1".equals(System.getenv("DF_REFLECTION_PROBE_MODE"))) System.err.println(PlatformReflectionSelfTest.run());
        return "PASS " + checks + " standalone ART checks; active hooks=" + HookBridge.count();
    }
}
