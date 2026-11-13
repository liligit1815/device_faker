package io.github.liligit1815.devicefaker.runtime;

import android.telephony.TelephonyManager;
import android.telephony.SubscriptionManager;
import java.lang.reflect.Method;
import org.json.JSONObject;

/** Views of existing subscriptions, with optional overrides for individual logical slots. */
final class TelephonyViews {
    private static final class Gate { volatile boolean enabled; }
    // Framework entry points call each other. A backup must observe the real
    // result all the way down, not another already-substituted public getter.
    private static final ThreadLocal<Boolean> readingOriginal = new ThreadLocal<>();

    static boolean readingOriginal() { return Boolean.TRUE.equals(readingOriginal.get()); }

    private static Object original(HookBridge.Invocation call) throws Throwable {
        readingOriginal.set(true);
        try { return call.original(); }
        finally { readingOriginal.remove(); }
    }

    static boolean hasText(Object value) { return value instanceof CharSequence && ((CharSequence) value).length() != 0; }

    static Object replace(HookBridge.Invocation call, TelephonyProfiles profiles, String key, String method) throws Throwable {
        if (readingOriginal()) return call.original();
        JSONObject selected = profiles.select(method, call);
        Object result = original(call); // Permissions, validation and errors belong to Android.
        if (selected != profiles.select(method, call)) return result;
        if (selected.isNull(key)) return result;
        Object value = selected.get(key);
        if (value instanceof String) return hasText(result) ? value : result;
        int number = (Integer) result;
        // NONE/UNKNOWN and vendor sentinel values are not an available radio.
        return number > 0 && number <= (key.equals("phone_type") ? 3 : 21) ? value : result;
    }

    static Object deviceId(HookBridge.Invocation call, TelephonyProfiles profiles) throws Throwable {
        if (readingOriginal()) return call.original();
        JSONObject selected = profiles.select("getDeviceId", call);
        Object result = original(call);
        if (!hasText(result)) return result;
        if (selected != profiles.select("getDeviceId", call)) return result;
        if (!selected.isNull("device_id")) return selected.getString("device_id");
        String imei = selected.isNull("imei") ? null : selected.getString("imei");
        String meid = selected.isNull("meid") ? null : selected.getString("meid");
        Integer configuredType = selected.isNull("phone_type") ? null : selected.getInt("phone_type");
        int kind;
        readingOriginal.set(true);
        try {
            kind = slotPhoneType((TelephonyManager) call.receiver, call.args.length == 1 ? (Integer) call.args[0] : 0);
        } catch (ReflectiveOperationException | RuntimeException unavailable) {
            return result; // An OEM without slot-specific type discovery is not a default-SIM match.
        } finally { readingOriginal.remove(); }
        if (selected != profiles.select("getDeviceId", call)) return result;
        if (kind != TelephonyManager.PHONE_TYPE_GSM && kind != TelephonyManager.PHONE_TYPE_CDMA) return result;
        if (configuredType != null) kind = configuredType;
        String replacement = derivedDeviceId(kind, imei, meid);
        return replacement == null ? result : replacement;
    }

    private static int slotPhoneType(TelephonyManager manager, int slot) throws ReflectiveOperationException {
        if (slot < 0) return TelephonyManager.PHONE_TYPE_NONE;
        try {
            Method type = PlatformReflection.method(TelephonyManager.class, "getCurrentPhoneTypeForSlot", int.class);
            type.setAccessible(true);
            return (Integer) type.invoke(manager, slot);
        } catch (NoSuchMethodException olderLayout) {
            // Older/OEM frameworks expose a subscription-based query only.
            // Resolve the logical slot explicitly; its numeric index is not a subId.
            Method mapping;
            try { mapping = PlatformReflection.method(SubscriptionManager.class, "getSubscriptionId", int.class); }
            catch (NoSuchMethodException older) { mapping = PlatformReflection.method(SubscriptionManager.class, "getSubId", int.class); }
            mapping.setAccessible(true);
            Object mapped = mapping.invoke(null, slot);
            int subId;
            if (mapped instanceof Integer) subId = (Integer) mapped;
            else if (mapped instanceof int[] && ((int[]) mapped).length == 1) subId = ((int[]) mapped)[0];
            else return TelephonyManager.PHONE_TYPE_NONE;
            if (subId < 0) return TelephonyManager.PHONE_TYPE_NONE;
            Method type = PlatformReflection.method(TelephonyManager.class, "getCurrentPhoneType", int.class);
            type.setAccessible(true);
            return (Integer) type.invoke(manager, subId);
        }
    }

    static boolean supportedGetter(Method method) {
        Class<?>[] parameters = method.getParameterTypes();
        // getPhoneType(int) is a static network-mode conversion, not a device getter.
        if (method.getName().equals("getPhoneType")) return parameters.length == 0;
        if (parameters.length == 0) return true;
        if (parameters.length == 1 && parameters[0] == int.class) return true;
        return method.getDeclaringClass().getName().equals("android.telephony.SubscriptionManager") &&
            method.getName().equals("getPhoneNumber") && parameters.length == 2 &&
            parameters[0] == int.class && parameters[1] == int.class;
    }

    static String derivedDeviceId(int phoneType, String imei, String meid) {
        if (phoneType == TelephonyManager.PHONE_TYPE_GSM) return imei;
        if (phoneType == TelephonyManager.PHONE_TYPE_CDMA) return meid;
        return null;
    }

    static boolean installSim(TelephonyProfiles profiles) {
        if (!profiles.has("sim_state")) return true;
        try {
            Gate gate = new Gate();
            // Hook the public views explicitly: boot-image callers can inline
            // their private conversion helpers. Do not replace slot/port discovery.
            for (String name : new String[]{"getSimState", "getSimCardState", "getSimApplicationState"}) {
                int count = 0;
                for (Method method : PlatformReflection.methods(TelephonyManager.class)) {
                    if (!name.equals(method.getName()) || method.getReturnType() != int.class) continue;
                    Class<?>[] parameters = method.getParameterTypes();
                    // Default card/application state is safe to map here. Physical
                    // slot/port overloads keep framework validation and permissions.
                    if (parameters.length != 0 && (!name.equals("getSimState") || parameters.length != 1 || parameters[0] != int.class)) continue;
                    if (!HookBridge.install(method, call -> {
                        if (!gate.enabled || readingOriginal()) return call.original();
                        JSONObject selected = profiles.select(name, call);
                        int original = (Integer) original(call);
                        if ((call.args.length > 0 && (Integer) call.args[0] < 0) ||
                            original == 0 || original == 1 || original == 8 || original == 9 || original < 0 || original > 11) return original;
                        if (selected != profiles.select(name, call)) return original;
                        if (selected.isNull("sim_state")) return original;
                        int state = selected.getInt("sim_state");
                        if (name.equals("getSimState")) return state == 10 ? 5 : state;
                        if (name.equals("getSimCardState")) return state == 0 || state == 1 || state == 8 || state == 9 ? state : 11;
                        return state == 0 || state == 1 || state == 8 || state == 9 ? 0 : state == 5 ? 6 : state;
                    })) return false;
                    count++;
                }
                if (count == 0) return false;
            }
            gate.enabled = true;
            return true;
        } catch (Throwable failure) { return false; }
    }
}
