package io.github.liligit1815.devicefaker.runtime;

import java.lang.reflect.InvocationTargetException;
import java.lang.reflect.Method;
import java.lang.reflect.Modifier;
import java.util.Arrays;
import java.util.HashMap;
import java.util.Map;

/** Small ART bridge owned by this module. There are no Xposed APIs here. */
public final class HookBridge {
    public interface Handler { Object call(Invocation invocation) throws Throwable; }

    public static final class Invocation {
        public final Object receiver;
        public final Object[] args;
        private final Method backup;
        Invocation(Method target, Method backup, Object[] packed) {
            this.backup = backup;
            boolean isStatic = Modifier.isStatic(target.getModifiers());
            receiver = isStatic ? null : packed[0];
            args = isStatic ? packed : Arrays.copyOfRange(packed, 1, packed.length);
        }
        public Object original() throws Throwable {
            return originalOn(receiver);
        }
        /** Invoke the same backup on a copy of the receiver, without re-entering its hook. */
        public Object originalOn(Object target) throws Throwable {
            try { return backup.invoke(target, args); }
            catch (InvocationTargetException e) { throw e.getCause(); }
        }
    }

    private static final Map<Method, HookBridge> INSTALLED = new HashMap<>();
    private static final Method CALLBACK;
    static {
        try { CALLBACK = HookBridge.class.getDeclaredMethod("dispatch", Object[].class); }
        catch (ReflectiveOperationException e) { throw new ExceptionInInitializerError(e); }
    }
    private final Method target;
    private final Handler handler;
    private Method backup;

    private HookBridge(Method target, Handler handler) { this.target = target; this.handler = handler; }

    public static synchronized boolean install(Method target, Handler handler) {
        if (INSTALLED.containsKey(target)) return false;
        HookBridge bridge = new HookBridge(target, handler);
        // A concurrent callback must wait until nativeHook publishes its backup.
        synchronized (bridge) {
            target.setAccessible(true);
            bridge.backup = nativeHook(target, bridge, CALLBACK);
            if (bridge.backup == null) return false;
            bridge.backup.setAccessible(true);
            INSTALLED.put(target, bridge);
        }
        return true;
    }

    public Object dispatch(Object[] packed) throws Throwable {
        final Method original;
        synchronized (this) { original = backup; }
        if (original == null) throw new IllegalStateException("ART backup not published");
        return handler.call(new Invocation(target, original, packed));
    }

    // Test/teardown only: callers must quiesce the target first. Production
    // profile changes restart the app; they do not hot-unhook live callers.
    static synchronized boolean remove(Method target) {
        if (!INSTALLED.containsKey(target)) return false;
        // Do not drop ownership when native unhook fails.
        if (!nativeUnhook(target)) return false;
        INSTALLED.remove(target);
        return true;
    }
    public static synchronized int count() { return INSTALLED.size(); }
    public static boolean deoptimize(Method target) { return nativeDeoptimize(target); }
    private static native Method nativeHook(Method target, Object owner, Method callback);
    private static native boolean nativeUnhook(Method target);
    private static native boolean nativeDeoptimize(Method target);
}
