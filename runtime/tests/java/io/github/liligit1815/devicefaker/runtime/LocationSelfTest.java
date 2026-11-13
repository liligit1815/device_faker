package io.github.liligit1815.devicefaker.runtime;

import android.content.Context;
import android.content.ContextWrapper;
import android.content.pm.ApplicationInfo;
import android.location.Location;
import android.location.LocationListener;
import android.location.LocationManager;
import android.location.LocationRequest;
import android.os.Binder;
import android.os.Bundle;
import android.os.CancellationSignal;
import android.os.OperationCanceledException;
import android.os.Parcel;
import java.lang.reflect.Constructor;
import java.lang.reflect.InvocationHandler;
import java.lang.reflect.InvocationTargetException;
import java.lang.reflect.Method;
import java.lang.reflect.Proxy;
import java.util.ArrayDeque;
import java.util.ArrayList;
import java.util.Arrays;
import java.util.Collections;
import java.util.List;
import java.util.Objects;
import java.util.concurrent.Executor;

/** Real framework transports and ART hooks, with a process-local fake service.
 * Never registers with or changes the device's actual location service. */
final class LocationSelfTest {
    private static int checks;
    private static void equal(Object expected, Object actual) {
        if (!Objects.equals(expected, actual)) throw new AssertionError("location check " + checks + ": expected=" + expected + ", actual=" + actual);
        checks++;
    }
    private static final class Queue implements Executor {
        final ArrayDeque<Runnable> tasks = new ArrayDeque<>();
        public void execute(Runnable task) { tasks.add(task); }
        void drain() { while (!tasks.isEmpty()) tasks.remove().run(); }
    }
    private static final class Listener implements LocationListener {
        final ArrayList<Location> received = new ArrayList<>();
        final ArrayList<String> providers = new ArrayList<>();
        final ArrayList<Integer> flushes = new ArrayList<>();
        public void onLocationChanged(Location location) { received.add(location); }
        public void onLocationChanged(List<Location> locations) { received.addAll(locations); }
        public void onProviderEnabled(String provider) { providers.add("enabled:" + provider); }
        public void onProviderDisabled(String provider) { providers.add("disabled:" + provider); }
        public void onFlushComplete(int code) { flushes.add(code); }
    }
    private static Object proxy(String name, InvocationHandler handler) throws Exception {
        Class<?> type = Class.forName(name);
        Binder binder = new Binder();
        return Proxy.newProxyInstance(type.getClassLoader(), new Class<?>[]{type}, (object, method, args) -> {
            switch (method.getName()) {
                case "asBinder": return binder;
                case "hashCode": return System.identityHashCode(object);
                case "equals": return object == args[0];
                case "toString": return name + " test proxy";
                default: return handler.invoke(object, method, args);
            }
        });
    }
    private static Object invoke(Object target, String name, Object... args) throws Throwable {
        for (Method method : target.getClass().getDeclaredMethods()) {
            if (method.getName().equals(name) && method.getParameterCount() == args.length) {
                method.setAccessible(true);
                try { return method.invoke(target, args); }
                catch (InvocationTargetException e) { throw e.getCause(); }
            }
        }
        throw new NoSuchMethodException(name);
    }
    private static final class Service implements InvocationHandler {
        Object listener, current, removed;
        Location last;
        boolean denied;
        int registrations, removals, cancellations, oneShots, queries;
        final Object cancel;
        Service() throws Exception {
            cancel = proxy("android.os.ICancellationSignal", (object, method, args) -> {
                if (!method.getName().equals("cancel")) throw new UnsupportedOperationException(method.getName());
                cancellations++;
                return null;
            });
        }
        public Object invoke(Object object, Method method, Object[] args) {
            if (denied) throw new SecurityException("synthetic permission denial");
            switch (method.getName()) {
                case "getLastLocation": queries++; return last;
                case "registerLocationListener": registrations++; listener = args[2]; return null;
                case "unregisterLocationListener": removals++; removed = args[0]; return null;
                case "getCurrentLocation": oneShots++; current = args[2]; return cancel;
                default: throw new UnsupportedOperationException(method.getName());
            }
        }
    }
    private static Location source() {
        Location result = new Location("gps");
        result.setLatitude(10); result.setLongitude(20);
        result.setAltitude(30); result.setAccuracy(40);
        result.setSpeed(2); result.setBearing(90);
        result.setTime(123456789); result.setElapsedRealtimeNanos(987654321);
        result.setMock(true);
        Bundle extras = new Bundle(); extras.putString("sentinel", "preserved"); result.setExtras(extras);
        return result;
    }
    private static void mapped(Location actual, Location real, boolean optional) {
        equal(false, actual == real);
        equal(31.25, actual.getLatitude()); equal(121.5, actual.getLongitude());
        equal(optional ? 123.5 : real.getAltitude(), actual.getAltitude());
        equal(optional ? 8.5f : real.getAccuracy(), actual.getAccuracy());
        equal(real.getProvider(), actual.getProvider());
        equal(real.getTime(), actual.getTime()); equal(real.getElapsedRealtimeNanos(), actual.getElapsedRealtimeNanos());
        equal(real.getSpeed(), actual.getSpeed()); equal(real.getBearing(), actual.getBearing());
        equal(real.isMock(), actual.isMock()); equal("preserved", actual.getExtras().getString("sentinel"));
        equal(10.0, real.getLatitude()); equal(20.0, real.getLongitude());
        Location expected = new Location("test"); expected.setLatitude(31.25); expected.setLongitude(121.5);
        equal(0.0f, expected.distanceTo(actual));
    }
    static String run(String mode) throws Throwable {
        boolean optional = "full".equals(mode);
        Context context = new ContextWrapper(null) {
            @Override public String getPackageName() { return "io.github.liligit1815.devicefaker.probe"; }
            @Override public String getOpPackageName() { return getPackageName(); }
            @Override public String getAttributionTag() { return null; }
            @Override public ApplicationInfo getApplicationInfo() {
                ApplicationInfo info = new ApplicationInfo(); info.packageName = getPackageName(); info.targetSdkVersion = 31; return info;
            }
        };
        Service service = new Service();
        Object remote = proxy("android.location.ILocationManager", service);
        Constructor<LocationManager> constructor = LocationManager.class.getDeclaredConstructor(Context.class, Class.forName("android.location.ILocationManager"));
        constructor.setAccessible(true);
        LocationManager manager = constructor.newInstance(context, remote);
        Location real = source(); service.last = real;
        Location last = manager.getLastKnownLocation("gps");
        mapped(last, real, optional);
        equal(1, service.queries);
        Parcel parcel = Parcel.obtain();
        try {
            last.writeToParcel(parcel, 0); parcel.setDataPosition(0);
            mapped(Location.CREATOR.createFromParcel(parcel), real, optional);
        } finally { parcel.recycle(); }
        last.setLatitude(0); equal(10.0, real.getLatitude());
        Location sparse = new Location("network"); sparse.setLatitude(10); sparse.setLongitude(20);
        Bundle sparseExtras = new Bundle(); sparseExtras.putString("sentinel", "preserved"); sparse.setExtras(sparseExtras);
        service.last = sparse;
        Location sparseResult = manager.getLastKnownLocation("network");
        mapped(sparseResult, sparse, optional);
        equal(optional, sparseResult.hasAltitude()); equal(optional, sparseResult.hasAccuracy());
        service.last = null; equal(null, manager.getLastKnownLocation("gps"));
        service.denied = true;
        try { manager.getLastKnownLocation("gps"); throw new AssertionError("permission bypassed"); }
        catch (SecurityException expected) { equal("synthetic permission denial", expected.getMessage()); }
        service.denied = false;

        Queue queue = new Queue(); ArrayList<Location> received = new ArrayList<>();
        CancellationSignal cancellation = new CancellationSignal();
        manager.getCurrentLocation("gps", cancellation, queue, received::add);
        invoke(service.current, "onLocation", real);
        equal(0, received.size()); equal(1, queue.tasks.size());
        queue.drain(); equal(1, received.size()); mapped(received.get(0), real, optional);
        invoke(service.current, "onLocation", real); queue.drain(); equal(1, received.size());
        manager.getCurrentLocation("gps", null, queue, received::add);
        invoke(service.current, "onLocation", (Object) null); queue.drain();
        equal(2, received.size()); equal(null, received.get(1));
        cancellation = new CancellationSignal();
        manager.getCurrentLocation("gps", cancellation, queue, received::add);
        invoke(service.current, "onLocation", real); cancellation.cancel(); queue.drain();
        equal(2, received.size()); equal(1, service.cancellations);
        invoke(service.current, "onLocation", real); queue.drain(); equal(2, received.size());
        int oneShots = service.oneShots;
        try { manager.getCurrentLocation("gps", cancellation, queue, received::add); throw new AssertionError("accepted cancelled request"); }
        catch (OperationCanceledException expected) { checks++; }
        equal(oneShots, service.oneShots);
        service.denied = true;
        try { manager.getCurrentLocation("gps", null, queue, received::add); throw new AssertionError("permission bypassed"); }
        catch (SecurityException expected) { checks++; }
        service.denied = false;

        int[] completed = {0};
        Object ack = proxy("android.os.IRemoteCallback", (object, method, args) -> {
            if (!method.getName().equals("sendResult")) throw new UnsupportedOperationException(method.getName());
            completed[0]++; return null;
        });
        LocationRequest request = new LocationRequest.Builder(1000).build();
        Listener listener = new Listener();
        manager.requestLocationUpdates("gps", request, queue, listener);
        Object transport = service.listener;
        List<Location> batch = Collections.unmodifiableList(Arrays.asList(real, source()));
        invoke(transport, "onLocationChanged", batch, ack);
        equal(0, listener.received.size()); queue.drain(); equal(2, listener.received.size());
        mapped(listener.received.get(0), real, optional); mapped(listener.received.get(1), batch.get(1), optional);
        equal(1, completed[0]); equal(10.0, batch.get(0).getLatitude());
        invoke(transport, "onProviderEnabledChanged", "gps", false);
        invoke(transport, "onProviderEnabledChanged", "gps", true);
        invoke(transport, "onFlushComplete", 42); queue.drain();
        equal(Arrays.asList("disabled:gps", "enabled:gps"), listener.providers);
        equal(Collections.singletonList(42), listener.flushes);
        Queue replacementExecutor = new Queue();
        manager.requestLocationUpdates("gps", request, replacementExecutor, listener);
        equal(true, transport == service.listener);
        invoke(transport, "onLocationChanged", Collections.singletonList(real), ack);
        equal(0, queue.tasks.size()); equal(1, replacementExecutor.tasks.size());
        manager.removeUpdates(listener); equal(true, transport == service.removed);
        replacementExecutor.drain(); equal(2, listener.received.size()); equal(2, completed[0]);
        invoke(transport, "onLocationChanged", Collections.singletonList(real), ack);
        replacementExecutor.drain(); equal(2, listener.received.size());
        int removals = service.removals; manager.removeUpdates(listener); equal(removals, service.removals);

        // The original framework owns every listener and cancellation token.
        // Repeat cold registrations and queue/remove races without a module map.
        for (int i = 0; i < 100; i++) {
            Listener item = new Listener(); Queue executor = new Queue();
            manager.requestLocationUpdates("gps", request, executor, item);
            Object handle = service.listener;
            invoke(handle, "onLocationChanged", Collections.singletonList(real), ack);
            if ((i & 1) == 0) {
                manager.removeUpdates(item); executor.drain(); equal(0, item.received.size());
            } else {
                executor.drain(); equal(1, item.received.size()); mapped(item.received.get(0), real, optional);
                manager.removeUpdates(item);
            }
            equal(true, handle == service.removed);
            invoke(handle, "onLocationChanged", Collections.singletonList(real), null);
            executor.drain(); equal((i & 1) == 0 ? 0 : 1, item.received.size());
        }
        // Unrelated user-created Location objects and global accessors stay real.
        equal(10.0, source().getLatitude()); equal(20.0, source().getLongitude());
        return "PASS " + checks + " framework location checks; mode=" + mode + "; 100 registration/removal cycles; fake service only";
    }
}
