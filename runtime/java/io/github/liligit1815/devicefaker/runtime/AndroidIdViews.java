package io.github.liligit1815.devicefaker.runtime;

import android.content.ContentResolver;
import android.os.Process;
import android.provider.Settings;
import java.lang.reflect.Method;

/** Preserve the original settings lookup before changing an own-user result. */
final class AndroidIdViews {
    private final String value;
    private final Method resolverUser;
    private final int processUser = Process.myUid() / 100000;
    private final ThreadLocal<Boolean> readingOriginal = new ThreadLocal<>();
    private volatile boolean enabled;

    private AndroidIdViews(String value, Method resolverUser) {
        this.value = value;
        this.resolverUser = resolverUser;
    }

    private int user(HookBridge.Invocation call, boolean explicitUser) {
        if (explicitUser) return (Integer) call.args[2];
        if (!(call.args[0] instanceof ContentResolver)) return -1;
        try { return (Integer) resolverUser.invoke(call.args[0]); }
        catch (Throwable unavailable) { return -1; }
    }

    private Object read(HookBridge.Invocation call, boolean explicitUser) throws Throwable {
        if (!enabled || Boolean.TRUE.equals(readingOriginal.get())) return call.original();
        boolean matches = call.args[0] instanceof ContentResolver && Settings.Secure.ANDROID_ID.equals(call.args[1]);
        int before = matches ? user(call, explicitUser) : -1;
        final Object original;
        readingOriginal.set(true);
        try { original = call.original(); }
        finally { readingOriginal.remove(); }
        // No invented value for denial, absence, an invalid resolver, another
        // Android user or unresolved USER_CURRENT/USER_ALL sentinel arguments.
        if (!matches || !(original instanceof String) || ((String) original).isEmpty()
            || before != processUser || user(call, explicitUser) != before) return original;
        return value;
    }

    static boolean install(String value) {
        try {
            Method resolverUser = PlatformReflection.method(ContentResolver.class, "getUserId");
            resolverUser.setAccessible(true);
            Method direct = PlatformReflection.method(Settings.Secure.class, "getString", ContentResolver.class, String.class);
            Method forUser = PlatformReflection.method(Settings.Secure.class, "getStringForUser", ContentResolver.class, String.class, int.class);
            if (resolverUser.getReturnType() != int.class || direct.getReturnType() != String.class
                || forUser.getReturnType() != String.class) return false;
            AndroidIdViews view = new AndroidIdViews(value, resolverUser);
            if (!HookBridge.install(direct, call -> view.read(call, false))) return false;
            if (!HookBridge.install(forUser, call -> view.read(call, true))) return false;
            // Already-installed hooks remain inert if either entry is missing.
            view.enabled = true;
            return true;
        } catch (Throwable unavailable) { return false; }
    }
}
