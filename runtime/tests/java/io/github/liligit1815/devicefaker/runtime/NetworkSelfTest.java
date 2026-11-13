package io.github.liligit1815.devicefaker.runtime;

import android.net.LinkAddress;
import android.net.LinkProperties;
import android.net.NetworkInfo;
import android.net.wifi.WifiInfo;
import android.net.wifi.WifiManager;
import android.os.Parcel;
import android.os.Parcelable;
import java.lang.reflect.Constructor;
import java.lang.reflect.Field;
import java.lang.reflect.Method;
import java.net.Inet4Address;
import java.net.InetAddress;
import java.net.InterfaceAddress;
import java.net.NetworkInterface;
import java.nio.charset.StandardCharsets;
import java.util.ArrayList;
import java.util.Arrays;
import java.util.Collections;
import java.util.List;
import java.util.Objects;

final class NetworkSelfTest {
    private static int checks;
    private static void equal(Object expected, Object actual) {
        if (!Objects.equals(expected, actual)) throw new AssertionError("network check " + checks + " expected=" + expected + " actual=" + actual);
        checks++;
    }
    private static Field field(Class<?> type, String name) throws Exception { Field field = type.getDeclaredField(name); field.setAccessible(true); return field; }
    private static Object call(Object receiver, Class<?> type, String name, Class<?>[] signature, Object... args) throws Exception {
        Method method = type.getDeclaredMethod(name, signature); method.setAccessible(true); return method.invoke(receiver, args);
    }
    private static byte[] ssidBytes(Object value) throws Exception {
        try { return (byte[]) call(value, value.getClass(), "getBytes", new Class<?>[]{}); }
        catch (NoSuchMethodException older) { return (byte[]) call(value, value.getClass(), "getOctets", new Class<?>[]{}); }
    }
    @SuppressWarnings("unchecked") private static List<LinkAddress> rawLinks(LinkProperties value) throws Exception {
        return (List<LinkAddress>) field(LinkProperties.class, "mLinkAddresses").get(value);
    }
    static String run(String mode) throws Exception {
        boolean ip = "full".equals(mode) || "ipv4".equals(mode);
        boolean mac = "full".equals(mode) || "mac".equals(mode);
        boolean wifi = !"none".equals(mode);
        Constructor<WifiInfo> wifiCtor = WifiInfo.class.getDeclaredConstructor(); wifiCtor.setAccessible(true);
        WifiInfo info = wifiCtor.newInstance();
        String realMac = "06:10:20:30:40:50", realBssid = "06:50:40:30:20:10";
        call(info, WifiInfo.class, "setMacAddress", new Class<?>[]{String.class}, realMac);
        call(info, WifiInfo.class, "setBSSID", new Class<?>[]{String.class}, realBssid);
        call(info, WifiInfo.class, "setInetAddress", new Class<?>[]{InetAddress.class}, InetAddress.getByName("10.2.3.4"));
        call(info, WifiInfo.class, "setRssi", new Class<?>[]{int.class}, -55);
        equal(mac ? "02:11:22:33:44:55" : realMac, info.getMacAddress());
        equal(wifi ? "02:66:77:88:99:aa" : realBssid, info.getBSSID());
        equal(ip ? 0x0502a8c0 : 0x0403020a, info.getIpAddress());
        equal(wifi ? "\"测试网络\"" : WifiManager.UNKNOWN_SSID, info.getSSID());
        equal(-55, info.getRssi());
        if (wifi) {
            Object ssid = call(info, WifiInfo.class, "getWifiSsid", new Class<?>[]{});
            equal("测试网络", new String(ssidBytes(ssid), StandardCharsets.UTF_8));
            byte[] bytes = ssidBytes(ssid); Arrays.fill(bytes, (byte) 0);
            Object next = call(info, WifiInfo.class, "getWifiSsid", new Class<?>[]{});
            equal("测试网络", new String(ssidBytes(next), StandardCharsets.UTF_8));
            equal(true, info.toString().contains("测试网络"));
        }
        equal(realMac, field(WifiInfo.class, "mMacAddress").get(info));
        equal(realBssid, field(WifiInfo.class, "mBSSID").get(info));
        equal("10.2.3.4", ((InetAddress) field(WifiInfo.class, "mIpAddress").get(info)).getHostAddress());
        Parcel parcel = Parcel.obtain();
        try {
            info.writeToParcel(parcel, 0); parcel.setDataPosition(0);
            WifiInfo decoded = (WifiInfo) ((Parcelable.Creator<?>) WifiInfo.class.getField("CREATOR").get(null)).createFromParcel(parcel);
            equal(mac ? "02:11:22:33:44:55" : realMac, field(WifiInfo.class, "mMacAddress").get(decoded));
            equal(wifi ? "02:66:77:88:99:aa" : realBssid, field(WifiInfo.class, "mBSSID").get(decoded));
            equal(ip ? "192.168.2.5" : "10.2.3.4", ((InetAddress) field(WifiInfo.class, "mIpAddress").get(decoded)).getHostAddress());
            if (wifi) equal("测试网络", new String(ssidBytes(field(WifiInfo.class, "mWifiSsid").get(decoded)), StandardCharsets.UTF_8));
            equal(-55, decoded.getRssi());
        } finally { parcel.recycle(); }

        Constructor<LinkAddress> linkCtor = LinkAddress.class.getDeclaredConstructor(InetAddress.class, int.class, int.class, int.class, long.class, long.class); linkCtor.setAccessible(true);
        LinkAddress four = linkCtor.newInstance(InetAddress.getByName("10.2.3.4"), 24, 128, 0, Long.MAX_VALUE, Long.MAX_VALUE);
        LinkAddress six = linkCtor.newInstance(InetAddress.getByName("2001:db8::123"), 64, 128, 0, Long.MAX_VALUE, Long.MAX_VALUE);
        for (String name : new String[]{"wlan0", "wlan1", "eth0", "rmnet0", "wlan0extra"}) {
            LinkProperties properties = new LinkProperties(); properties.setInterfaceName(name);
            properties.setLinkAddresses(Arrays.asList(four, six)); properties.setMtu(1440);
            properties.setDnsServers(Collections.singletonList(InetAddress.getByName("192.0.2.53")));
            boolean mapped = ip && name.matches("wlan[0-9]+");
            String expected = mapped ? "192.168.2.5" : "10.2.3.4";
            List<LinkAddress> result = properties.getLinkAddresses();
            equal(expected, result.get(0).getAddress().getHostAddress());
            equal(six.getAddress(), result.get(1).getAddress());
            equal(24, result.get(0).getPrefixLength()); equal(four.getFlags(), result.get(0).getFlags()); equal(four.getScope(), result.get(0).getScope());
            equal(Long.MAX_VALUE, call(result.get(0), LinkAddress.class, "getExpirationTime", new Class<?>[]{}));
            equal("10.2.3.4", rawLinks(properties).get(0).getAddress().getHostAddress());
            equal(true, properties.toString().contains(expected));
            @SuppressWarnings("unchecked") List<InetAddress> addresses = (List<InetAddress>) call(properties, LinkProperties.class, "getAddresses", new Class<?>[]{});
            equal(expected, addresses.get(0).getHostAddress());
            parcel = Parcel.obtain();
            try {
                properties.writeToParcel(parcel, 0); parcel.setDataPosition(0);
                LinkProperties decoded = LinkProperties.CREATOR.createFromParcel(parcel);
                equal(expected, rawLinks(decoded).get(0).getAddress().getHostAddress());
                equal(six.getAddress(), rawLinks(decoded).get(1).getAddress());
                equal(1440, decoded.getMtu()); equal(properties.getDnsServers(), decoded.getDnsServers());
            } finally { parcel.recycle(); }
        }
        // Old NetworkInterface objects may predate hook installation. Simulate
        // stale address/binding arrays in a process-owned interface instance.
        NetworkInterface nic = NetworkInterface.getByName("wlan0"); equal(true, nic != null);
        Constructor<InterfaceAddress> binding = InterfaceAddress.class.getDeclaredConstructor(InetAddress.class, Inet4Address.class, InetAddress.class); binding.setAccessible(true);
        InterfaceAddress stale = binding.newInstance(InetAddress.getByName("10.2.3.4"), InetAddress.getByName("10.2.3.255"), InetAddress.getByName("255.255.255.0"));
        field(NetworkInterface.class, "addrs").set(nic, new InetAddress[]{InetAddress.getByName("10.2.3.4"), six.getAddress()});
        field(NetworkInterface.class, "bindings").set(nic, new InterfaceAddress[]{stale});
        List<InetAddress> addresses = Collections.list(nic.getInetAddresses());
        equal(ip ? "192.168.2.5" : "10.2.3.4", addresses.get(0).getHostAddress()); equal(six.getAddress(), addresses.get(1));
        InterfaceAddress mappedBinding = nic.getInterfaceAddresses().get(0);
        equal(ip ? "192.168.2.5" : "10.2.3.4", mappedBinding.getAddress().getHostAddress());
        equal(ip ? "192.168.2.255" : "10.2.3.255", mappedBinding.getBroadcast().getHostAddress());
        equal((short) 24, mappedBinding.getNetworkPrefixLength()); equal("10.2.3.4", stale.getAddress().getHostAddress());
        if (mac) equal(true, Arrays.equals(new byte[]{2,17,34,51,68,85}, nic.getHardwareAddress()));
        NetworkInterface loopback = NetworkInterface.getByName("lo");
        equal(true, Collections.list(loopback.getInetAddresses()).stream().anyMatch(InetAddress::isLoopbackAddress));

        for (int transport : new int[]{0, 1, 9, 17}) {
            NetworkInfo network = new NetworkInfo(transport, 13, "test", "LTE");
            network.setDetailedState(NetworkInfo.DetailedState.CONNECTED, "reason", "extra");
            equal(transport == 0 ? 20 : 13, network.getSubtype());
            equal(transport == 0 ? "NR" : "LTE", network.getSubtypeName());
            equal(transport, network.getType()); equal(true, network.isConnected());
            equal("reason", network.getReason()); equal(transport == 1 && wifi ? "\"测试网络\"" : "extra", network.getExtraInfo());
            equal(13, field(NetworkInfo.class, "mSubtype").get(network));
            parcel = Parcel.obtain();
            try {
                network.writeToParcel(parcel, 0); parcel.setDataPosition(0);
                NetworkInfo decoded = NetworkInfo.CREATOR.createFromParcel(parcel);
                equal(transport == 0 ? 20 : 13, field(NetworkInfo.class, "mSubtype").get(decoded));
                equal(transport == 0 ? "NR" : "LTE", field(NetworkInfo.class, "mSubtypeName").get(decoded));
                equal(transport == 1 && wifi ? "\"测试网络\"" : "extra", field(NetworkInfo.class, "mExtraInfo").get(decoded));
                equal(transport, decoded.getType()); equal(true, decoded.isConnected());
            } finally { parcel.recycle(); }
        }
        return "PASS " + checks + " Java network checks; mode=" + mode + "; coherent SSID/parcel/address/subtype views";
    }
}
