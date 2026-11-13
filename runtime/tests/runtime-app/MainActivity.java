package io.github.liligit1815.devicefaker.runtimeprobe;

import android.app.Activity;
import android.content.ContentResolver;
import android.content.pm.ApplicationInfo;
import android.os.Bundle;
import android.os.Process;
import android.provider.Settings;
import android.widget.TextView;
import java.io.File;
import java.nio.charset.StandardCharsets;
import java.nio.file.Files;
import java.util.Objects;
import org.json.JSONObject;

/** Explicitly self-loads product artifacts in an ordinary, non-debuggable app.
 * This test is intentionally separate from the Zygisk injection acceptance APK. */
public final class MainActivity extends Activity {
    private static final String PROFILE_ID = "1234567890abcdef";
    private static native int[] runNative(byte[] dex, String profile, int sdk, String log, boolean attached);
    private static native int cpuChecks(boolean enabled);
    private static native int cpuBackend();
    private TextView label;

    @Override public void onCreate(Bundle state) {
        super.onCreate(state);
        label = new TextView(this); label.setText("正在验证普通应用运行层…"); setContentView(label);
        String runId = getIntent().getStringExtra("run_id");
        String mode = getIntent().getStringExtra("mode");
        String profile = getIntent().getStringExtra("profile");
        new Thread(() -> execute(runId, mode, profile), "df-runtime-test").start();
    }
    private static String readFile(String path) throws Exception {
        return new String(Files.readAllBytes(new File(path).toPath()), StandardCharsets.UTF_8);
    }
    private static boolean hiddenAllowed() {
        try { ContentResolver.class.getDeclaredMethod("getUserId"); return true; }
        catch (Throwable denied) { return false; }
    }
    private static String nullResolverOutcome() {
        try { Settings.Secure.getString(null, Settings.Secure.ANDROID_ID); return "returned"; }
        catch (Throwable error) { return error.getClass().getName(); }
    }
    private String[] protectedPhoneOutcomes() {
        android.telephony.TelephonyManager phone = getSystemService(android.telephony.TelephonyManager.class);
        @SuppressWarnings("unchecked")
        java.util.function.Supplier<String>[] calls = new java.util.function.Supplier[]{
            () -> phone.getImei(), () -> phone.getMeid(), () -> phone.getDeviceId(),
            () -> phone.getSubscriberId(), () -> phone.getLine1Number(), () -> phone.getSimSerialNumber()};
        String[] outcomes = new String[calls.length];
        for (int i = 0; i < calls.length; i++) {
            try { String value = calls[i].get(); outcomes[i] = value == null ? "null" : value.isEmpty() ? "empty" : "value"; }
            catch (Throwable failure) { outcomes[i] = "exception:" + failure.getClass().getName(); }
        }
        return outcomes;
    }
    private byte[] asset(String name) throws Exception {
        try (java.io.InputStream stream = getAssets().open(name); java.io.ByteArrayOutputStream bytes = new java.io.ByteArrayOutputStream()) {
            byte[] chunk = new byte[16384]; int size;
            while ((size = stream.read(chunk)) != -1) bytes.write(chunk, 0, size);
            return bytes.toByteArray();
        }
    }
    private void execute(String runId, String mode, String profileKind) {
        JSONObject report = new JSONObject();
        try {
            report.put("contract_version", 1).put("run_id", runId).put("mode", mode).put("profile", profileKind);
            report.put("uid", Process.myUid()).put("pid", Process.myPid());
            report.put("selinux", readFile("/proc/self/attr/current").replace("\u0000", "").trim());
            report.put("debuggable", (getApplicationInfo().flags & ApplicationInfo.FLAG_DEBUGGABLE) != 0);
            report.put("hidden_lookup_allowed_before", hiddenAllowed());
            String mapsBefore = readFile("/proc/self/maps");
            report.put("lsposed_present", mapsBefore.contains("lspd") || mapsBefore.contains("lsposed"));
            report.put("runtime_present_before", mapsBefore.contains("libdf_runtime.so"));
            String nullBefore = nullResolverOutcome();
            String baseline = Settings.Secure.getString(getContentResolver(), Settings.Secure.ANDROID_ID);
            report.put("baseline_outcome", baseline == null ? "null" : baseline.isEmpty() ? "empty" : "value");
            report.put("baseline_matches_profile", PROFILE_ID.equals(baseline));
            String unrelated = Settings.Secure.getString(getContentResolver(), Settings.Secure.LOCATION_MODE);
            String[] phoneBefore = protectedPhoneOutcomes();
            int cpuCountBefore = Runtime.getRuntime().availableProcessors();
            byte[] dex = asset("runtime.dex");
            if (!"identity".equals(profileKind) && !"full".equals(profileKind)) throw new IllegalArgumentException("Unknown profile");
            String profile = "full".equals(profileKind) ? new String(asset("full-profile.json"), StandardCharsets.UTF_8)
                : "{\"android_id\":\"" + PROFILE_ID + "\"}";
            System.loadLibrary("df_runtime");
            System.loadLibrary("df_app_harness");
            if (!"direct".equals(mode) && !"attached".equals(mode)) throw new IllegalArgumentException("Unknown probe mode");
            long start = android.os.SystemClock.elapsedRealtime();
            int[] status = runNative(dex, profile, android.os.Build.VERSION.SDK_INT,
                new File(getFilesDir(), "runtime.log").getAbsolutePath(), "attached".equals(mode));
            report.put("prepare_and_install_ms", android.os.SystemClock.elapsedRealtime() - start);
            report.put("prepare_status", status[0]).put("install_status", status[1]);
            int nativeCpu = cpuChecks("full".equals(profileKind));
            report.put("native_cpu_checks", 12).put("native_cpu_mask", nativeCpu);
            report.put("native_cpu_backend", cpuBackend() == 1 ? "sealed_memfd" : cpuBackend() == 2 ? "private_unnamed_file" : "original");
            report.put("java_cpu_count_contract", Runtime.getRuntime().availableProcessors() == ("full".equals(profileKind) ? 3 : cpuCountBefore));
            String[] phoneAfter = protectedPhoneOutcomes();
            boolean phonePreserved = true; int restricted = 0;
            for (int i = 0; i < phoneBefore.length; i++) if (!"value".equals(phoneBefore[i])) {
                restricted++; phonePreserved &= phoneBefore[i].equals(phoneAfter[i]);
            }
            report.put("phone_restrictions_checked", restricted).put("phone_restrictions_preserved", phonePreserved);
            report.put("hidden_lookup_allowed_after", hiddenAllowed());
            String actual = Settings.Secure.getString(getContentResolver(), Settings.Secure.ANDROID_ID);
            boolean expected = baseline == null || baseline.isEmpty() ? Objects.equals(baseline, actual) : PROFILE_ID.equals(actual);
            report.put("android_id_contract", expected);
            report.put("null_resolver_preserved", nullBefore.equals(nullResolverOutcome()));
            report.put("unrelated_setting_preserved", Objects.equals(unrelated,
                Settings.Secure.getString(getContentResolver(), Settings.Secure.LOCATION_MODE)));
            String mapsAfter = readFile("/proc/self/maps");
            report.put("runtime_present_after", mapsAfter.contains("libdf_runtime.so"));
            report.put("lsposed_present_after", mapsAfter.contains("lspd") || mapsAfter.contains("lsposed"));
            java.util.concurrent.atomic.AtomicInteger reads = new java.util.concurrent.atomic.AtomicInteger();
            java.util.concurrent.atomic.AtomicInteger cpuReads = new java.util.concurrent.atomic.AtomicInteger();
            java.util.concurrent.atomic.AtomicReference<Throwable> concurrentFailure = new java.util.concurrent.atomic.AtomicReference<>();
            Thread[] workers = new Thread[4];
            for (int w = 0; w < workers.length; w++) {
                workers[w] = new Thread(() -> {
                    try {
                        for (int i = 0; i < 100; i++) {
                            String value = Settings.Secure.getString(getContentResolver(), Settings.Secure.ANDROID_ID);
                            if (!(baseline == null || baseline.isEmpty() ? Objects.equals(baseline, value) : PROFILE_ID.equals(value)))
                                throw new AssertionError("Android ID concurrent contract");
                            if (!nullBefore.equals(nullResolverOutcome())) throw new AssertionError("Null resolver contract");
                            if ("full".equals(profileKind)) {
                                String cpu = readFile("/proc/cpuinfo");
                                if (!cpu.contains("DF Test CPU") || !cpu.contains("DF Test SoC")
                                    || cpu.lines().filter(line -> line.startsWith("processor")).count() != 3
                                    || Runtime.getRuntime().availableProcessors() != 3) throw new AssertionError("CPU concurrent file/count contract");
                                cpuReads.incrementAndGet();
                            }
                            reads.incrementAndGet();
                        }
                    } catch (Throwable error) { concurrentFailure.compareAndSet(null, error); }
                }, "df-app-id-" + w);
                workers[w].start();
            }
            for (Thread worker : workers) worker.join();
            report.put("concurrent_cycles", reads.get());
            report.put("cpu_file_concurrent_cycles", cpuReads.get());
            report.put("concurrent_failure_type", concurrentFailure.get() == null ? JSONObject.NULL : concurrentFailure.get().getClass().getName());
            report.put("passed", status[0] == 0 && status[1] == 0 && expected
                && nativeCpu == 4095 && report.getBoolean("java_cpu_count_contract") && phonePreserved && restricted > 0
                && report.getBoolean("null_resolver_preserved") && report.getBoolean("unrelated_setting_preserved")
                && reads.get() == 400 && concurrentFailure.get() == null
                && cpuReads.get() == ("full".equals(profileKind) ? 400 : 0)
                && !report.getBoolean("hidden_lookup_allowed_before") && !report.getBoolean("hidden_lookup_allowed_after"));
        } catch (Throwable failure) {
            try { report.put("fatal_type", failure.getClass().getName()); report.put("passed", false); } catch (Exception ignored) { }
        }
        try {
            File temporary = new File(getFilesDir(), "report.tmp");
            Files.write(temporary.toPath(), report.toString(2).getBytes(StandardCharsets.UTF_8));
            Files.move(temporary.toPath(), new File(getFilesDir(), "report.json").toPath(), java.nio.file.StandardCopyOption.REPLACE_EXISTING);
            boolean passed = report.optBoolean("passed");
            runOnUiThread(() -> label.setText(passed ? "运行层检查通过，结果已保存。" : "运行层检查发现未通过项，结果已保存。"));
        } catch (Throwable failure) { runOnUiThread(() -> label.setText("无法保存测试结果。")); }
    }
}
