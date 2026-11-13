package io.github.liligit1815.devicefaker.runtime;

import android.location.Location;
import dalvik.system.InMemoryDexClassLoader;
import java.lang.reflect.Method;
import java.lang.reflect.Field;
import java.lang.reflect.Modifier;
import java.lang.ref.WeakReference;
import java.nio.ByteBuffer;
import java.util.ArrayList;
import java.util.concurrent.ConcurrentHashMap;
import java.util.function.Function;
import org.json.JSONObject;

/** Discover SDK classes without placing Google classes in the boot/runtime loader. */
final class GoogleLocationViews {
    private static final String SERVICES = "com.google.android.gms.location.LocationServices";
    private static final String CLIENT = "com.google.android.gms.location.FusedLocationProviderClient";
    private static final ThreadLocal<Boolean> discovering = new ThreadLocal<>();
    private static final ConcurrentHashMap<Class<?>, Entry> entries = new ConcurrentHashMap<>();
    private static final ArrayList<WeakReference<ClassLoader>> inspected = new ArrayList<>();
    private static volatile boolean loaderLimitReached;
    private static final class Entry {
        volatile String state = "installing";
        volatile boolean enabled;
        Method adapterStatus;
    }
    private static LocationViews view;
    private static volatile boolean watching;

    static boolean install(JSONObject profile) {
        try {
            view = new LocationViews(profile);
            Class<?> apk = Class.forName("android.app.LoadedApk");
            Method getLoader = PlatformReflection.method(apk, "getClassLoader");
            Class<?> base = Class.forName("dalvik.system.BaseDexClassLoader");
            Method extend = PlatformReflection.method(base, "addDexPath", String.class, boolean.class);
            Method report = PlatformReflection.method(base, "reportClassLoaderChain");
            Class<?> paths = Class.forName("dalvik.system.DexPathList");
            Method buffers = PlatformReflection.method(paths, "initByteBufferDexPath", ByteBuffer[].class);
            Field context = PlatformReflection.field(paths, "definingContext"); context.setAccessible(true);
            if (getLoader.getReturnType() != ClassLoader.class || extend.getReturnType() != void.class
                || report.getReturnType() != void.class || buffers.getReturnType() != void.class
                || context.getType() != ClassLoader.class) return false;
            if (!HookBridge.install(getLoader, call -> {
                Object original = call.original();
                if (watching && original instanceof ClassLoader) inspect((ClassLoader) original, false);
                return original;
            })) return false;
            if (!HookBridge.install(extend, call -> {
                Object original = call.original();
                if (watching) inspect((ClassLoader) call.receiver, true);
                return original;
            })) return false;
            if (!HookBridge.install(report, call -> {
                Object original = call.original();
                if (watching) inspect((ClassLoader) call.receiver, true);
                return original;
            })) return false;
            if (!HookBridge.install(buffers, call -> {
                Object original = call.original();
                // Native ART resolution may skip Java findClass entirely. Inspect
                // the initialized path before an in-memory loader reaches its caller.
                if (watching) {
                    try { inspect((ClassLoader) context.get(call.receiver), true); }
                    catch (Throwable failure) { /* Preserve the completed constructor. */ }
                }
                return original;
            })) return false;
            watching = true;
            inspect(Thread.currentThread().getContextClassLoader(), false);
            return true;
        } catch (Throwable failure) { return false; }
    }
    private static void inspect(ClassLoader loader, boolean changed) {
        if (loader == null || Boolean.TRUE.equals(discovering.get())) return;
        synchronized (inspected) {
            for (java.util.Iterator<WeakReference<ClassLoader>> it = inspected.iterator(); it.hasNext();) {
                ClassLoader value = it.next().get();
                if (value == null) { it.remove(); continue; }
                if (value == loader) {
                    if (!changed) return;
                    it.remove();
                }
            }
            if (inspected.size() < 512) inspected.add(new WeakReference<>(loader));
        }
        try { observe(Class.forName(SERVICES, false, loader)); }
        catch (ClassNotFoundException absent) { /* The app need not include Google Play services. */ }
        catch (Throwable failure) { /* Do not replace application class-loading exceptions. */ }
    }
    private static void observe(Class<?> services) {
        if (!SERVICES.equals(services.getName()) || Boolean.TRUE.equals(discovering.get())) return;
        Entry entry = new Entry();
        synchronized (entries) {
            if (entries.containsKey(services)) return;
            if (entries.size() >= 8) { loaderLimitReached = true; return; }
            entries.put(services, entry);
        }
        discovering.set(true);
        try {
            ClassLoader sdk = services.getClassLoader();
            Class<?> client = Class.forName(CLIENT, false, sdk);
            if (!client.isInterface()) { entry.state = "unsupported_client_class"; return; }
            ArrayList<Method> factories = new ArrayList<>();
            for (Method method : services.getDeclaredMethods()) {
                if (Modifier.isStatic(method.getModifiers()) && method.getName().equals("getFusedLocationProviderClient")
                    && method.getReturnType() == client) factories.add(method);
            }
            if (factories.isEmpty()) { entry.state = "missing_factory"; return; }
            ClassLoader adapter = new InMemoryDexClassLoader(ByteBuffer.wrap(GoogleAdapterDex.bytes()), sdk);
            Class<?> adapterClass = Class.forName("io.github.liligit1815.devicefaker.google.LocationAdapter", true, adapter);
            Method wrap = adapterClass.getMethod("wrap", Object.class, Function.class);
            entry.adapterStatus = adapterClass.getMethod("status");
            Function<Location, Location> mapper = view::copy;
            for (Method method : factories) {
                if (!HookBridge.install(method, call -> {
                    Object original = call.original();
                    if (!entry.enabled || original == null) return original;
                    try { return wrap.invoke(null, original, mapper); }
                    catch (Throwable failure) { entry.state = "wrap_failed"; return original; }
                })) { entry.state = "partial_factory_install"; return; }
            }
            entry.enabled = true;
            entry.state = "ready";
        } catch (Throwable failure) { entry.state = "sdk_incompatible"; }
        finally { discovering.remove(); }
    }
    static String status() {
        if (!watching) return "unavailable";
        if (entries.isEmpty()) return "waiting_for_sdk";
        int ready = 0, failed = 0;
        for (Entry entry : entries.values()) {
            boolean complete = "ready".equals(entry.state);
            if (complete) {
                try { complete = "ready".equals(entry.adapterStatus.invoke(null)); }
                catch (Throwable failure) { complete = false; }
            }
            if (complete) ready++; else failed++;
        }
        return "ready=" + ready + ", incomplete=" + failed + (loaderLimitReached ? ", loader_capacity_reached" : "");
    }
}
