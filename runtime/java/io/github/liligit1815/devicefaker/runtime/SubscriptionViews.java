package io.github.liligit1815.devicefaker.runtime;

import android.graphics.Bitmap;
import android.os.Parcel;
import android.telephony.SubscriptionInfo;
import java.lang.reflect.Array;
import java.lang.reflect.Constructor;
import java.lang.reflect.Field;
import java.lang.reflect.Method;
import java.lang.reflect.Modifier;
import java.util.ArrayList;
import java.util.LinkedHashMap;
import org.json.JSONObject;

/** Per-process views of existing subscriptions; no invented cards or service privileges. */
final class SubscriptionViews {
    static final String[] KEYS = {"sim_serial", "phone_number", "sim_operator", "sim_operator_name", "sim_country_iso"};
    private final Constructor<?> copier;
    private final Method build;
    private final ArrayList<Field> fields = new ArrayList<>();
    private final LinkedHashMap<Field, String> overrides = new LinkedHashMap<>();
    private final TelephonyProfiles profiles;
    private final ArrayList<Method> methods = new ArrayList<>();
    private Field cardString;
    private volatile boolean enabled;

    private SubscriptionViews(TelephonyProfiles p) throws Exception {
        profiles = p;
        Class<SubscriptionInfo> type = SubscriptionInfo.class;
        Constructor<?> copy;
        Method finish = null;
        try { copy = PlatformReflection.constructor(type, type); }
        catch (NoSuchMethodException newer) {
            Class<?> builder = Class.forName("android.telephony.SubscriptionInfo$Builder");
            copy = PlatformReflection.constructor(builder, type);
            finish = PlatformReflection.method(builder, "build"); finish.setAccessible(true);
        }
        copy.setAccessible(true); copier = copy; build = finish;
        // Older framework copy constructors omit some PLMN arrays; retain all
        // instance fields, including OEM extras. No shared mutable field is edited.
        for (Field field : PlatformReflection.fields(type)) {
            if (Modifier.isStatic(field.getModifiers())) continue;
            field.setAccessible(true); fields.add(field);
        }
        if (p.has("sim_serial")) {
            put("mIccId", String.class, "sim_serial");
            cardString = field("mCardString", String.class);
            add("getIccId"); add("getCardString");
        }
        if (p.has("phone_number")) { put("mNumber", String.class, "phone_number"); add("getNumber"); }
        if (p.has("sim_operator")) {
            put("mMcc", String.class, "sim_operator");
            put("mMnc", String.class, "sim_operator");
            for (String name : new String[]{"getMcc", "getMnc", "getMccString", "getMncString"}) add(name);
        }
        if (p.has("sim_operator_name")) { put("mCarrierName", CharSequence.class, "sim_operator_name"); add("getCarrierName"); }
        if (p.has("sim_country_iso")) { put("mCountryIso", String.class, "sim_country_iso"); add("getCountryIso"); }
        add("toString"); add("hashCode");
        methods.add(PlatformReflection.method(type, "equals", Object.class));
        methods.add(PlatformReflection.method(type, "writeToParcel", Parcel.class, int.class));
    }

    private static Field field(String name, Class<?> type) throws Exception {
        Field field = PlatformReflection.field(SubscriptionInfo.class, name);
        if (field.getType() != type) throw new NoSuchFieldException(name + " changed type");
        field.setAccessible(true); return field;
    }
    private void put(String name, Class<?> type, String key) throws Exception { overrides.put(field(name, type), key); }
    private void add(String name) throws Exception { methods.add(PlatformReflection.method(SubscriptionInfo.class, name)); }

    private SubscriptionInfo copy(SubscriptionInfo source) throws Exception {
        JSONObject selected = profiles.forSlot(source.getSimSlotIndex());
        Object copy = copier.newInstance(source);
        SubscriptionInfo result = (SubscriptionInfo) (build == null ? copy : build.invoke(copy));
        for (Field field : fields) field.set(result, field.get(source));
        for (java.util.Map.Entry<Field, String> item : overrides.entrySet()) {
            // A returned subscription can have individual fields stripped by the
            // service. Do not turn a hidden/unknown field into a readable value.
            if (!selected.isNull(item.getValue()) && TelephonyViews.hasText(item.getKey().get(source))) {
                String value = selected.getString(item.getValue());
                if (item.getKey().getName().equals("mMcc")) value = value.substring(0, 3);
                if (item.getKey().getName().equals("mMnc")) value = value.substring(3);
                item.getKey().set(result, value);
            }
        }
        // getCardString is ICCID for pSIM, EID for eSIM. Keep a redacted/unknown
        // card string empty, and never substitute an ICCID into an eSIM's EID.
        if (!selected.isNull("sim_serial") && !source.isEmbedded()) {
            String original = (String) cardString.get(source);
            if (original != null && !original.isEmpty()) cardString.set(result, selected.getString("sim_serial"));
        }
        return result;
    }

    private static SubscriptionInfo sample() throws Exception {
        try {
            Class<?> builder = Class.forName("android.telephony.SubscriptionInfo$Builder");
            Constructor<?> ctor = PlatformReflection.constructor(builder); ctor.setAccessible(true);
            Method build = PlatformReflection.method(builder, "build"); build.setAccessible(true);
            return (SubscriptionInfo) build.invoke(ctor.newInstance());
        } catch (ClassNotFoundException | NoSuchMethodException older) {
            // Android 12/13 use constructors; newer builds may remove the
            // obsolete multi-argument constructor entirely.
        }
        Class<?> rules = Array.newInstance(Class.forName("android.telephony.UiccAccessRule"), 0).getClass();
        Constructor<?> ctor = PlatformReflection.constructor(SubscriptionInfo.class, int.class, String.class, int.class,
            CharSequence.class, CharSequence.class, int.class, int.class, String.class, int.class,
            Bitmap.class, String.class, String.class, String.class, boolean.class, rules, String.class);
        ctor.setAccessible(true);
        return (SubscriptionInfo) ctor.newInstance(-1, "", -1, "", "", 0, 0, "", 0, null, null, null, "", false, null, "");
    }

    static boolean hasProfile(TelephonyProfiles p) {
        for (String key : KEYS) if (p.has(key)) return true;
        return false;
    }
    static boolean install(TelephonyProfiles p) {
        if (!hasProfile(p)) return true;
        try {
            SubscriptionViews view = new SubscriptionViews(p);
            view.copy(sample()); // Fail before installing if the copy layout is incompatible.
            for (Method method : view.methods) {
                if (!HookBridge.install(method, call -> {
                    if (!view.enabled || call.receiver.getClass() != SubscriptionInfo.class) return call.original();
                    // Keep the framework's identity fast path. Two independent
                    // copies can turn x.equals(x) into a nullable-field comparison.
                    if (method.getName().equals("equals") && call.args[0] == call.receiver) return call.original();
                    SubscriptionInfo receiver = view.copy((SubscriptionInfo) call.receiver);
                    if (!method.getName().equals("equals")) return call.originalOn(receiver);
                    Object other = call.args[0];
                    if (other != null && other.getClass() == SubscriptionInfo.class) call.args[0] = view.copy((SubscriptionInfo) other);
                    try { return call.originalOn(receiver); }
                    finally { call.args[0] = other; }
                })) {
                    android.util.Log.w("DeviceFakerRuntime", "SubscriptionInfo method unavailable: " + method.getName());
                    return false;
                }
            }
            view.enabled = true;
            return true;
        } catch (Throwable failure) {
            android.util.Log.w("DeviceFakerRuntime", "SubscriptionInfo layout unavailable: " + failure.getClass().getSimpleName());
            return false;
        }
    }
}
