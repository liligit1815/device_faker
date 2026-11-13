package io.github.liligit1815.devicefaker.appprobe;

import android.app.Activity;
import android.app.Service;
import android.content.Context;
import android.content.Intent;
import android.content.ComponentName;
import android.content.ServiceConnection;
import android.net.wifi.WifiInfo;
import android.opengl.EGL14;
import android.opengl.EGLConfig;
import android.opengl.EGLContext;
import android.opengl.EGLDisplay;
import android.opengl.EGLSurface;
import android.opengl.GLES20;
import android.opengl.GLES30;
import android.os.Build;
import android.os.Bundle;
import android.os.IBinder;
import android.os.Binder;
import android.os.Process;
import android.provider.Settings;
import android.telephony.TelephonyManager;
import android.widget.ScrollView;
import android.widget.TextView;
import java.io.File;
import java.net.Inet4Address;
import java.net.InetAddress;
import java.net.NetworkInterface;
import java.nio.ByteBuffer;
import java.nio.charset.StandardCharsets;
import java.nio.file.Files;
import java.util.Collections;
import org.json.JSONArray;
import org.json.JSONObject;

/** Ordinary APK: never loads the product DEX/library or installs any hooks itself. */
public final class MainActivity extends Activity {
    private boolean bound;
    private final ServiceConnection connection = new ServiceConnection() {
        @Override public void onServiceConnected(ComponentName name, IBinder binder) { }
        @Override public void onServiceDisconnected(ComponentName name) { }
    };
    @Override public void onCreate(Bundle state) {
        super.onCreate(state);
        setTurnScreenOn(true);
        getWindow().addFlags(android.view.WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON);
        TextView text = new TextView(this);
        text.setText("正在检查主进程和工作进程。结果只写入本应用，不采集真实标识。\n");
        text.setTextSize(14); text.setPadding(24, 24, 24, 24);
        ScrollView scroll = new ScrollView(this); scroll.addView(text); setContentView(scroll);
        boolean services = getIntent().getBooleanExtra("services", false);
        new Thread(() -> {
            String result = inspect(this, "main", services);
            runOnUiThread(() -> text.setText(result));
        }, "df-probe-main").start();
        // Binding supports a screen-off launch; starting a background service
        // would violate Android's lifecycle rules before the activity resumes.
        bound = bindService(new Intent(this, WorkerService.class).putExtra("services", services), connection, Context.BIND_AUTO_CREATE);
    }
    @Override public void onDestroy() { if (bound) unbindService(connection); super.onDestroy(); }

    public static final class WorkerService extends Service {
        @Override public IBinder onBind(Intent intent) {
            new Thread(() -> inspect(this, "worker", intent.getBooleanExtra("services", false)), "df-probe-worker").start();
            return new Binder();
        }
    }

    interface Query { boolean test() throws Exception; }
    interface ValueQuery { Object read() throws Exception; }
    static final class Checks {
        final JSONArray entries = new JSONArray();
        int passed, failed;
        void telephony(String name, Object expected, ValueQuery query, int... unavailableStates) {
            JSONObject entry = new JSONObject();
            try {
                entry.put("name", name); entry.put("telephony", true);
                String outcome;
                try {
                    Object value = query.read();
                    if (value == null) outcome = "null";
                    else if ("".equals(value)) outcome = "empty";
                    else {
                        outcome = java.util.Objects.equals(expected, value) ? "matched" : "available_other";
                        if (value instanceof Integer) for (int state : unavailableStates) {
                            if (((Integer) value) == state) outcome = "sentinel_" + state;
                        }
                    }
                } catch (SecurityException denied) { outcome = "denied"; }
                boolean ok = !outcome.equals("available_other");
                entry.put("outcome", outcome); entry.put("pass", ok);
                if (ok) passed++; else failed++;
            } catch (Throwable error) {
                failed++;
                try { entry.put("pass", false); entry.put("error_type", error.getClass().getName()); }
                catch (Exception ignored) { }
            }
            entries.put(entry);
        }
        void check(String name, Query query) {
            JSONObject entry = new JSONObject();
            try {
                entry.put("name", name);
                boolean ok = query.test(); entry.put("pass", ok);
                if (ok) passed++; else failed++;
            } catch (Throwable error) {
                failed++;
                try { entry.put("pass", false); entry.put("error_type", error.getClass().getName()); }
                catch (Exception ignored) { }
            }
            entries.put(entry);
        }
    }

    static String read(String path) throws Exception {
        return new String(Files.readAllBytes(new File(path).toPath()), StandardCharsets.UTF_8);
    }
    static String inspect(Context context, String process, boolean services) {
        Checks checks = new Checks();
        JSONObject result = new JSONObject();
        android.os.PowerManager.WakeLock wake = null;
        try {
            wake = context.getSystemService(android.os.PowerManager.class).newWakeLock(android.os.PowerManager.PARTIAL_WAKE_LOCK, "DeviceFaker:Acceptance");
            wake.acquire(30_000);
            result.put("process", process); result.put("pid", Process.myPid()); result.put("uid", Process.myUid());
            result.put("contract_version", 2);
            result.put("debuggable", (context.getApplicationInfo().flags & android.content.pm.ApplicationInfo.FLAG_DEBUGGABLE) != 0);
            boolean hiddenAllowed;
            try { android.content.ContentResolver.class.getDeclaredMethod("getUserId"); hiddenAllowed = true; }
            catch (Throwable denied) { hiddenAllowed = false; }
            result.put("hidden_lookup_allowed", hiddenAllowed);
            result.put("api", Build.VERSION.SDK_INT);
            result.put("selinux", read("/proc/self/attr/current").replace("\0", "").trim());
            String maps = read("/proc/self/maps");
            result.put("lsposed_resident", maps.toLowerCase().contains("lspd") || maps.toLowerCase().contains("lsposed"));
            checks.check("ordinary application UID", () -> Process.myUid() % 100000 >= 10000);
            checks.check("runtime injected without app loading it", () -> maps.contains("libdf_runtime.so"));
            checks.check("Build model", () -> "DF KSU Probe".equals(Build.MODEL));
            checks.check("Android ID", () -> "1234567890abcdef".equals(Settings.Secure.getString(context.getContentResolver(), Settings.Secure.ANDROID_ID)));
            TelephonyManager telephony = context.getSystemService(TelephonyManager.class);
            checks.telephony("IMEI", "123456789012345", () -> telephony.getImei());
            checks.telephony("MEID", "1234567890ABCD", () -> telephony.getMeid());
            checks.telephony("Device ID derived from GSM", "123456789012345", () -> telephony.getDeviceId());
            checks.telephony("IMSI", "460001234567890", () -> telephony.getSubscriberId());
            checks.telephony("phone number", "+8613800000000", () -> telephony.getLine1Number());
            checks.telephony("cellular network type", 20, () -> telephony.getDataNetworkType(), 0);
            checks.telephony("IMEI slot 0", "123456789012345", () -> telephony.getImei(0));
            checks.telephony("MEID slot 0", "1234567890ABCD", () -> telephony.getMeid(0));
            checks.telephony("Device ID slot 0", "123456789012345", () -> telephony.getDeviceId(0));
            checks.telephony("phone type", TelephonyManager.PHONE_TYPE_GSM, () -> telephony.getPhoneType(), 0);
            checks.telephony("SIM loaded normalized to ready", TelephonyManager.SIM_STATE_READY, () -> telephony.getSimState(), 0,1,8,9);
            checks.telephony("SIM logical slot 0 state", TelephonyManager.SIM_STATE_READY, () -> telephony.getSimState(0), 0,1,8,9);
            checks.telephony("SIM serial", "00123456789012345678", () -> telephony.getSimSerialNumber());
            checks.telephony("SIM operator", "00101", () -> telephony.getSimOperator());
            checks.telephony("SIM operator name", "DF Synthetic SIM", () -> telephony.getSimOperatorName());
            checks.telephony("SIM country", "us", () -> telephony.getSimCountryIso());
            checks.telephony("network operator", "00102", () -> telephony.getNetworkOperator());
            checks.telephony("network operator name", "DF Synthetic Network", () -> telephony.getNetworkOperatorName());
            checks.telephony("network country", "gb", () -> telephony.getNetworkCountryIso());
            checks.telephony("voice network type", 20, () -> telephony.getVoiceNetworkType(), 0);
            WifiInfo wifi = new WifiInfo.Builder().setSsid("original".getBytes(StandardCharsets.UTF_8)).setBssid("06:01:02:03:04:05").build();
            checks.check("Wi-Fi SSID", () -> "\"测试网络\"".equals(wifi.getSSID()));
            checks.check("Wi-Fi BSSID", () -> "02:66:77:88:99:aa".equals(wifi.getBSSID()));
            checks.check("Wi-Fi MAC", () -> "02:11:22:33:44:55".equals(wifi.getMacAddress()));
            checks.check("Wi-Fi IPv4", () -> wifi.getIpAddress() == 0x0502a8c0);
            checks.check("Wi-Fi description", () -> wifi.toString().contains("测试网络") && wifi.toString().contains("02:66:77:88:99:aa"));
            checks.check("Java CPU count", () -> Runtime.getRuntime().availableProcessors() == 3);
            checks.check("CPU file name", () -> read("/proc/cpuinfo").contains("DF Test CPU 中文"));
            checks.check("CPU file hardware", () -> read("/proc/cpuinfo").contains("DF Test SoC"));
            checks.check("CPU sysfs count", () -> "0-2".equals(read("/sys/devices/system/cpu/online").trim()));
            checks.check("Wi-Fi interface IPv4", () -> {
                int matched = 0;
                for (NetworkInterface item : Collections.list(NetworkInterface.getNetworkInterfaces())) {
                    if (!item.getName().matches("wlan[0-9]+")) continue;
                    for (InetAddress address : Collections.list(item.getInetAddresses())) {
                        if (address instanceof Inet4Address) {
                            matched++;
                            if (!"192.168.2.5".equals(address.getHostAddress())) return false;
                        }
                    }
                }
                return matched > 0;
            });
            gpu(checks);
            result.put("passed", checks.passed); result.put("failed", checks.failed); result.put("checks", checks.entries);
            Files.write(new File(context.getFilesDir(), "core-report-" + process + ".json").toPath(), result.toString().getBytes(StandardCharsets.UTF_8));
            if (services) {
                result.put("system_location", ServiceChecks.location(context, process));
                result.put("service_wifi", ServiceChecks.wifi(context));
                result.put("subscriptions", ServiceChecks.subscriptions(context));
                result.put("gsf", ServiceChecks.gsf(context));
            }
            result.put("passed", checks.passed); result.put("failed", checks.failed); result.put("checks", checks.entries);
        } catch (Throwable error) {
            try { result.put("fatal_type", error.getClass().getName()); } catch (Exception ignored) { }
        } finally {
            if (wake != null && wake.isHeld()) wake.release();
        }
        try {
            String text = result.toString(2);
            Files.write(new File(context.getFilesDir(), "report-" + process + ".json").toPath(), text.getBytes(StandardCharsets.UTF_8));
            return text;
        } catch (Throwable error) { return "Report error: " + error.getClass().getName(); }
    }

    static void gpu(Checks checks) {
        EGLDisplay display = EGL14.eglGetDisplay(EGL14.EGL_DEFAULT_DISPLAY);
        EGLContext context = EGL14.EGL_NO_CONTEXT;
        EGLSurface surface = EGL14.EGL_NO_SURFACE;
        try {
            int[] version = new int[2];
            if (!EGL14.eglInitialize(display, version, 0, version, 1)) throw new IllegalStateException();
            EGLConfig[] configs = new EGLConfig[1]; int[] count = new int[1];
            int[] wanted = {EGL14.EGL_SURFACE_TYPE, EGL14.EGL_PBUFFER_BIT, EGL14.EGL_RENDERABLE_TYPE, 0x40,
                EGL14.EGL_RED_SIZE, 8, EGL14.EGL_GREEN_SIZE, 8, EGL14.EGL_BLUE_SIZE, 8, EGL14.EGL_ALPHA_SIZE, 8, EGL14.EGL_NONE};
            if (!EGL14.eglChooseConfig(display, wanted, 0, configs, 0, 1, count, 0) || count[0] == 0) throw new IllegalStateException();
            context = EGL14.eglCreateContext(display, configs[0], EGL14.EGL_NO_CONTEXT, new int[]{EGL14.EGL_CONTEXT_CLIENT_VERSION, 3, EGL14.EGL_NONE}, 0);
            surface = EGL14.eglCreatePbufferSurface(display, configs[0], new int[]{EGL14.EGL_WIDTH, 2, EGL14.EGL_HEIGHT, 2, EGL14.EGL_NONE}, 0);
            if (!EGL14.eglMakeCurrent(display, surface, surface, context)) throw new IllegalStateException();
            checks.check("GPU vendor", () -> "DF Test Vendor".equals(GLES20.glGetString(GLES20.GL_VENDOR)));
            checks.check("GPU renderer", () -> "DF Test Renderer".equals(GLES20.glGetString(GLES20.GL_RENDERER)));
            checks.check("GPU version", () -> "OpenGL ES 3.0 DeviceFaker".equals(GLES20.glGetString(GLES20.GL_VERSION)));
            checks.check("GPU filtered extension views", () -> {
                String extensions = GLES20.glGetString(GLES20.GL_EXTENSIONS);
                int[] n = new int[1]; GLES30.glGetIntegerv(GLES30.GL_NUM_EXTENSIONS, n, 0);
                if (extensions == null || extensions.contains("GL_DF_TEST_nonexistent")) return false;
                String[] words = extensions.isEmpty() ? new String[0] : extensions.split(" ");
                if (words.length != n[0]) return false;
                for (int i = 0; i < n[0]; i++) if (!words[i].equals(GLES30.glGetStringi(GLES20.GL_EXTENSIONS, i))) return false;
                return true;
            });
            checks.check("GPU real drawing", () -> {
                GLES20.glClearColor(0.25f, 0.5f, 0.75f, 1); GLES20.glClear(GLES20.GL_COLOR_BUFFER_BIT);
                ByteBuffer pixels = ByteBuffer.allocateDirect(4);
                GLES20.glReadPixels(0, 0, 1, 1, GLES20.GL_RGBA, GLES20.GL_UNSIGNED_BYTE, pixels);
                return GLES20.glGetError() == GLES20.GL_NO_ERROR && Math.abs((pixels.get(0) & 255) - 64) <= 1
                    && Math.abs((pixels.get(1) & 255) - 128) <= 1 && Math.abs((pixels.get(2) & 255) - 191) <= 1;
            });
        } catch (Throwable error) { checks.check("GPU context initialization", () -> false); }
        finally {
            EGL14.eglMakeCurrent(display, EGL14.EGL_NO_SURFACE, EGL14.EGL_NO_SURFACE, EGL14.EGL_NO_CONTEXT);
            if (surface != EGL14.EGL_NO_SURFACE) EGL14.eglDestroySurface(display, surface);
            if (context != EGL14.EGL_NO_CONTEXT) EGL14.eglDestroyContext(display, context);
            EGL14.eglTerminate(display);
        }
    }
}
