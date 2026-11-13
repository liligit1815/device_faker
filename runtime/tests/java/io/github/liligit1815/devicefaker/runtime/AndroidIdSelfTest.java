package io.github.liligit1815.devicefaker.runtime;

import android.content.ContentResolver;
import android.content.Context;
import android.content.ContextWrapper;
import android.os.Process;
import android.provider.Settings;
import java.lang.reflect.Constructor;
import java.lang.reflect.Field;
import java.lang.reflect.InvocationTargetException;
import java.lang.reflect.Method;
import java.util.ArrayList;
import java.util.Objects;
import java.util.concurrent.atomic.AtomicInteger;
import java.util.concurrent.atomic.AtomicReference;
import org.json.JSONObject;

/** Framework Settings entry points with a synthetic, process-local cache backend.
 * No actual settings provider is queried or modified by these checks. */
public final class AndroidIdSelfTest {
    private static final String REAL = "1020304050607080", OTHER = "8877665544332211";
    private static final SecurityException DENIED = new SecurityException("synthetic settings denial");
    private static final IllegalStateException UNAVAILABLE = new IllegalStateException("synthetic settings unavailable");
    private static final ThreadLocal<String> mode = ThreadLocal.withInitial(() -> "full");
    private static final ThreadLocal<Integer> reads = ThreadLocal.withInitial(() -> 0);
    private static final AtomicInteger checks = new AtomicInteger();
    private static final ArrayList<Query> queries = new ArrayList<>();
    private static final ArrayList<Object[]> baselines = new ArrayList<>();
    private static final ArrayList<int[]> baselineReads = new ArrayList<>();
    private static final String[] MODES = {"full", "null", "empty", "denied", "unavailable"};
    private static final int USER = Process.myUid() / 100000, OTHER_USER = USER + 10;
    private static Method direct, explicit;
    private static ContentResolver own, other, changing;
    private static ContextFixture changingContext;
    private static boolean failureMode;

    private static final class ContextFixture extends ContextWrapper {
        volatile int user;
        final boolean unavailable;
        ContextFixture(Context base, int user, boolean unavailable) { super(base); this.user = user; this.unavailable = unavailable; }
        // Hidden on the public compile classpath; overrides the runtime method.
        public int getUserId() { if (unavailable) throw UNAVAILABLE; return user; }
    }
    private static final class Query {
        final Method method;
        final Object[] args;
        final boolean mapped;
        Query(Method method, boolean mapped, Object... args) { this.method = method; this.args = args; this.mapped = mapped; }
        Object read() {
            try { return method.invoke(null, args); }
            catch (InvocationTargetException failure) { return failure.getCause(); }
            catch (ReflectiveOperationException failure) { throw new AssertionError(failure); }
        }
    }
    private static void equal(Object expected, Object actual, String label) {
        boolean matches = expected instanceof Throwable && actual instanceof Throwable
            ? expected == DENIED || expected == UNAVAILABLE ? expected == actual : expected.getClass() == actual.getClass()
            : Objects.equals(expected, actual);
        if (!matches) throw new AssertionError("Android ID " + label + " changed outcome");
        checks.incrementAndGet();
    }
    private static Object invoke(Method method, Object... args) throws Throwable {
        try { return method.invoke(null, args); }
        catch (InvocationTargetException failure) { throw failure.getCause(); }
    }

    public static void prepare() throws Exception {
        failureMode = "fail".equals(System.getenv("DF_ANDROID_ID_PROBE_MODE"));
        direct = Settings.Secure.class.getDeclaredMethod("getString", ContentResolver.class, String.class);
        explicit = Settings.Secure.class.getDeclaredMethod("getStringForUser", ContentResolver.class, String.class, int.class);
        direct.setAccessible(true); explicit.setAccessible(true);
        Class<?> activityThread = Class.forName("android.app.ActivityThread");
        Method current = activityThread.getDeclaredMethod("currentActivityThread"); current.setAccessible(true);
        Object thread = current.invoke(null);
        Method getContext = activityThread.getDeclaredMethod("getSystemContext"); getContext.setAccessible(true);
        Context base = (Context) getContext.invoke(thread);
        Constructor<?> ctor = Class.forName("android.app.ContextImpl$ApplicationContentResolver")
            .getDeclaredConstructor(Context.class, activityThread); ctor.setAccessible(true);
        own = (ContentResolver) ctor.newInstance(new ContextFixture(base, USER, false), thread);
        other = (ContentResolver) ctor.newInstance(new ContextFixture(base, OTHER_USER, false), thread);
        ContentResolver unresolved = (ContentResolver) ctor.newInstance(new ContextFixture(base, -2, false), thread);
        ContentResolver broken = (ContentResolver) ctor.newInstance(new ContextFixture(base, USER, true), thread);
        changingContext = new ContextFixture(base, USER, false);
        changing = (ContentResolver) ctor.newInstance(changingContext, thread);
        Field cacheField = Settings.Secure.class.getDeclaredField("sNameValueCache"); cacheField.setAccessible(true);
        Object cache = cacheField.get(null);
        Method backend = cache.getClass().getDeclaredMethod("getStringForUser", ContentResolver.class, String.class, int.class);
        equal(true, HookBridge.install(backend, call -> {
            if (call.receiver != cache) throw new AssertionError("unexpected settings cache; refusing real provider access");
            reads.set(reads.get() + 1);
            Objects.requireNonNull(call.args[0]);
            String state = mode.get();
            if (state.equals("denied")) throw DENIED;
            if (state.equals("unavailable")) throw UNAVAILABLE;
            if (state.equals("null")) return null;
            if (state.equals("empty")) return "";
            if (state.equals("change_scope") && call.args[0] == changing) changingContext.user = OTHER_USER;
            if (!Settings.Secure.ANDROID_ID.equals(call.args[1])) return "unchanged";
            return (Integer) call.args[2] == USER ? REAL : OTHER;
        }), "synthetic backend install");
        // Ensure the actual framework body reaches the controlled source before
        // product installation, even if boot-image callers inlined the cache.
        equal(true, HookBridge.deoptimize(direct), "direct caller deoptimization");
        equal(true, HookBridge.deoptimize(explicit), "explicit caller deoptimization");
        equal(REAL, direct.invoke(null, own, Settings.Secure.ANDROID_ID), "own synthetic source");
        equal(OTHER, direct.invoke(null, other, Settings.Secure.ANDROID_ID), "other-user synthetic source");
        equal(REAL, explicit.invoke(null, other, Settings.Secure.ANDROID_ID, USER), "explicit user selection");
        for (ContentResolver resolver : new ContentResolver[]{own, other, unresolved, broken, null}) {
            queries.add(new Query(direct, resolver == own, resolver, Settings.Secure.ANDROID_ID));
            for (int user : new int[]{USER, OTHER_USER, -1, -2, -3, Integer.MAX_VALUE})
                queries.add(new Query(explicit, resolver != null && user == USER, resolver, Settings.Secure.ANDROID_ID, user));
        }
        for (String key : new String[]{"df_test_setting", null, "ANDROID_ID", "android_id_extra"}) {
            queries.add(new Query(direct, false, own, key));
            queries.add(new Query(explicit, false, own, key, USER));
        }
        for (String state : MODES) {
            mode.set(state);
            Object[] values = new Object[queries.size()]; int[] counts = new int[queries.size()];
            for (int i = 0; i < values.length; i++) {
                reads.set(0); values[i] = queries.get(i).read(); counts[i] = reads.get();
            }
            baselines.add(values); baselineReads.add(counts);
        }
        mode.remove(); reads.remove();
        if (failureMode) equal(true, HookBridge.install(explicit, HookBridge.Invocation::original), "partial-install conflict fixture");
    }

    public static String run() throws Throwable {
        JSONObject profile = new JSONObject(System.getProperty("df.probe.profile"));
        String configured = profile.isNull("android_id") ? null : profile.getString("android_id");
        boolean active = configured != null && !failureMode;
        for (int scenario = 0; scenario < MODES.length; scenario++) {
            mode.set(MODES[scenario]);
            for (int i = 0; i < queries.size(); i++) {
                Query query = queries.get(i); Object expected = baselines.get(scenario)[i];
                if (active && query.mapped && expected instanceof String && !((String) expected).isEmpty()) expected = configured;
                reads.set(0);
                equal(expected, query.read(), MODES[scenario] + " query " + i);
                equal(baselineReads.get(scenario)[i], reads.get(), "original lookup count " + i);
            }
        }
        mode.set("change_scope"); changingContext.user = USER;
        equal(REAL, invoke(direct, changing, Settings.Secure.ANDROID_ID), "resolver user changed during lookup");
        equal(OTHER_USER, changingContext.user, "scope change fixture executed");
        changingContext.user = USER; mode.remove(); reads.remove();
        // A thrown original lookup must not leave nested-query suppression set.
        equal(active ? configured : REAL, invoke(direct, own, Settings.Secure.ANDROID_ID), "post-exception read");
        AtomicReference<Throwable> error = new AtomicReference<>();
        Thread[] workers = new Thread[4];
        for (int w = 0; w < workers.length; w++) {
            final int worker = w;
            workers[w] = new Thread(() -> {
                try {
                    for (int n = 0; n < 100; n++) {
                        boolean denied = (n + worker) % 3 == 0;
                        mode.set(denied ? "denied" : "full"); reads.set(0);
                        Query ownQuery = new Query(direct, true, own, Settings.Secure.ANDROID_ID);
                        equal(denied ? DENIED : active ? configured : REAL, ownQuery.read(), "concurrent own-user read");
                        equal(1, reads.get(), "concurrent original called once");
                        mode.set("full");
                        equal(OTHER, invoke(direct, other, Settings.Secure.ANDROID_ID), "concurrent cross-user read");
                    }
                } catch (Throwable failure) { error.compareAndSet(null, failure); }
                finally { mode.remove(); reads.remove(); }
            }, "df-android-id-" + w);
            workers[w].start();
        }
        for (Thread worker : workers) worker.join();
        if (error.get() != null) throw error.get();
        return "PASS " + checks.get() + " Android ID checks; mode=" + (failureMode ? "fail" : configured == null ? "unconfigured" : "configured")
            + "; 5 original-result scenarios; own/cross-user/resolver boundaries; 400 concurrent cycles";
    }
}
