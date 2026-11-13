package io.github.liligit1815.devicefaker.runtime;

import android.content.Context;
import android.content.ContextWrapper;
import android.content.pm.ApplicationInfo;
import android.content.res.Resources;
import android.os.Binder;
import android.os.RemoteException;
import android.telephony.SubscriptionManager;
import android.telephony.TelephonyManager;
import java.lang.reflect.Constructor;
import java.lang.reflect.Field;
import java.lang.reflect.InvocationTargetException;
import java.lang.reflect.Method;
import java.lang.reflect.Proxy;
import java.util.ArrayList;
import java.util.Objects;
import org.json.JSONObject;

/** Actual framework entry points with process-local synthetic services. No radio writes or real IDs. */
public final class TelephonySelfTest {
    private static final String[] MODES = {"full", "null", "empty", "denied", "remote", "absent", "unknown", "io_error", "restricted"};
    private static final ArrayList<Query> queries = new ArrayList<>();
    private static final ArrayList<Object[]> baselines = new ArrayList<>();
    private static final SecurityException DENIED = new SecurityException("synthetic permission denial");
    private static String mode = "full";
    private static int checks, serviceReads, deniedReads;
    private static TelephonyManager manager;
    private static final int[] slotTypes = new int[2];
    private static int defaultSubscription = 37, defaultData = 37, activeData = 37;
    private static boolean reverseSlots, mappingUnavailable, perSim, changeMappingDuringRead;
    public static final class OverloadFixture {
        public static int getPhoneType(int mode) { return mode; }
        public int getPhoneType() { return 1; }
    }
    private static final class ContextFixture extends ContextWrapper {
        ContextFixture(Context base) { super(base); }
        @Override public String getPackageName() { return "io.github.devicefaker.synthetic"; }
        @Override public String getOpPackageName() { return getPackageName(); }
        @Override public String getAttributionTag() { return null; }
        @Override public Context getApplicationContext() { return this; }
        @Override public Resources getResources() { return Resources.getSystem(); }
        @Override public ApplicationInfo getApplicationInfo() { ApplicationInfo result = new ApplicationInfo(); result.targetSdkVersion = 36; return result; }
    }
    private static final class Query {
        final Object receiver; final Method method; final Object[] args; final String key;
        Query(Object receiver, Method method, String key, Object[] args) { this.receiver = receiver; this.method = method; this.key = key; this.args = args; method.setAccessible(true); }
        Object read() {
            try { return method.invoke(receiver, args); }
            catch (InvocationTargetException error) { return error.getCause(); }
            catch (ReflectiveOperationException error) { throw new AssertionError(error); }
        }
        String label() { return method.getName() + "/" + args.length; }
    }
    private static void equal(Object expected, Object actual, String label) {
        if (expected instanceof Throwable && actual instanceof Throwable) {
            if (expected == DENIED) {
                if (actual != DENIED) throw new AssertionError(label + " lost permission exception identity");
            } else if (expected.getClass() != actual.getClass()) throw new AssertionError(label + " changed exception class");
        } else if (!Objects.equals(expected, actual)) throw new AssertionError(label + " changed outcome");
        checks++;
    }
    private static void set(Class<?> type, Object receiver, String name, Object value) throws Exception {
        Field field = type.getDeclaredField(name); field.setAccessible(true); field.set(receiver, value);
    }
    private static Object proxy(String name) throws Exception {
        Class<?> type = Class.forName(name); Binder binder = new Binder();
        return Proxy.newProxyInstance(type.getClassLoader(), new Class<?>[]{type}, (object, method, args) -> {
            String called = method.getName();
            switch (called) {
                case "asBinder": return binder;
                case "hashCode": return System.identityHashCode(object);
                case "equals": return object == args[0];
                case "toString": return "synthetic telephony service";
                case "getDefaultSubId": case "getDefaultVoiceSubId": case "getDefaultSmsSubId":
                case "getDefaultSubIdAsUser": case "getDefaultVoiceSubIdAsUser": case "getDefaultSmsSubIdAsUser": return defaultSubscription;
                case "getDefaultDataSubId": return defaultData;
                case "getActiveDataSubscriptionId": return activeData;
                case "getSlotIndex": case "getPhoneId":
                    if (mappingUnavailable && called.equals("getSlotIndex")) throw new RemoteException("synthetic mapping unavailable");
                    return (Integer) args[0] == 37 ? (reverseSlots ? 1 : 0) : (Integer) args[0] == 42 ? (reverseSlots ? 0 : 1) : -1;
                case "getSubId": return method.getReturnType() == int.class ? ((Integer) args[0] == 0 ? 37 : 42) : new int[]{(Integer) args[0] == 0 ? 37 : 42};
                case "getActiveSubIdList": return new int[]{37,42};
                case "getActivePhoneTypeForSlot": return (Integer) args[0] == 0 ? 1 : (Integer) args[0] == 1 ? 2 : 0;
                case "isVoiceCapable": case "isDataCapable": return true;
                case "getNetworkCountryIsoForPhone": return (Integer) args[0] == 0 ? "us" : (Integer) args[0] == 1 ? "gb" : "";
                case "getSimStateForSlotIndex":
                    if ((Integer) args[0] < 0 || (Integer) args[0] > 1) return 0;
                    switch (mode) {
                        case "absent": return 1;
                        case "unknown": return 0;
                        case "io_error": return 8;
                        case "restricted": return 9;
                        default: return 10;
                    }
            }
            boolean slot = called.equals("getImeiForSlot") || called.equals("getMeidForSlot") || called.equals("getDeviceIdForPhone");
            boolean network = called.equals("getNetworkTypeForSubscriber") || called.equals("getDataNetworkTypeForSubscriber") || called.equals("getVoiceNetworkTypeForSubscriber");
            boolean string = called.equals("getDeviceIdWithFeature") || slot || called.equals("getSubscriberIdForSubscriber") ||
                called.equals("getIccSerialNumberForSubscriber") || called.equals("getLine1NumberForDisplay") ||
                called.equals("getLine1NumberForSubscriber") || called.equals("getPhoneNumber") || called.equals("getPhoneNumberFromFirstAvailableSource");
            if (!string && !network) throw new UnsupportedOperationException("unhandled synthetic service method " + called);
            serviceReads++;
            if (mode.equals("denied")) { deniedReads++; throw DENIED; }
            if (mode.equals("remote")) throw new RemoteException("synthetic service disconnect");
            boolean invalid = args != null && args.length > 0 && args[0] instanceof Integer &&
                (slot ? (Integer) args[0] < 0 || (Integer) args[0] > 1 : (Integer) args[0] != 37 && (Integer) args[0] != 42);
            if (network) return invalid || mode.equals("unknown") ? 0 : 13;
            if (invalid || mode.equals("null")) return null;
            if (mode.equals("empty")) return "";
            if (called.contains("Imei")) return "353333333333330";
            if (called.contains("Meid")) return "A0000000000001";
            if (called.contains("SubscriberId")) {
                if (changeMappingDuringRead) { changeMappingDuringRead = false; reverseSlots = true; }
                return "310260123456789";
            }
            if (called.contains("IccSerial")) return "89123456789012345678";
            if (called.contains("DeviceId")) return "ORIGINAL-SYNTHETIC-DEVICE";
            return "+15551234567";
        });
    }
    private static void add(Object receiver, String name, String key, Object... args) throws Exception {
        Class<?> type = receiver instanceof Class<?> ? (Class<?>) receiver : receiver.getClass();
        Class<?>[] parameters = new Class<?>[args.length]; java.util.Arrays.fill(parameters, int.class);
        queries.add(new Query(receiver instanceof Class<?> ? null : receiver, type.getDeclaredMethod(name, parameters), key, args));
    }
    public static void prepare() throws Exception {
        perSim = new JSONObject(System.getProperty("df.probe.profile")).optJSONObject("sim_slots") != null;
        Class<?> type = TelephonyManager.class;
        set(type, null, "sServiceHandleCacheEnabled", true);
        set(type, null, "sITelephony", proxy("com.android.internal.telephony.ITelephony"));
        set(type, null, "sIPhoneSubInfo", proxy("com.android.internal.telephony.IPhoneSubInfo"));
        set(type, null, "sISub", proxy("com.android.internal.telephony.ISub"));
        SubscriptionManager.class.getDeclaredMethod("disableCaching").invoke(null);
        Constructor<?> ctor = type.getDeclaredConstructor(); ctor.setAccessible(true);
        manager = (TelephonyManager) ctor.newInstance();
        if (android.os.Looper.myLooper() == null) android.os.Looper.prepareMainLooper();
        Class<?> activityThread = Class.forName("android.app.ActivityThread");
        Method systemMain = activityThread.getDeclaredMethod("systemMain"); systemMain.setAccessible(true);
        Object thread = systemMain.invoke(null);
        Method systemContext = activityThread.getDeclaredMethod("getSystemContext"); systemContext.setAccessible(true);
        Context context = new ContextFixture((Context) systemContext.invoke(thread));
        set(type, manager, "mContext", context); set(type, manager, "mSubId", 37);
        if (perSim) {
            Class<?> properties = Class.forName("android.sysprop.TelephonyProperties");
            for (String[] entry : new String[][]{{"operator_numeric","310260","23415"}, {"operator_alpha","Network zero","Network one"},
                {"icc_operator_numeric","310260","23415"}, {"icc_operator_alpha","SIM zero","SIM one"}, {"icc_operator_iso_country","us","gb"}}) {
                Method getter = properties.getDeclaredMethod(entry[0]);
                equal(true, HookBridge.install(getter, call -> java.util.Arrays.asList(entry[1], entry[2])), "synthetic property getter");
            }
            // Boot-image callers can inline sysprop reads. The fixture must
            // observe synthetic sources before installing the product hooks.
            for (Method method : type.getDeclaredMethods()) if (method.getName().contains("Operator") || method.getName().contains("CountryIso"))
                HookBridge.deoptimize(method);
            equal("310260", manager.getSimOperator(), "synthetic operator source");
        }
        for (Method method : type.getDeclaredMethods()) if (method.getName().contains("PhoneType")) {
            System.err.println("Synthetic fixture phone-type API: " + method.toGenericString());
        }
        Method phoneMapping = SubscriptionManager.class.getDeclaredMethod("getPhoneId", int.class); phoneMapping.setAccessible(true);
        equal(0, phoneMapping.invoke(null, 37), "subscription 37 is slot 0");
        equal(1, phoneMapping.invoke(null, 42), "subscription 42 is slot 1");
        slotTypes[0] = manager.createForSubscriptionId(37).getPhoneType();
        slotTypes[1] = manager.createForSubscriptionId(42).getPhoneType();
        // The ROM can remove/normalize CDMA before the public API. Preserve that
        // observed contract rather than assuming a fake service changes hardware.
        System.err.println("Synthetic subscription public radio types: " + slotTypes[0] + "," + slotTypes[1]);
        for (String[] entry : new String[][]{{"getImei","imei"},{"getMeid","meid"},{"getDeviceId","device_id"},
            {"getSubscriberId","imsi"},{"getLine1Number","phone_number"},{"getSimSerialNumber","sim_serial"},
            {"getNetworkType","network_type"},{"getDataNetworkType","network_type"},{"getVoiceNetworkType","network_type"},
            {"getPhoneType","phone_type"},{"getSimState","sim_state"},{"getSimCardState","sim_card"},{"getSimApplicationState","sim_app"}}) {
            add(manager, entry[0], entry[1]);
            if (entry[0].equals("getPhoneType") || entry[1].equals("sim_card") || entry[1].equals("sim_app")) continue;
            boolean slot = entry[0].equals("getImei") || entry[0].equals("getMeid") || entry[0].equals("getDeviceId") || entry[0].equals("getSimState");
            for (int id : slot ? new int[]{-1,0,1,2,Integer.MAX_VALUE} : new int[]{-1,37,42,999}) add(manager, entry[0], entry[1], id);
        }
        // This similarly named function must keep converting network modes.
        try {
            type.getDeclaredMethod("getPhoneType", int.class);
            for (int network : new int[]{0,4,7,13,20}) add(type, "getPhoneType", "conversion", network);
        } catch (NoSuchMethodException removedByRom) { /* Optional conversion, removed on newer OEM builds. */ }
        equal(false, TelephonyViews.supportedGetter(OverloadFixture.class.getDeclaredMethod("getPhoneType", int.class)), "exclude mode conversion");
        equal(true, TelephonyViews.supportedGetter(OverloadFixture.class.getDeclaredMethod("getPhoneType")), "include device phone type");
        if (android.os.Build.VERSION.SDK_INT >= 33) {
            Constructor<?> subCtor = SubscriptionManager.class.getDeclaredConstructor(Context.class); subCtor.setAccessible(true);
            Object subscription = subCtor.newInstance(context);
            for (int id : new int[]{-1,37,42,999}) {
                add(subscription, "getPhoneNumber", "phone_number", id);
                for (int source : new int[]{-1,1,2,3,999}) add(subscription, "getPhoneNumber", "phone_number", id, source);
            }
        }
        if (perSim) {
            for (String[] entry : new String[][]{{"getImei","imei"},{"getMeid","meid"},{"getDeviceId","device_id"},
                {"getSubscriberId","imsi"},{"getLine1Number","phone_number"},{"getSimSerialNumber","sim_serial"},
                {"getNetworkType","network_type"},{"getDataNetworkType","network_type"},{"getVoiceNetworkType","network_type"},
                {"getPhoneType","phone_type"},{"getSimState","sim_state"},{"getSimCardState","sim_card"},{"getSimApplicationState","sim_app"}}) {
                add(manager.createForSubscriptionId(42), entry[0], entry[1]);
                add(manager.createForSubscriptionId(999), entry[0], entry[1]);
            }
            for (String[] entry : new String[][]{{"getSimOperator","sim_operator"},{"getSimOperatorName","sim_operator_name"},
                {"getSimCountryIso","sim_country_iso"},{"getNetworkOperator","network_operator"},{"getNetworkOperatorName","network_operator_name"},
                {"getNetworkCountryIso","network_country_iso"}}) {
                add(manager, entry[0], entry[1]); add(manager.createForSubscriptionId(42), entry[0], entry[1]);
                for (int id : entry[0].equals("getNetworkCountryIso") ? new int[]{0,1,37} : new int[]{37,42,0,1,999})
                    add(manager, entry[0], entry[1], id);
            }
        }
        for (String scenario : MODES) {
            mode = scenario;
            Object[] results = new Object[queries.size()];
            for (int i = 0; i < results.length; i++) results[i] = queries.get(i).read();
            baselines.add(results);
        }
        // Fail if the fixture silently fell back to a missing or actual service.
        mode = "full";
        equal("353333333333330", manager.getImei(0), "synthetic IMEI source");
        equal("310260123456789", manager.getSubscriberId(), "synthetic IMSI source");
        if (deniedReads == 0) throw new AssertionError("permission service was not reached");
        serviceReads = deniedReads = 0;
    }
    private static Object expected(Query query, Object original, JSONObject p) throws Exception {
        if (original instanceof Throwable || original == null || "".equals(original)) return original;
        String key = query.key;
        if (key.equals("conversion")) return original;
        int expectedSlot = 0;
        if (perSim) {
            if (query.method.getName().equals("getDeviceId") && query.args.length == 0) expectedSlot = 0;
            else if (query.args.length == 0) expectedSlot = ((TelephonyManager) query.receiver).getSubscriptionId() == 37 ? 0 :
                ((TelephonyManager) query.receiver).getSubscriptionId() == 42 ? 1 : -1;
            else if (java.util.Arrays.asList("getImei","getMeid","getDeviceId","getSimState","getNetworkCountryIso").contains(query.method.getName())) expectedSlot = (Integer) query.args[0];
            else expectedSlot = (Integer) query.args[0] == 37 ? 0 : (Integer) query.args[0] == 42 ? 1 : -1;
            p = testProfile(p, expectedSlot);
        }
        if (key.equals("device_id") && p.isNull(key)) {
            int kind = slotTypes[perSim ? (expectedSlot == 1 ? 1 : 0) : query.args.length == 0 || (Integer) query.args[0] == 0 ? 0 : 1];
            if (!p.isNull("phone_type")) kind = p.getInt("phone_type");
            String selected = kind == 1 ? "imei" : kind == 2 ? "meid" : "";
            return selected.isEmpty() || p.isNull(selected) ? original : p.getString(selected);
        }
        if (key.equals("sim_state") || key.equals("sim_card") || key.equals("sim_app")) {
            if (p.isNull("sim_state")) return original;
            int state = (Integer) original;
            if (state == 0 || state == 1 || state == 8 || state == 9) return original;
            int selected = p.getInt("sim_state");
            // Independent API-domain tables: legacy, card, application.
            int[] legacy = {0,1,2,3,4,5,6,7,8,9,5,11};
            int[] card = {0,1,11,11,11,11,11,11,8,9,11,11};
            int[] app = {0,0,2,3,4,6,6,7,0,0,10,11};
            return key.equals("sim_card") ? card[selected] : key.equals("sim_app") ? app[selected] : legacy[selected];
        }
        if (p.isNull(key)) return original;
        if (original instanceof Integer && (Integer) original == 0) return original;
        return p.get(key);
    }
    public static String run() throws Exception {
        JSONObject p = new JSONObject(System.getProperty("df.probe.profile"));
        for (int scenario = 0; scenario < MODES.length; scenario++) {
            mode = MODES[scenario];
            for (int i = 0; i < queries.size(); i++) {
                Query query = queries.get(i);
                equal(expected(query, baselines.get(scenario)[i], p), query.read(), mode + " " + query.label() + " #" + i);
            }
        }
        if (serviceReads == 0 || deniedReads == 0) throw new AssertionError("hooks bypassed original service checks");
        mode = "full";
        if (perSim) checkChangingMappings(p);
        for (int unknown : new int[]{0,3,-1,4}) equal(null, TelephonyViews.derivedDeviceId(unknown,"IMEI","MEID"), "unknown radio type");
        equal(null, TelephonyViews.derivedDeviceId(1,null,"MEID"), "missing IMEI");
        equal(null, TelephonyViews.derivedDeviceId(2,"IMEI",null), "missing MEID");
        return "PASS " + checks + " telephony checks; " + MODES.length + " original-service scenarios; permission/null/slot boundaries; per_sim=" + perSim;
    }

    private static JSONObject testProfile(JSONObject source, int slot) throws Exception {
        JSONObject result = new JSONObject(source.toString());
        JSONObject slots = source.optJSONObject("sim_slots"), override = slots == null ? null : slots.optJSONObject(Integer.toString(slot));
        if (override != null) for (java.util.Iterator<String> keys = override.keys(); keys.hasNext();) {
            String key = keys.next(); if (!override.isNull(key)) result.put(key, override.get(key));
        }
        return result;
    }
    private static Object fieldValue(JSONObject source, int slot, String field, Object original) throws Exception {
        JSONObject profile = testProfile(source, slot); return profile.isNull(field) ? original : profile.get(field);
    }
    private static void checkChangingMappings(JSONObject p) throws Exception {
        TelephonyManager dynamic = manager.createForSubscriptionId(Integer.MAX_VALUE);
        for (int n = 0; n < 20; n++) {
            defaultSubscription = n % 2 == 0 ? 42 : 37;
            activeData = defaultSubscription == 37 ? 42 : 37;
            defaultData = defaultSubscription;
            int mainSlot = defaultSubscription == 37 ? 0 : 1;
            int activeSlot = mainSlot == 0 ? 1 : 0;
            equal(fieldValue(p, mainSlot, "imei", "353333333333330"), dynamic.getImei(), "default subscription IMEI");
            equal(fieldValue(p, activeSlot, "network_type", 13), dynamic.getDataNetworkType(), "active data differs from default data");
            equal(fieldValue(p, mainSlot, "network_type", 13), dynamic.getVoiceNetworkType(), "default voice type");
            equal(fieldValue(p, mainSlot, "sim_operator", mainSlot == 0 ? "310260" : "23415"), dynamic.getSimOperator(), "default SIM operator");
        }
        defaultSubscription = defaultData = activeData = 37;
        reverseSlots = true;
        equal(fieldValue(p, 1, "imsi", "310260123456789"), manager.getSubscriberId(), "subscription remapped to slot one");
        equal(fieldValue(p, 0, "imei", "353333333333330"), manager.getImei(0), "explicit slot stays slot zero");
        reverseSlots = false; mappingUnavailable = true;
        equal(p.opt("imsi") == null ? "310260123456789" : p.get("imsi"), manager.getSubscriberId(), "failed mapping uses common only");
        mappingUnavailable = false;
        if (p.getJSONObject("sim_slots").has("0") || p.getJSONObject("sim_slots").has("1")) {
            changeMappingDuringRead = true;
            equal("310260123456789", manager.getSubscriberId(), "mapping changed inside original query preserves original");
            reverseSlots = false;
        }
        final Object first = fieldValue(p, 0, "imsi", "310260123456789"), second = fieldValue(p, 1, "imsi", "310260123456789");
        java.util.concurrent.atomic.AtomicReference<Throwable> error = new java.util.concurrent.atomic.AtomicReference<>();
        Thread[] threads = new Thread[4];
        for (int t = 0; t < threads.length; t++) {
            threads[t] = new Thread(() -> {
                try {
                    for (int n = 0; n < 50; n++) {
                        if (!Objects.equals(first, manager.getSubscriberId()) || !Objects.equals(second, manager.createForSubscriptionId(42).getSubscriberId()))
                            throw new AssertionError("concurrent per-slot identities mixed");
                    }
                } catch (Throwable failure) { error.compareAndSet(null, failure); }
            }); threads[t].start();
        }
        for (Thread thread : threads) thread.join();
        if (error.get() != null) throw new AssertionError("concurrent per-slot checks", error.get());
        checks += 400;
    }
}
