package io.github.liligit1815.devicefaker.runtime;

import android.database.Cursor;
import android.database.CursorWrapper;
import android.database.CharArrayBuffer;
import android.net.Uri;
import org.json.JSONObject;
import java.lang.reflect.Method;
import java.util.ArrayList;
import java.util.Collections;
import java.util.HashSet;
import java.util.Iterator;
import java.util.Set;

/** Runs in the selected app after specialization; profile values never leave this process. */
public final class RuntimeBootstrap {
    private static boolean installed;
    private static final Set<String> consumed = new HashSet<>();
    private static final Set<String> incomplete = new HashSet<>();
    private static int failures;

    public static synchronized String install(String json, int realSdk) throws Exception {
        if (installed) throw new IllegalStateException("Profile already installed in this process");
        JSONObject p = new JSONObject(json);
        installed = true;
        if (NativeViews.hasGpu(p)) {
            int status = NativeViews.installGpu(p);
            if (status == 0) Collections.addAll(consumed, NativeViews.GPU_KEYS);
            else failures++;
        }
        String telephony = "android.telephony.TelephonyManager";
        TelephonyProfiles phoneProfiles = new TelephonyProfiles(p);
        telephony(phoneProfiles, telephony, String.class, new String[][] {
            {"imei", "getImei"}, {"meid", "getMeid"},
            {"imsi", "getSubscriberId"}, {"phone_number", "getLine1Number"},
            {"sim_serial", "getSimSerialNumber"}, {"sim_operator", "getSimOperator"},
            {"sim_operator_name", "getSimOperatorName"}, {"sim_country_iso", "getSimCountryIso"},
            {"network_operator", "getNetworkOperator"}, {"network_operator_name", "getNetworkOperatorName"},
            {"network_country_iso", "getNetworkCountryIso"},
        });
        telephony(phoneProfiles, telephony, int.class, new String[][] {
            {"network_type", "getNetworkType"}, {"network_type", "getDataNetworkType"},
            {"network_type", "getVoiceNetworkType"},
            {"phone_type", "getPhoneType"},
        });
        if (phoneProfiles.has("sim_state")) {
            if (TelephonyViews.installSim(phoneProfiles)) consumed.add("sim_state");
            else { failures++; incomplete.add("sim_state"); }
        }
        if (phoneProfiles.has("device_id") || phoneProfiles.has("imei") || phoneProfiles.has("meid")) {
            int derived = hook(telephony, "getDeviceId", String.class,
                invocation -> TelephonyViews.deviceId(invocation, phoneProfiles));
            if (derived == 0) {
                for (String key : new String[]{"imei", "meid", "device_id"}) { consumed.remove(key); incomplete.add(key); }
            } else consumed.add("device_id");
        }
        if (phoneProfiles.has("phone_number") && realSdk >= 33) {
            telephony(phoneProfiles, "android.telephony.SubscriptionManager", String.class, new String[][]{{"phone_number", "getPhoneNumber"}});
        }
        if (!SubscriptionViews.install(phoneProfiles)) {
            failures++;
            for (String key : SubscriptionViews.KEYS) { consumed.remove(key); incomplete.add(key); }
        }
        if (phoneProfiles.mappingAvailable() && (!phoneProfiles.hasSlots() || incomplete.isEmpty())) consumed.add("sim_slots");
        if (!phoneProfiles.mappingAvailable()) failures++;
        if (!p.isNull("android_id")) {
            if (AndroidIdViews.install(p.getString("android_id"))) consumed.add("android_id");
            else failures++;
        }
        if (WifiViews.hasProfile(p)) {
            boolean wifiInstalled = WifiViews.install(p);
            boolean nativeInstalled = true;
            if (!p.isNull("wifi_mac") || !p.isNull("local_ipv4")) nativeInstalled = NativeViews.installNetwork(p) == 0;
            if (wifiInstalled) {
                consumed.add("wifi_ssid"); consumed.add("wifi_bssid");
                if (nativeInstalled) { consumed.add("wifi_mac"); consumed.add("local_ipv4"); }
            }
            if (!wifiInstalled || !nativeInstalled) failures++;
        }
        if (!NetworkViews.installInterfaces(p)) { failures++; consumed.remove("wifi_mac"); consumed.remove("local_ipv4"); }
        if (!NetworkViews.installLinkProperties(p)) { failures++; consumed.remove("local_ipv4"); }
        if (!NetworkViews.installNetworkInfo(p)) { failures++; consumed.remove("network_type"); consumed.remove("wifi_ssid"); }
        if (NativeViews.hasCpu(p)) {
            int status = NativeViews.installCpu(p);
            if (status == 0) {
                if (!p.isNull("cpu_cores")) replace(p, "cpu_cores", "java.lang.Runtime", "availableProcessors", int.class, p.getInt("cpu_cores"));
                consumed.add("cpu_name");
                consumed.add("cpu_hardware");
            } else failures++;
        }
        if (!p.isNull("latitude") || !p.isNull("longitude")) {
            if (LocationViews.install(p)) Collections.addAll(consumed, LocationViews.KEYS);
            else failures++;
            if (!GoogleLocationViews.install(p)) failures++;
        }
        if (!p.isNull("gsf_id")) {
            final String gsf = p.getString("gsf_id");
            int queries = hook("android.content.ContentResolver", "query", Cursor.class, invocation -> {
                Object original = invocation.original();
                if (!(original instanceof Cursor) || invocation.args.length == 0 || !(invocation.args[0] instanceof Uri)) return original;
                Uri uri = (Uri) invocation.args[0];
                if (!"com.google.android.gsf.gservices".equals(uri.getAuthority())) return original;
                // Preserve the provider's rows/columns, cancellation, close behavior,
                // permission failures and absence. Never fabricate a Google database.
                return original instanceof GsfCursor ? original : new GsfCursor((Cursor) original, gsf);
            });
            if (queries > 0) consumed.add("gsf_id");
        }
        ArrayList<String> pending = new ArrayList<>();
        for (Iterator<String> keys = p.keys(); keys.hasNext();) {
            String key = keys.next();
            if (!p.isNull(key) && !consumed.contains(key)) pending.add(key);
        }
        Collections.sort(pending);
        return "hooks=" + HookBridge.count() + "; failures=" + failures + "; pending=" + pending
            + "; google_location=" + (!p.isNull("latitude") || !p.isNull("longitude")
                ? GoogleLocationViews.status() : "not_requested");
    }

    private static void telephony(TelephonyProfiles profiles, String owner, Class<?> type, String[][] entries) {
        for (String[] entry : entries) if (profiles.has(entry[0])) {
            String key = entry[0], method = entry[1];
            if (hook(owner, method, type, invocation -> TelephonyViews.replace(invocation, profiles, key, method)) == 0) incomplete.add(key);
            if (incomplete.contains(key)) consumed.remove(key); else consumed.add(key);
        }
    }
    private static void replace(JSONObject p, String key, String owner, String method, Class<?> type, Object value) {
        if (hook(owner, method, type, invocation -> value) == 0) incomplete.add(key);
        if (incomplete.contains(key)) consumed.remove(key);
        else consumed.add(key);
    }
    private static int hook(String owner, String name, Class<?> type, HookBridge.Handler handler) {
        int found = 0;
        int before = failures;
        try {
            Class<?> clazz = Class.forName(owner, false, ClassLoader.getSystemClassLoader());
            for (Method method : PlatformReflection.methods(clazz)) {
                if (!method.getName().equals(name) || method.getReturnType() != type) continue;
                if (owner.startsWith("android.telephony.") && !TelephonyViews.supportedGetter(method)) continue;
                try { if (HookBridge.install(method, handler)) found++; else failures++; }
                catch (Throwable error) { failures++; }
            }
        } catch (Throwable error) { failures++; }
        if (found == 0) failures++;
        return failures == before ? found : 0;
    }
    static byte[] parseIpv4(String value) {
        String[] parts = value.split("\\.", -1);
        if (parts.length != 4) throw new IllegalArgumentException("IPv4 requires four octets");
        byte[] result = new byte[4];
        for (int i = 0; i < 4; i++) {
            if (!parts[i].matches("0|[1-9][0-9]{0,2}")) throw new IllegalArgumentException("IPv4 octet format");
            int part = Integer.parseInt(parts[i]);
            if (part < 0 || part > 255) throw new IllegalArgumentException("IPv4 octet out of range");
            result[i] = (byte) part;
        }
        return result;
    }
    static byte[] parseMac(String value) {
        String[] parts = value.split(":", -1);
        if (parts.length != 6) throw new IllegalArgumentException("MAC requires six octets");
        byte[] result = new byte[6];
        for (int i = 0; i < 6; i++) {
            if (!parts[i].matches("[0-9a-fA-F]{2}")) throw new IllegalArgumentException("MAC octet format");
            result[i] = (byte) Integer.parseInt(parts[i], 16);
        }
        return result;
    }
    static final class GsfCursor extends CursorWrapper {
        private final String value;
        GsfCursor(Cursor cursor, String value) { super(cursor); this.value = value; }
        private boolean matches(int column) {
            int name = super.getColumnIndex("name");
            int key = super.getColumnIndex("key");
            int target = super.getColumnIndex("value");
            // Google Play services exposes key/value; older providers expose
            // name/value. A result containing both keys has no unambiguous layout.
            if (name < 0) name = key;
            else if (key >= 0) return false;
            if (name < 0 || target < 0 || column != target || super.isBeforeFirst() || super.isAfterLast()
                    || !"android_id".equals(super.getString(name)) || super.isNull(target)) return false;
            // An existing row with no ID is still an absent identifier, not a
            // registered device. Keep its null/empty and numeric read semantics.
            String original = super.getString(target);
            return original != null && !original.isEmpty();
        }
        @Override public String getString(int column) { return matches(column) ? value : super.getString(column); }
        @Override public long getLong(int column) { return matches(column) ? Long.parseUnsignedLong(value) : super.getLong(column); }
        @Override public int getInt(int column) { return matches(column) ? (int) Long.parseUnsignedLong(value) : super.getInt(column); }
        @Override public short getShort(int column) { return matches(column) ? (short) Long.parseUnsignedLong(value) : super.getShort(column); }
        @Override public float getFloat(int column) { return matches(column) ? Float.parseFloat(value) : super.getFloat(column); }
        @Override public double getDouble(int column) { return matches(column) ? Double.parseDouble(value) : super.getDouble(column); }
        @Override public byte[] getBlob(int column) { return matches(column) ? value.getBytes(java.nio.charset.StandardCharsets.UTF_8) : super.getBlob(column); }
        @Override public int getType(int column) { return matches(column) ? Cursor.FIELD_TYPE_STRING : super.getType(column); }
        @Override public void copyStringToBuffer(int column, CharArrayBuffer buffer) {
            if (!matches(column)) { super.copyStringToBuffer(column, buffer); return; }
            if (buffer.data == null || buffer.data.length < value.length()) buffer.data = new char[value.length()];
            value.getChars(0, value.length(), buffer.data, 0);
            buffer.sizeCopied = value.length();
        }
        @Override public boolean isNull(int column) { return matches(column) ? false : super.isNull(column); }
    }
}
