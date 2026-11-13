package io.github.liligit1815.devicefaker.runtime;

import android.content.ContentResolver;
import java.lang.reflect.Field;
import java.lang.reflect.InvocationTargetException;
import java.lang.reflect.Method;
import java.util.concurrent.atomic.AtomicReference;

/** Exercise bounded worker failures without affecting real system services. Run last. */
public final class PlatformReflectionSelfTest {
    private static native int control(int command);
    private static int checks;
    private static void require(boolean success, String label) { if (!success) throw new AssertionError(label); checks++; }
    private static void idle() throws Exception {
        long end = System.nanoTime() + 2_000_000_000L;
        while (control(0) != 0 && System.nanoTime() < end) Thread.sleep(5);
        require(control(0) == 0, "metadata workers did not detach");
    }
    private static void rejected(Method raw, Class<?> type, int kind) throws Exception {
        try { raw.invoke(null, type, kind); throw new AssertionError("unscoped metadata request accepted"); }
        catch (InvocationTargetException failure) { require(failure.getCause() instanceof ReflectiveOperationException, "metadata scope exception"); }
    }
    static String run() throws Exception {
        Method method = PlatformReflection.method(ContentResolver.class, "getUserId");
        require(method.getReturnType() == int.class, "hidden platform method resolution");
        Field field = PlatformReflection.field(ContentResolver.class, "mContext");
        require(field.getType() == android.content.Context.class, "hidden platform field resolution");
        require(PlatformReflection.constructor(java.net.InterfaceAddress.class, java.net.InetAddress.class,
            java.net.Inet4Address.class, java.net.InetAddress.class).getParameterCount() == 3, "hidden platform constructor resolution");
        Method[] first = PlatformReflection.methods(ContentResolver.class);
        int length = first.length; first[0] = null;
        require(PlatformReflection.methods(ContentResolver.class).length == length && PlatformReflection.methods(ContentResolver.class)[0] != null,
            "metadata arrays must not expose cache storage");
        Method raw = PlatformReflection.class.getDeclaredMethod("members", Class.class, int.class); raw.setAccessible(true);
        rejected(raw, PlatformReflectionSelfTest.class, 0);
        rejected(raw, ContentResolver.class, -1);
        rejected(raw, null, 0);
        try { PlatformReflection.method(ContentResolver.class, "df_missing_method"); throw new AssertionError("missing method accepted"); }
        catch (NoSuchMethodException expected) { checks++; }
        idle();
        control(3);
        try { PlatformReflection.methods(java.util.concurrent.Phaser.class); throw new AssertionError("worker failure lost"); }
        catch (NoSuchMethodError expected) { require("synthetic metadata failure".equals(expected.getMessage()), "worker error propagation"); }
        require(PlatformReflection.methods(java.util.concurrent.Phaser.class).length > 0, "retry after worker exception");
        idle();
        Class<?>[] classes = {java.util.concurrent.CountDownLatch.class, java.util.concurrent.CyclicBarrier.class,
            java.util.concurrent.Exchanger.class, java.util.concurrent.Semaphore.class, java.util.concurrent.DelayQueue.class,
            java.util.concurrent.LinkedTransferQueue.class, java.util.concurrent.PriorityBlockingQueue.class,
            java.util.concurrent.SynchronousQueue.class};
        Thread[] workers = new Thread[classes.length]; AtomicReference<Throwable> error = new AtomicReference<>();
        control(1);
        try {
            for (int i = 0; i < classes.length; i++) {
                Class<?> type = classes[i]; workers[i] = new Thread(() -> {
                    try { if (PlatformReflection.methods(type).length == 0) throw new AssertionError("empty platform metadata"); }
                    catch (Throwable failure) { error.compareAndSet(null, failure); }
                }); workers[i].start();
            }
            long end = System.nanoTime() + 2_000_000_000L;
            while (control(0) != 8 && System.nanoTime() < end) Thread.sleep(5);
            require(control(0) == 8, "eight active metadata workers");
            rejected(raw, java.util.Timer.class, 0);
            require(control(4) == 0, "capacity rejection must not close backend");
        } finally { control(2); }
        for (Thread worker : workers) worker.join();
        require(error.get() == null, "parallel metadata resolution"); idle();
        require(PlatformReflection.methods(java.util.Timer.class).length > 0, "capacity recovers"); idle();
        control(1);
        long start = System.nanoTime();
        try {
            try { PlatformReflection.methods(java.util.TimerTask.class); throw new AssertionError("blocked lookup did not expire"); }
            catch (ReflectiveOperationException expected) { checks++; }
        } finally { control(2); }
        long elapsed = (System.nanoTime() - start) / 1_000_000L;
        require(elapsed >= 4500 && elapsed < 7500, "metadata timeout bound");
        idle(); require(control(4) == 1, "timeout closes backend");
        rejected(raw, java.util.Random.class, 0);
        require(PlatformReflection.method(ContentResolver.class, "getUserId").equals(method), "cached members survive backend closure");
        return "PASS " + checks + " platform reflection checks; 8-worker capacity; timeout_ms=" + elapsed + "; workers_detached=1";
    }
}
