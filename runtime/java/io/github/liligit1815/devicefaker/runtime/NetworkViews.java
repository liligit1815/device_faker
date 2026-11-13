package io.github.liligit1815.devicefaker.runtime;

import android.net.LinkAddress;
import android.net.LinkProperties;
import android.net.NetworkInfo;
import android.net.wifi.WifiInfo;
import android.os.Parcel;
import java.lang.reflect.Constructor;
import java.lang.reflect.Field;
import java.lang.reflect.Method;
import java.net.Inet4Address;
import java.net.InetAddress;
import java.net.InterfaceAddress;
import java.net.NetworkInterface;
import java.nio.charset.StandardCharsets;
import java.util.ArrayList;
import java.util.Collections;
import java.util.Enumeration;
import java.util.List;
import org.json.JSONObject;

final class NetworkViews {
    private static final class Gate { volatile boolean enabled; }
    static boolean isWifi(String name) { return name != null && name.length() < 16 && name.matches("wlan[0-9]+"); }
    static boolean installInterfaces(JSONObject p) {
        if (p.isNull("local_ipv4") && p.isNull("wifi_mac")) return true;
        try {
            Gate gate = new Gate();
            final InetAddress address = p.isNull("local_ipv4") ? null : InetAddress.getByAddress(RuntimeBootstrap.parseIpv4(p.getString("local_ipv4")));
            final byte[] mac = p.isNull("wifi_mac") ? null : RuntimeBootstrap.parseMac(p.getString("wifi_mac"));
            Class<NetworkInterface> type = NetworkInterface.class;
            Method hardware = PlatformReflection.method(type, "getHardwareAddress");
            Method addresses = PlatformReflection.method(type, "getInetAddresses");
            Method bindings = PlatformReflection.method(type, "getInterfaceAddresses");
            Constructor<InterfaceAddress> binding = PlatformReflection.constructor(InterfaceAddress.class, InetAddress.class, Inet4Address.class, InetAddress.class);
            binding.setAccessible(true);
            if (mac != null && !HookBridge.install(hardware, call -> {
                if (!gate.enabled || !isWifi(((NetworkInterface) call.receiver).getName())) return call.original();
                // Preserve exceptions raised by the original interface lookup.
                call.original();
                return mac.clone();
            })) return false;
            if (address != null) {
                if (!HookBridge.install(addresses, call -> {
                    Object original = call.original();
                    if (!gate.enabled || !isWifi(((NetworkInterface) call.receiver).getName())) return original;
                    Enumeration<?> input = (Enumeration<?>) original;
                    ArrayList<InetAddress> result = new ArrayList<>();
                    while (input.hasMoreElements()) {
                        InetAddress item = (InetAddress) input.nextElement();
                        result.add(item instanceof Inet4Address ? address : item);
                    }
                    return Collections.enumeration(result);
                })) return false;
                if (!HookBridge.install(bindings, call -> {
                    Object original = call.original();
                    if (!gate.enabled || !isWifi(((NetworkInterface) call.receiver).getName())) return original;
                    ArrayList<InterfaceAddress> result = new ArrayList<>();
                    for (Object value : (List<?>) original) {
                        InterfaceAddress item = (InterfaceAddress) value;
                        short prefix = item.getNetworkPrefixLength();
                        if (!(item.getAddress() instanceof Inet4Address) || prefix < 0 || prefix > 32) { result.add(item); continue; }
                        byte[] mask = new byte[4], broadcast = address.getAddress();
                        for (int i = 0; i < 4; i++) {
                            int bits = Math.max(0, Math.min(8, prefix - i * 8));
                            mask[i] = (byte) (0xff << (8 - bits));
                            broadcast[i] |= (byte) ~mask[i];
                        }
                        Inet4Address destination = item.getBroadcast() == null ? null : (Inet4Address) InetAddress.getByAddress(broadcast);
                        result.add(binding.newInstance(address, destination, InetAddress.getByAddress(mask)));
                    }
                    return result;
                })) return false;
            }
            gate.enabled = true;
            return true;
        } catch (Throwable failure) { return false; }
    }
    static boolean installLinkProperties(JSONObject p) {
        if (p.isNull("local_ipv4")) return true;
        try {
            Gate gate = new Gate();
            InetAddress address = InetAddress.getByAddress(RuntimeBootstrap.parseIpv4(p.getString("local_ipv4")));
            Constructor<LinkProperties> constructor = PlatformReflection.constructor(LinkProperties.class, LinkProperties.class, boolean.class);
            constructor.setAccessible(true);
            Field sensitive = PlatformReflection.field(LinkProperties.class, "mParcelSensitiveFields"); sensitive.setAccessible(true);
            Field linkAddress = PlatformReflection.field(LinkAddress.class, "address"); linkAddress.setAccessible(true);
            Field linkList = PlatformReflection.field(LinkProperties.class, "mLinkAddresses"); linkList.setAccessible(true);
            ArrayList<Method> methods = new ArrayList<>();
            for (String name : new String[]{"getLinkAddresses", "getAddresses", "getAllLinkAddresses", "getAllAddresses", "toString"}) methods.add(PlatformReflection.method(LinkProperties.class, name));
            methods.add(PlatformReflection.method(LinkProperties.class, "writeToParcel", Parcel.class, int.class));
            for (Method method : methods) {
                if (!HookBridge.install(method, call -> {
                    LinkProperties source = (LinkProperties) call.receiver;
                    if (!gate.enabled || !isWifi(source.getInterfaceName())) return call.original();
                    LinkProperties copy = constructor.newInstance(source, sensitive.getBoolean(source));
                    // Copy the actual address records via Parcel to preserve flags,
                    // scope and lifetimes, then replace only their address field.
                    @SuppressWarnings("unchecked") List<LinkAddress> original = (List<LinkAddress>) linkList.get(source);
                    @SuppressWarnings("unchecked") List<LinkAddress> changed = (List<LinkAddress>) linkList.get(copy);
                    changed.clear();
                    for (LinkAddress item : original) {
                        if (!(item.getAddress() instanceof Inet4Address)) { changed.add(item); continue; }
                        Parcel parcel = Parcel.obtain();
                        try {
                            item.writeToParcel(parcel, 0); parcel.setDataPosition(0);
                            LinkAddress mapped = LinkAddress.CREATOR.createFromParcel(parcel);
                            linkAddress.set(mapped, address); changed.add(mapped);
                        } finally { parcel.recycle(); }
                    }
                    return call.originalOn(copy);
                })) return false;
            }
            gate.enabled = true;
            return true;
        } catch (Throwable failure) { return false; }
    }
    static boolean installNetworkInfo(JSONObject p) {
        if (p.isNull("network_type") && p.isNull("wifi_ssid")) return true;
        try {
            Gate gate = new Gate();
            boolean hasType = !p.isNull("network_type");
            int value = hasType ? p.getInt("network_type") : 0;
            if (value < 0 || value > 20) return false;
            String ssid = p.isNull("wifi_ssid") ? null : new WifiInfo.Builder().setSsid(p.getString("wifi_ssid").getBytes(StandardCharsets.UTF_8)).build().getSSID();
            Method mobile = PlatformReflection.method(Class.forName("android.net.ConnectivityManager"), "isNetworkTypeMobile", int.class); mobile.setAccessible(true);
            Method typeName = PlatformReflection.method(Class.forName("android.telephony.TelephonyManager"), "getNetworkTypeName", int.class); typeName.setAccessible(true);
            String name = (String) typeName.invoke(null, value);
            Constructor<NetworkInfo> constructor = PlatformReflection.constructor(NetworkInfo.class, NetworkInfo.class); constructor.setAccessible(true);
            Method setSubtype = PlatformReflection.method(NetworkInfo.class, "setSubtype", int.class, String.class); setSubtype.setAccessible(true);
            Method setExtra = PlatformReflection.method(NetworkInfo.class, "setExtraInfo", String.class); setExtra.setAccessible(true);
            ArrayList<Method> methods = new ArrayList<>();
            if (hasType) { methods.add(PlatformReflection.method(NetworkInfo.class, "getSubtype")); methods.add(PlatformReflection.method(NetworkInfo.class, "getSubtypeName")); }
            if (ssid != null) methods.add(PlatformReflection.method(NetworkInfo.class, "getExtraInfo"));
            methods.add(PlatformReflection.method(NetworkInfo.class, "toString")); methods.add(PlatformReflection.method(NetworkInfo.class, "writeToParcel", Parcel.class, int.class));
            for (Method method : methods) {
                if (!HookBridge.install(method, call -> {
                    NetworkInfo source = (NetworkInfo) call.receiver;
                    boolean replaceType = hasType && (Boolean) mobile.invoke(null, source.getType());
                    boolean replaceSsid = ssid != null && source.getType() == 1;
                    if (!gate.enabled || (!replaceType && !replaceSsid)) return call.original();
                    NetworkInfo copy = constructor.newInstance(source);
                    if (replaceType) setSubtype.invoke(copy, value, name);
                    if (replaceSsid) setExtra.invoke(copy, ssid);
                    return call.originalOn(copy);
                })) return false;
            }
            gate.enabled = true;
            return true;
        } catch (Throwable failure) { return false; }
    }
}
