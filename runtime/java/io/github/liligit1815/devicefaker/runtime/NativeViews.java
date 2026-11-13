package io.github.liligit1815.devicefaker.runtime;

import java.nio.charset.StandardCharsets;
import org.json.JSONArray;
import org.json.JSONObject;

final class NativeViews {
    static int installNetwork(JSONObject p) throws Exception {
        return configureNetwork(p.isNull("wifi_mac") ? null : RuntimeBootstrap.parseMac(p.getString("wifi_mac")),
            p.isNull("local_ipv4") ? null : RuntimeBootstrap.parseIpv4(p.getString("local_ipv4")));
    }
    static final String[] CPU_KEYS = {"cpu_name", "cpu_hardware", "cpu_cores"};
    static boolean hasCpu(JSONObject p) {
        for (String key : CPU_KEYS) if (!p.isNull(key)) return true;
        return false;
    }
    static int installCpu(JSONObject p) throws Exception {
        return configureCpu(bytes(p, "cpu_name"), bytes(p, "cpu_hardware"), p.isNull("cpu_cores") ? -1 : p.getInt("cpu_cores"));
    }
    static final String[] GPU_KEYS = {"gpu_vendor", "gpu_renderer", "gpu_version", "gpu_extensions", "gpu_capability_mode"};
    static boolean hasGpu(JSONObject p) {
        for (String key : GPU_KEYS) if (!p.isNull(key)) return true;
        return false;
    }
    static int installGpu(JSONObject p) throws Exception {
        String value = p.optString("gpu_capability_mode", "preserve");
        if (p.isNull("gpu_capability_mode")) value = "preserve";
        int mode = "preserve".equals(value) ? 0 : "filter".equals(value) ? 1 : "experimental".equals(value) ? 2 : -1;
        String[] extensions = null;
        if (!p.isNull("gpu_extensions")) {
            JSONArray list = p.getJSONArray("gpu_extensions");
            extensions = new String[list.length()];
            for (int i = 0; i < extensions.length; i++) extensions[i] = list.getString(i);
        }
        return configureGpu(bytes(p, "gpu_vendor"), bytes(p, "gpu_renderer"), bytes(p, "gpu_version"), extensions, mode);
    }
    private static byte[] bytes(JSONObject p, String key) throws Exception {
        return p.isNull(key) ? null : p.getString(key).getBytes(StandardCharsets.UTF_8);
    }
    private static native int configureGpu(byte[] vendor, byte[] renderer, byte[] version, String[] extensions, int mode);
    private static native int configureCpu(byte[] name, byte[] hardware, int cores);
    private static native int configureNetwork(byte[] mac, byte[] ipv4);
}
