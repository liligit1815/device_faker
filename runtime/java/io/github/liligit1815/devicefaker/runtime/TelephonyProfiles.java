package io.github.liligit1815.devicefaker.runtime;

import android.telephony.SubscriptionManager;
import android.telephony.TelephonyManager;
import java.lang.reflect.Field;
import java.lang.reflect.Method;
import java.util.Iterator;
import org.json.JSONObject;

/** Immutable logical-slot overrides, resolved through the framework's real subscription mapping. */
final class TelephonyProfiles {
    static final String[] KEYS = {"imei", "meid", "imsi", "phone_number", "device_id", "sim_serial",
        "sim_operator", "sim_operator_name", "sim_country_iso", "sim_state", "network_operator",
        "network_operator_name", "network_country_iso", "network_type", "phone_type"};
    private final JSONObject common;
    private final JSONObject[] slots = new JSONObject[8];
    private final boolean hasSlots;
    private final Field subscription;
    private final Method slotForSubscription;

    TelephonyProfiles(JSONObject source) throws Exception {
        common = new JSONObject();
        for (String key : KEYS) if (!source.isNull(key)) common.put(key, source.get(key));
        JSONObject configured = source.optJSONObject("sim_slots");
        hasSlots = configured != null && configured.length() != 0;
        if (hasSlots) {
            Field sub = null; Method mapping = null;
            try {
                sub = PlatformReflection.field(TelephonyManager.class, "mSubId"); sub.setAccessible(true);
                mapping = PlatformReflection.method(SubscriptionManager.class, "getSlotIndex", int.class); mapping.setAccessible(true);
            } catch (ReflectiveOperationException unavailable) {
                android.util.Log.w("DeviceFakerRuntime", "Per-SIM subscription mapping unavailable");
            }
            subscription = sub; slotForSubscription = mapping;
            for (Iterator<String> keys = configured.keys(); keys.hasNext();) {
                String key = keys.next();
                if (!key.matches("[0-7]")) throw new IllegalArgumentException("Invalid logical SIM slot");
                JSONObject merged = new JSONObject(common.toString());
                JSONObject override = configured.getJSONObject(key);
                for (String field : KEYS) if (!override.isNull(field)) merged.put(field, override.get(field));
                slots[Integer.parseInt(key)] = merged;
            }
        } else { subscription = null; slotForSubscription = null; }
    }

    boolean has(String key) {
        if (!common.isNull(key)) return true;
        for (JSONObject slot : slots) if (slot != null && !slot.isNull(key)) return true;
        return false;
    }
    boolean hasSlots() { return hasSlots; }
    boolean mappingAvailable() { return !hasSlots || (subscription != null && slotForSubscription != null); }
    JSONObject forSlot(int slot) {
        return slot >= 0 && slot < slots.length && slots[slot] != null ? slots[slot] : common;
    }
    private int slot(int subId) throws Exception {
        if (subId < 0 || subId == Integer.MAX_VALUE) return -1;
        return (Integer) slotForSubscription.invoke(null, subId);
    }
    static boolean slotArgument(String method) {
        return method.equals("getImei") || method.equals("getMeid") || method.equals("getDeviceId") ||
            method.equals("getSimState") || method.equals("getNetworkCountryIso");
    }
    private static boolean usable(int id) { return id >= 0 && id != Integer.MAX_VALUE; }

    JSONObject select(String method, HookBridge.Invocation call) {
        if (!hasSlots) return common;
        try {
            // The deprecated no-argument Binder request carries no subscription
            // ID. AOSP serves phone 0 even on a manager bound to another SIM.
            if (method.equals("getDeviceId") && call.args.length == 0) return forSlot(0);
            if (call.args.length > 0 && call.args[0] instanceof Integer) {
                int id = (Integer) call.args[0];
                return forSlot(slotArgument(method) ? id : slot(id));
            }
            TelephonyManager manager = (TelephonyManager) call.receiver;
            int subId = subscription.getInt(manager);
            if (!usable(subId)) {
                if (method.equals("getNetworkType") || method.equals("getDataNetworkType")) {
                    subId = SubscriptionManager.getActiveDataSubscriptionId();
                } else if (method.equals("getSimOperator")) {
                    subId = SubscriptionManager.getDefaultDataSubscriptionId();
                    if (!usable(subId)) subId = SubscriptionManager.getDefaultSmsSubscriptionId();
                    if (!usable(subId)) subId = SubscriptionManager.getDefaultVoiceSubscriptionId();
                    if (!usable(subId)) subId = SubscriptionManager.getDefaultSubscriptionId();
                } else subId = manager.getSubscriptionId();
            }
            return forSlot(slot(subId));
        } catch (Exception unavailable) {
            // Do not guess a slot from a subscription ID or leak another card's overrides.
            return common;
        }
    }
}
