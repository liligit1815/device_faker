package io.github.liligit1815.devicefaker.appprobe;

import android.content.Context;
import android.database.CharArrayBuffer;
import android.database.Cursor;
import android.location.Location;
import android.location.LocationListener;
import android.location.LocationManager;
import android.net.Uri;
import android.os.CancellationSignal;
import android.os.SystemClock;
import java.util.concurrent.CountDownLatch;
import java.util.concurrent.Executors;
import java.util.concurrent.ExecutorService;
import java.util.concurrent.TimeUnit;
import java.util.concurrent.atomic.AtomicInteger;
import java.util.concurrent.atomic.AtomicReference;
import org.json.JSONObject;

/** Real Android service delivery, using only a temporary named test provider. */
final class ServiceChecks {
    private static boolean wifiProfile(android.net.wifi.WifiInfo value) {
        return value != null && "\"测试网络\"".equals(value.getSSID())
            && "02:66:77:88:99:aa".equals(value.getBSSID())
            && "02:11:22:33:44:55".equals(value.getMacAddress())
            && value.getIpAddress() == 0x0502a8c0;
    }
    static JSONObject wifi(Context context) {
        JSONObject report = new JSONObject();
        try {
            android.net.wifi.WifiInfo value = context.getSystemService(android.net.wifi.WifiManager.class).getConnectionInfo();
            report.put("present", value != null);
            if (value != null) {
                report.put("connected", value.getNetworkId() >= 0);
                report.put("ssid_redacted", android.net.wifi.WifiManager.UNKNOWN_SSID.equals(value.getSSID()));
                report.put("mac_redacted", "02:00:00:00:00:00".equals(value.getMacAddress()));
                report.put("profile", wifiProfile(value));
                android.os.Parcel parcel = android.os.Parcel.obtain();
                try {
                    parcel.writeParcelable(value, 0); parcel.setDataPosition(0);
                    report.put("parcel_profile", wifiProfile(parcel.readParcelable(android.net.wifi.WifiInfo.class.getClassLoader())));
                } finally { parcel.recycle(); }
            }
            int interfaces = 0, mappedMac = 0, links = 0, mappedLinks = 0;
            for (java.net.NetworkInterface item : java.util.Collections.list(java.net.NetworkInterface.getNetworkInterfaces())) {
                if (!item.getName().matches("wlan[0-9]+")) continue;
                interfaces++;
                if (java.util.Arrays.equals(new byte[]{2, 17, 34, 51, 68, 85}, item.getHardwareAddress())) mappedMac++;
            }
            android.net.ConnectivityManager connectivity = context.getSystemService(android.net.ConnectivityManager.class);
            for (android.net.Network network : connectivity.getAllNetworks()) {
                android.net.LinkProperties properties = connectivity.getLinkProperties(network);
                if (properties == null || properties.getInterfaceName() == null || !properties.getInterfaceName().matches("wlan[0-9]+")) continue;
                for (android.net.LinkAddress address : properties.getLinkAddresses()) {
                    if (!(address.getAddress() instanceof java.net.Inet4Address)) continue;
                    links++;
                    if ("192.168.2.5".equals(address.getAddress().getHostAddress())) mappedLinks++;
                }
            }
            report.put("interfaces", interfaces).put("mac_profile", interfaces > 0 && interfaces == mappedMac);
            report.put("ipv4_links", links).put("links_profile", links > 0 && links == mappedLinks);
            report.put("queried", true);
        } catch (Throwable error) {
            try { report.put("queried", false).put("error_type", error.getClass().getName()); } catch (Exception ignored) {}
        }
        return report;
    }
    static JSONObject subscriptions(Context context) {
        JSONObject report = new JSONObject();
        try {
            java.util.List<android.telephony.SubscriptionInfo> values = context.getSystemService(android.telephony.SubscriptionManager.class).getActiveSubscriptionInfoList();
            report.put("outcome", values == null ? "null" : values.isEmpty() ? "empty" : "value");
            report.put("active_count", values == null ? 0 : values.size());
        } catch (SecurityException denied) { try { report.put("outcome", "denied"); } catch (Exception ignored) {} }
        catch (Throwable error) { try { report.put("outcome", "error").put("error_type", error.getClass().getName()); } catch (Exception ignored) {} }
        return report;
    }
    private static boolean await(CountDownLatch latch) throws Exception {
        long deadline = SystemClock.elapsedRealtime() + 6000;
        while (latch.getCount() != 0 && SystemClock.elapsedRealtime() < deadline) Thread.sleep(20);
        return latch.getCount() == 0;
    }
    private static void stage(Context context, String process, String value) {
        try { java.nio.file.Files.write(new java.io.File(context.getFilesDir(), "service-stage-" + process + ".txt").toPath(), value.getBytes(java.nio.charset.StandardCharsets.UTF_8)); }
        catch (Exception ignored) {}
    }
    private static Location fixture(String provider) {
        Location value = new Location(provider);
        value.setLatitude(42.0); value.setLongitude(24.0); value.setAltitude(50.0); value.setAccuracy(42f);
        value.setTime(System.currentTimeMillis()); value.setElapsedRealtimeNanos(SystemClock.elapsedRealtimeNanos());
        return value;
    }
    private static boolean view(Location value, boolean profile) {
        return value != null && value.getLatitude() == (profile ? 31.25 : 42.0)
            && value.getLongitude() == (profile ? 121.5 : 24.0) && value.getAltitude() == (profile ? 123.5 : 50.0)
            && value.getAccuracy() == (profile ? 8.5f : 42f);
    }
    private static JSONObject delivery(Location value, String provider) throws Exception {
        JSONObject result = new JSONObject();
        result.put("present", value != null).put("profile", view(value, true)).put("fixture", view(value, false));
        result.put("metadata", value != null && provider.equals(value.getProvider()) && value.isMock()
            && value.getTime() > 0 && value.getElapsedRealtimeNanos() > 0);
        return result;
    }
    static JSONObject location(Context context, String process) {
        JSONObject report = new JSONObject();
        LocationManager manager = context.getSystemService(LocationManager.class);
        String provider = "df_acceptance_" + android.os.Process.myUid() + "_" + android.os.Process.myPid();
        ExecutorService executor = Executors.newSingleThreadExecutor();
        long started = SystemClock.elapsedRealtime();
        boolean added = false; LocationListener listener = null;
        try {
            stage(context, process, "location_enable_check");
            report.put("system_enabled", manager.isLocationEnabled());
            if (manager.hasProvider(provider)) throw new IllegalStateException("Test provider name already exists");
            stage(context, process, "location_add_provider");
            manager.addTestProvider(provider, false, false, false, false, true, false, false, 3, 1);
            added = true; manager.setTestProviderEnabled(provider, true);
            AtomicReference<Location> delivered = new AtomicReference<>();
            AtomicInteger callbacks = new AtomicInteger(); CountDownLatch ready = new CountDownLatch(1);
            listener = value -> { delivered.set(value); callbacks.incrementAndGet(); ready.countDown(); };
            stage(context, process, "location_register_listener");
            manager.requestLocationUpdates(provider, 0, 0, executor, listener);
            Location input = fixture(provider);
            stage(context, process, "location_send_fix");
            manager.setTestProviderLocation(provider, input);
            stage(context, process, "location_await_listener");
            if (!await(ready)) throw new IllegalStateException("Location listener timeout");
            report.put("listener", delivery(delivered.get(), provider));
            stage(context, process, "location_get_last");
            report.put("last", delivery(manager.getLastKnownLocation(provider), provider));
            AtomicReference<Location> current = new AtomicReference<>(); CountDownLatch currentReady = new CountDownLatch(1);
            stage(context, process, "location_request_current");
            manager.getCurrentLocation(provider, new CancellationSignal(), executor, value -> { current.set(value); currentReady.countDown(); });
            stage(context, process, "location_await_current");
            if (!await(currentReady)) throw new IllegalStateException("Current location timeout");
            report.put("current", delivery(current.get(), provider));
            CancellationSignal canceled = new CancellationSignal(); canceled.cancel();
            AtomicInteger canceledCalls = new AtomicInteger();
            stage(context, process, "location_pre_canceled");
            try {
                manager.getCurrentLocation(provider, canceled, executor, value -> canceledCalls.incrementAndGet());
                report.put("cancellation_outcome", "returned");
            } catch (android.os.OperationCanceledException expected) { report.put("cancellation_outcome", "canceled_exception"); }
            stage(context, process, "location_remove_listener");
            manager.removeUpdates(listener); listener = null;
            executor.submit(() -> {}).get(2, TimeUnit.SECONDS);
            int stoppedAt = callbacks.get();
            manager.setTestProviderLocation(provider, fixture(provider));
            Thread.sleep(250);
            report.put("cancellation_preserved", canceledCalls.get() == 0);
            report.put("listener_removed", callbacks.get() == stoppedAt);
            report.put("input_preserved", view(input, false));
            report.put("setup", true);
        } catch (Throwable error) {
            try {
                report.put("setup", false).put("error_type", error.getClass().getName());
                report.put("error_stage", new String(java.nio.file.Files.readAllBytes(new java.io.File(context.getFilesDir(), "service-stage-" + process + ".txt").toPath()), java.nio.charset.StandardCharsets.UTF_8));
                // Only this dedicated synthetic-provider operation is included.
                String message = error.getMessage();
                if (message != null) report.put("error_detail", message.substring(0, Math.min(message.length(), 512)));
            } catch (Exception ignored) {}
        } finally {
            stage(context, process, "location_cleanup");
            if (listener != null) try { manager.removeUpdates(listener); } catch (Throwable ignored) {}
            if (added) try { manager.removeTestProvider(provider); } catch (Throwable ignored) {}
            executor.shutdownNow();
            try { report.put("provider_removed", !manager.hasProvider(provider)); } catch (Throwable ignored) {}
            try { report.put("elapsed_ms", SystemClock.elapsedRealtime() - started); } catch (Exception ignored) {}
            stage(context, process, "location_finished");
        }
        return report;
    }
    static JSONObject gsf(Context context) {
        JSONObject report = new JSONObject();
        try {
            android.content.pm.ProviderInfo provider = context.getPackageManager().resolveContentProvider("com.google.android.gsf.gservices", 0);
            report.put("provider_available", provider != null);
            if (provider != null) report.put("provider_package", provider.packageName);
        } catch (Exception ignored) {}
        try (Cursor cursor = context.getContentResolver().query(Uri.parse("content://com.google.android.gsf.gservices"),
                null, null, new String[]{"android_id"}, null)) {
            if (cursor == null) { report.put("outcome", "null_cursor"); return report; }
            int name = cursor.getColumnIndex("name"), key = cursor.getColumnIndex("key"), column = cursor.getColumnIndex("value");
            if (name < 0) name = key;
            else if (key >= 0) name = -1;
            report.put("known_columns", name >= 0 && column >= 0);
            if (name < 0 || column < 0) {
                report.put("outcome", "unknown_columns");
                report.put("column_names", new org.json.JSONArray(java.util.Arrays.asList(cursor.getColumnNames())));
                report.put("row_count", cursor.getCount());
                return report;
            }
            report.put("key_column", cursor.getColumnName(name));
            String value = null;
            boolean rowPresent = false;
            while (cursor.moveToNext()) if ("android_id".equals(cursor.getString(name))) {
                rowPresent = true;
                value = cursor.getString(column);
                CharArrayBuffer buffer = new CharArrayBuffer(64); cursor.copyStringToBuffer(column, buffer);
                report.put("buffer_consistent", value == null ? buffer.sizeCopied == 0 : value.equals(new String(buffer.data, 0, buffer.sizeCopied)));
                if (value != null) {
                    try {
                        long parsed;
                        try { parsed = Long.parseLong(value); }
                        catch (NumberFormatException unsigned) { parsed = Long.parseUnsignedLong(value); }
                        report.put("numeric_consistent", parsed == cursor.getLong(column));
                    } catch (RuntimeException incompatible) { report.put("numeric_consistent", false); }
                }
                break;
            }
            report.put("row_present", rowPresent);
            report.put("outcome", value == null ? rowPresent ? "null" : "missing" : value.isEmpty() ? "empty" : "value");
            report.put("profile", "123456789".equals(value));
        } catch (SecurityException error) { try { report.put("outcome", "denied"); } catch (Exception ignored) {} }
        catch (Throwable error) { try { report.put("outcome", "error").put("error_type", error.getClass().getName()); } catch (Exception ignored) {} }
        return report;
    }
}
