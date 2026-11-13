package io.github.liligit1815.devicefaker.runtime;

import android.os.Parcel;
import java.lang.reflect.Constructor;
import java.lang.reflect.Method;
import java.net.InetAddress;
import java.nio.charset.StandardCharsets;
import java.util.ArrayList;
import org.json.JSONObject;

/** Coherent WifiInfo getters, SSID bytes and parcel contents, without mutating caller objects. */
final class WifiViews {
    static final String[] KEYS = {"wifi_ssid", "wifi_bssid", "wifi_mac", "local_ipv4"};
    private final Constructor<?> constructor;
    private Method ssidFactory, setSsid, setBssid, setMac, setAddress;
    private byte[] ssid;
    private String bssid, mac;
    private InetAddress address;
    private volatile boolean enabled;

    private WifiViews(JSONObject p, Class<?> type) throws Exception {
        constructor = PlatformReflection.constructor(type, type); constructor.setAccessible(true);
        if (!p.isNull("wifi_ssid")) {
            ssid = p.getString("wifi_ssid").getBytes(StandardCharsets.UTF_8);
            if (ssid.length > 32) throw new IllegalArgumentException("SSID length");
            Class<?> value = Class.forName("android.net.wifi.WifiSsid");
            try { ssidFactory = PlatformReflection.method(value, "fromBytes", byte[].class); }
            catch (NoSuchMethodException oldApi) { ssidFactory = PlatformReflection.method(value, "createFromByteArray", byte[].class); }
            ssidFactory.setAccessible(true);
            setSsid = PlatformReflection.method(type, "setSSID", value); setSsid.setAccessible(true);
        }
        if (!p.isNull("wifi_bssid")) {
            bssid = p.getString("wifi_bssid"); RuntimeBootstrap.parseMac(bssid);
            setBssid = PlatformReflection.method(type, "setBSSID", String.class); setBssid.setAccessible(true);
        }
        if (!p.isNull("wifi_mac")) {
            mac = p.getString("wifi_mac"); RuntimeBootstrap.parseMac(mac);
            setMac = PlatformReflection.method(type, "setMacAddress", String.class); setMac.setAccessible(true);
        }
        if (!p.isNull("local_ipv4")) {
            address = InetAddress.getByAddress(RuntimeBootstrap.parseIpv4(p.getString("local_ipv4")));
            setAddress = PlatformReflection.method(type, "setInetAddress", InetAddress.class); setAddress.setAccessible(true);
        }
    }
    private Object copy(Object source) throws Exception {
        Object result = constructor.newInstance(source);
        if (ssid != null) setSsid.invoke(result, ssidFactory.invoke(null, (Object) ssid.clone()));
        if (bssid != null) setBssid.invoke(result, bssid);
        if (mac != null) setMac.invoke(result, mac);
        if (address != null) setAddress.invoke(result, address);
        return result;
    }
    static boolean hasProfile(JSONObject p) {
        for (String key : KEYS) if (!p.isNull(key)) return true;
        return false;
    }
    static boolean install(JSONObject p) {
        try {
            Class<?> type = Class.forName("android.net.wifi.WifiInfo");
            WifiViews view = new WifiViews(p, type);
            ArrayList<Method> methods = new ArrayList<>();
            if (view.ssid != null) {
                methods.add(PlatformReflection.method(type, "getSSID"));
                methods.add(PlatformReflection.method(type, "getWifiSsid"));
            }
            if (view.bssid != null) methods.add(PlatformReflection.method(type, "getBSSID"));
            if (view.mac != null) methods.add(PlatformReflection.method(type, "getMacAddress"));
            if (view.address != null) methods.add(PlatformReflection.method(type, "getIpAddress"));
            methods.add(PlatformReflection.method(type, "writeToParcel", Parcel.class, int.class));
            methods.add(PlatformReflection.method(type, "toString"));
            // Exercise the copy/mutator/factory path before installing anything.
            Constructor<?> empty = PlatformReflection.constructor(type); empty.setAccessible(true);
            view.copy(empty.newInstance());
            for (Method method : methods) {
                if (!HookBridge.install(method, call -> view.enabled ? call.originalOn(view.copy(call.receiver)) : call.original())) return false;
            }
            view.enabled = true;
            return true;
        } catch (Throwable failure) { return false; }
    }
}
