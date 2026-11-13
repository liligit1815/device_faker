package io.github.liligit1815.devicefaker.runtime;

import android.graphics.Bitmap;
import android.os.Parcel;
import android.telephony.SubscriptionInfo;
import java.lang.reflect.Array;
import java.lang.reflect.Constructor;
import java.lang.reflect.Field;
import java.util.Objects;
import java.util.concurrent.atomic.AtomicInteger;
import java.util.concurrent.atomic.AtomicReference;
import org.json.JSONObject;

public final class SubscriptionSelfTest {
    private static final AtomicInteger checks = new AtomicInteger();
    private static void equal(Object expected, Object actual) {
        int check = checks.incrementAndGet();
        if (!Objects.deepEquals(expected, actual)) throw new AssertionError("subscription check " + check + " failed");
    }
    private static Field field(String name) throws Exception {
        Field field = SubscriptionInfo.class.getDeclaredField(name); field.setAccessible(true); return field;
    }
    private static Object raw(SubscriptionInfo value, String name) throws Exception { return field(name).get(value); }
    public static void prepare() throws Exception {
        if ("fail".equals(System.getenv("DF_SUBSCRIPTION_PROBE_MODE"))) {
            // Reserve a late method so product installation fails after some
            // getter hooks were installed, exercising their disabled gate.
            equal(true, HookBridge.install(SubscriptionInfo.class.getDeclaredMethod("toString"), HookBridge.Invocation::original));
        }
    }
    private static SubscriptionInfo fixture(boolean esim, boolean emptyCard, int id) throws Exception {
        SubscriptionInfo value;
        try {
            Class<?> type = Class.forName("android.telephony.SubscriptionInfo$Builder");
            Constructor<?> ctor = type.getDeclaredConstructor(); ctor.setAccessible(true);
            java.lang.reflect.Method build = type.getDeclaredMethod("build"); build.setAccessible(true);
            value = (SubscriptionInfo) build.invoke(ctor.newInstance());
            field("mId").setInt(value, id); field("mIccId").set(value, "89123456789012345678");
            field("mSimSlotIndex").setInt(value, 1); field("mDisplayName").set(value, "User SIM label");
            field("mCarrierName").set(value, "Original subscription provider"); field("mIconTint").setInt(value, 0x123456);
            field("mNumber").set(value, "+15551234567"); field("mDataRoaming").setInt(value, 1);
            field("mMcc").set(value, "310"); field("mMnc").set(value, "260"); field("mCountryIso").set(value, "de");
            field("mIsEmbedded").setBoolean(value, esim);
            field("mCardString").set(value, emptyCard ? "" : esim ? "89049032000000000000000000000001" : "89123456789012345678");
        } catch (ClassNotFoundException older) {
        Class<?> rules = Array.newInstance(Class.forName("android.telephony.UiccAccessRule"), 0).getClass();
        Constructor<?> ctor = SubscriptionInfo.class.getDeclaredConstructor(int.class, String.class, int.class,
            CharSequence.class, CharSequence.class, int.class, int.class, String.class, int.class,
            Bitmap.class, String.class, String.class, String.class, boolean.class, rules, String.class);
        ctor.setAccessible(true);
        value = (SubscriptionInfo) ctor.newInstance(id, "89123456789012345678", 1,
            "User SIM label", "Original subscription provider", 0, 0x123456, "+15551234567", 1,
            null, "310", "260", "de", esim, null, emptyCard ? "" : esim ? "89049032000000000000000000000001" : "89123456789012345678");
        }
        field("mEhplmns").set(value, new String[]{"310260", "310999"});
        field("mHplmns").set(value, new String[]{"310260"});
        return value;
    }
    private static SubscriptionInfo roundTrip(SubscriptionInfo value) {
        Parcel parcel = Parcel.obtain();
        try { value.writeToParcel(parcel, 0); parcel.setDataPosition(0); return SubscriptionInfo.CREATOR.createFromParcel(parcel); }
        finally { parcel.recycle(); }
    }
    private static String configured(JSONObject p, String key, String real, boolean enabled) throws Exception {
        return enabled && !p.isNull(key) ? p.getString(key) : real;
    }
    public static String run() throws Exception {
        String mode = System.getenv("DF_SUBSCRIPTION_PROBE_MODE");
        JSONObject p = new JSONObject(System.getProperty("df.probe.profile"));
        JSONObject configuredSlots = p.optJSONObject("sim_slots");
        if (configuredSlots != null) {
            checkSlots(p, configuredSlots);
            p = slotProfile(p, configuredSlots, 1);
        }
        boolean enabled = !"fail".equals(mode);
        String iccid = configured(p, "sim_serial", "89123456789012345678", enabled);
        String number = configured(p, "phone_number", "+15551234567", enabled);
        String operator = configured(p, "sim_operator", "310260", enabled);
        String name = configured(p, "sim_operator_name", "Original subscription provider", enabled);
        String country = configured(p, "sim_country_iso", "de", enabled);
        for (String missing : new String[]{"", null}) {
            SubscriptionInfo redacted = fixture(false, true, 37);
            for (String field : new String[]{"mIccId", "mNumber", "mMcc", "mMnc", "mCarrierName", "mCountryIso"}) field(field).set(redacted, missing);
            equal(missing, redacted.getIccId()); equal(missing, redacted.getNumber());
            equal(missing, redacted.getMccString()); equal(missing, redacted.getMncString());
            equal(missing, redacted.getCarrierName()); equal(missing, redacted.getCountryIso());
            SubscriptionInfo decoded = roundTrip(redacted);
            // Parcel constructors may normalize null strings; compare to the
            // platform's own normalized object, never allow a configured value.
            for (String field : new String[]{"mIccId", "mNumber", "mMcc", "mMnc", "mCarrierName", "mCountryIso"}) {
                Object raw = raw(decoded, field);
                equal(true, raw == null || raw.toString().isEmpty());
            }
            equal(true, redacted.equals(redacted));
        }
        for (boolean esim : new boolean[]{false, true}) for (boolean empty : new boolean[]{false, true}) {
            SubscriptionInfo source = fixture(esim, empty, 37);
            String originalCard = (String) raw(source, "mCardString");
            String card = !esim && !empty ? iccid : originalCard;
            equal(iccid, source.getIccId()); equal(number, source.getNumber());
            equal(operator.substring(0, 3), source.getMccString()); equal(operator.substring(3), source.getMncString());
            equal(Integer.parseInt(operator.substring(0, 3)), source.getMcc()); equal(Integer.parseInt(operator.substring(3)), source.getMnc());
            equal(name, source.getCarrierName()); equal(country, source.getCountryIso());
            equal(card, SubscriptionInfo.class.getDeclaredMethod("getCardString").invoke(source));
            equal(37, source.getSubscriptionId()); equal(1, source.getSimSlotIndex());
            equal("User SIM label", source.getDisplayName()); equal(esim, source.isEmbedded());
            equal(true, source.toString().contains(name));
            if (!name.equals("Original subscription provider")) equal(false, source.toString().contains("Original subscription provider"));
            equal(true, source.equals(source)); equal(false, source.equals(null)); equal(false, source.equals("unrelated"));
            SubscriptionInfo decoded = roundTrip(source);
            // Check raw serialized fields; getter hooks cannot conceal a bad parcel.
            equal(iccid, raw(decoded, "mIccId")); equal(number, raw(decoded, "mNumber"));
            equal(operator.substring(0, 3), raw(decoded, "mMcc")); equal(operator.substring(3), raw(decoded, "mMnc"));
            equal(name, raw(decoded, "mCarrierName")); equal(country, raw(decoded, "mCountryIso"));
            equal(card, raw(decoded, "mCardString"));
            equal(raw(source, "mEhplmns"), raw(decoded, "mEhplmns")); equal(raw(source, "mHplmns"), raw(decoded, "mHplmns"));
            equal(source.getSubscriptionId(), decoded.getSubscriptionId()); equal(source.getSimSlotIndex(), decoded.getSimSlotIndex());
            equal(source.getIconTint(), decoded.getIconTint()); equal(source.getDataRoaming(), decoded.getDataRoaming());
            equal(true, source.equals(decoded)); equal(true, decoded.equals(source)); equal(source.hashCode(), decoded.hashCode());
            equal(false, source.equals(fixture(esim, empty, 38))); // IDs/slot topology are not overwritten.
            // Caller-owned fields must remain untouched even after hash/parcel/toString.
            equal("89123456789012345678", raw(source, "mIccId")); equal("+15551234567", raw(source, "mNumber"));
            equal("310", raw(source, "mMcc")); equal("260", raw(source, "mMnc")); equal("de", raw(source, "mCountryIso"));
            equal("Original subscription provider", raw(source, "mCarrierName")); equal(originalCard, raw(source, "mCardString"));
            equal(new String[]{"310260", "310999"}, raw(source, "mEhplmns"));
        }
        SubscriptionInfo shared = fixture(false, false, 37);
        AtomicReference<Throwable> error = new AtomicReference<>();
        Thread[] workers = new Thread[4];
        for (int i = 0; i < workers.length; i++) {
            workers[i] = new Thread(() -> {
                try {
                    for (int n = 0; n < 50; n++) {
                        equal(iccid, shared.getIccId()); equal(number, shared.getNumber());
                        SubscriptionInfo decoded = roundTrip(shared);
                        equal(iccid, raw(decoded, "mIccId")); equal(true, shared.equals(decoded));
                        equal(shared.hashCode(), decoded.hashCode());
                        equal("89123456789012345678", raw(shared, "mIccId"));
                    }
                } catch (Throwable failure) { error.compareAndSet(null, failure); }
            });
            workers[i].start();
        }
        for (Thread worker : workers) worker.join();
        if (error.get() != null) throw new AssertionError("concurrent subscription views", error.get());
        return "PASS " + checks.get() + " subscription checks; mode=" + mode + "; 200 concurrent parcel/read cycles";
    }

    private static JSONObject slotProfile(JSONObject common, JSONObject slots, int slot) throws Exception {
        JSONObject result = new JSONObject(common.toString()), row = slots.optJSONObject(Integer.toString(slot));
        if (row != null) for (java.util.Iterator<String> keys = row.keys(); keys.hasNext();) {
            String key = keys.next(); if (!row.isNull(key)) result.put(key, row.get(key));
        }
        return result;
    }
    private static void checkSlots(JSONObject common, JSONObject slots) throws Exception {
        for (int slot : new int[]{-1,0,1,2,7}) for (boolean esim : new boolean[]{false,true}) {
            SubscriptionInfo source = fixture(esim, false, slot == 0 ? 37 : 42);
            field("mSimSlotIndex").setInt(source, slot);
            JSONObject selected = slotProfile(common, slots, slot);
            boolean enabled = !"fail".equals(System.getenv("DF_SUBSCRIPTION_PROBE_MODE"));
            String iccid = configured(selected, "sim_serial", "89123456789012345678", enabled);
            String number = configured(selected, "phone_number", "+15551234567", enabled);
            String operator = configured(selected, "sim_operator", "310260", enabled);
            String carrier = configured(selected, "sim_operator_name", "Original subscription provider", enabled);
            equal(iccid, source.getIccId()); equal(number, source.getNumber());
            equal(operator.substring(0,3), source.getMccString()); equal(operator.substring(3), source.getMncString());
            equal(carrier, source.getCarrierName());
            SubscriptionInfo decoded = roundTrip(source);
            equal(iccid, raw(decoded, "mIccId")); equal(number, raw(decoded, "mNumber"));
            equal(source.getSubscriptionId(), decoded.getSubscriptionId()); equal(slot, decoded.getSimSlotIndex());
            equal(source.hashCode(), decoded.hashCode()); equal(true, source.equals(decoded));
            equal("89123456789012345678", raw(source, "mIccId"));
            equal(esim ? "89049032000000000000000000000001" : iccid, raw(decoded, "mCardString"));
        }
    }
}
