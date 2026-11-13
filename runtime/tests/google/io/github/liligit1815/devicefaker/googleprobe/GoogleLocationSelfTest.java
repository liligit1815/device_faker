package io.github.liligit1815.devicefaker.googleprobe;

import android.app.Activity;
import android.content.Context;
import android.location.Location;
import android.os.Looper;
import android.os.Parcel;
import com.google.android.gms.location.*;
import com.google.android.gms.tasks.*;
import java.lang.reflect.Field;
import java.lang.reflect.InvocationHandler;
import java.lang.reflect.Method;
import java.lang.reflect.Proxy;
import java.util.ArrayDeque;
import java.util.ArrayList;
import java.util.Arrays;
import java.util.Objects;
import java.util.concurrent.CountDownLatch;
import java.util.concurrent.Executor;
import java.util.concurrent.TimeUnit;
import java.util.concurrent.atomic.AtomicReference;

/** Official SDK objects, production factory hook and app-loader adapter, synthetic service only. */
public final class GoogleLocationSelfTest {
    private static int checks;
    private static final Executor DIRECT = Runnable::run;
    private static void equal(Object wanted, Object value) {
        if (!Objects.equals(wanted, value)) throw new AssertionError("Google location check " + checks + ": " + wanted + " != " + value);
        checks++;
    }
    private static void await(CountDownLatch latch) throws Exception {
        if (Looper.myLooper() == Looper.getMainLooper()) {
            // The standalone harness owns a main Looper but does not run an app's
            // outer event loop. Dispatch the real queue while awaiting SDK callbacks.
            Method once = Looper.class.getDeclaredMethod("loopOnce", Looper.class, long.class, int.class);
            once.setAccessible(true);
            android.os.Handler handler = new android.os.Handler(Looper.getMainLooper());
            Runnable wake = () -> {};
            handler.postDelayed(wake, 5000);
            long deadline = System.nanoTime() + TimeUnit.SECONDS.toNanos(5);
            android.os.Binder.clearCallingIdentity();
            long identity = android.os.Binder.clearCallingIdentity();
            try {
                while (latch.getCount() > 0 && System.nanoTime() < deadline)
                    once.invoke(null, Looper.getMainLooper(), identity, -1);
            } finally { handler.removeCallbacks(wake); }
            if (latch.getCount() > 0) throw new AssertionError("SDK main callback timeout");
        } else if (!latch.await(5, TimeUnit.SECONDS)) throw new AssertionError("SDK callback timeout");
        checks++;
    }
    private static final class Queue implements Executor {
        final ArrayDeque<Runnable> values = new ArrayDeque<>();
        public void execute(Runnable value) { values.add(value); }
        void drain() { while (!values.isEmpty()) values.remove().run(); }
    }
    private static Location source() {
        Location value = new Location("fused"); value.setLatitude(10); value.setLongitude(20);
        value.setAltitude(30); value.setAccuracy(40); value.setSpeed(2); value.setBearing(90);
        value.setTime(123456789); value.setElapsedRealtimeNanos(987654321); value.setMock(true);
        return value;
    }
    private static void mapped(Location value, Location source, boolean optional) {
        equal(false, value == source); equal(31.25, value.getLatitude()); equal(121.5, value.getLongitude());
        equal(optional ? 123.5 : source.getAltitude(), value.getAltitude());
        equal(optional ? 8.5f : source.getAccuracy(), value.getAccuracy());
        equal(source.getTime(), value.getTime()); equal(source.getElapsedRealtimeNanos(), value.getElapsedRealtimeNanos());
        equal(source.getProvider(), value.getProvider()); equal(source.isMock(), value.isMock());
        equal(source.getSpeed(), value.getSpeed()); equal(source.getBearing(), value.getBearing());
        equal(10.0, source.getLatitude()); equal(20.0, source.getLongitude());
    }
    private static final class Service implements InvocationHandler {
        Task<Location> task;
        Object callback, removed;
        Object[] lastArguments;
        Method lastMethod;
        boolean denied;
        int registrations;
        final ArrayList<Object> registered = new ArrayList<>();
        public synchronized Object invoke(Object ignored, Method method, Object[] args) {
            if (method.getDeclaringClass() == Object.class) {
                if (method.getName().equals("hashCode")) return System.identityHashCode(this);
                if (method.getName().equals("equals")) return ignored == args[0];
                return "synthetic Google location service";
            }
            if (denied) throw new SecurityException("synthetic Google denial");
            lastArguments = args; lastMethod = method;
            switch (method.getName()) {
                case "getLastLocation": case "getCurrentLocation": return task;
                case "requestLocationUpdates":
                    registrations++;
                    for (Object value : args) if (value instanceof LocationListener || value instanceof LocationCallback) { callback = value; registered.add(value); }
                    return Tasks.forResult(null);
                case "removeLocationUpdates": removed = args[0]; return Tasks.forResult(null);
                case "flushLocations": return Tasks.forResult(null);
                case "getLocationAvailability": return Tasks.forResult(null);
                default: throw new UnsupportedOperationException(method.getName());
            }
        }
    }
    private static FusedLocationProviderClient client(Context context, Service service) throws Exception {
        FusedLocationProviderClient result = LocationServices.getFusedLocationProviderClient(context);
        equal(true, Proxy.isProxyClass(result.getClass()));
        InvocationHandler handler = Proxy.getInvocationHandler(result);
        equal("io.github.liligit1815.devicefaker.google.LocationAdapter$Client", handler.getClass().getName());
        equal(FusedLocationProviderClient.class.getClassLoader(), result.getClass().getClassLoader());
        // Retain the real factory/adapter; replace only its original remote-facing client for tests.
        Field field = handler.getClass().getDeclaredField("original"); field.setAccessible(true);
        field.set(handler, Proxy.newProxyInstance(FusedLocationProviderClient.class.getClassLoader(),
            new Class<?>[]{FusedLocationProviderClient.class}, service));
        return result;
    }
    private static void tasks(FusedLocationProviderClient client, Service service, boolean optional) throws Exception {
        Location real = source();
        TaskCompletionSource<Location> completion = new TaskCompletionSource<>(); service.task = completion.getTask();
        Task<Location> task = client.getLastLocation();
        equal(false, task == service.task); equal(false, task.isComplete()); equal(false, task.isSuccessful());
        equal(false, task.isCanceled()); equal(null, task.getException());
        try { task.getResult(); throw new AssertionError("incomplete Task succeeded"); }
        catch (IllegalStateException expected) { checks++; }
        Queue queue = new Queue(); ArrayList<Location> results = new ArrayList<>(); ArrayList<Task<Location>> finished = new ArrayList<>();
        equal(task, task.addOnSuccessListener(queue, results::add));
        equal(task, task.addOnCompleteListener(queue, finished::add));
        CountDownLatch main = new CountDownLatch(1); AtomicReference<Thread> thread = new AtomicReference<>();
        task.addOnSuccessListener(value -> { thread.set(Thread.currentThread()); main.countDown(); });
        completion.setResult(real);
        equal(true, task.isComplete()); equal(true, task.isSuccessful()); equal(0, results.size());
        queue.drain(); equal(1, results.size()); equal(task, finished.get(0)); mapped(results.get(0), real, optional);
        mapped(task.getResult(), real, optional); mapped(task.getResult(SecurityException.class), real, optional);
        await(main); equal(Looper.getMainLooper().getThread(), thread.get());
        Task<Double> continuation = task.continueWith(DIRECT, value -> value.getResult().getLatitude());
        equal(31.25, continuation.getResult());
        equal(121.5, task.continueWithTask(DIRECT, value -> Tasks.forResult(value.getResult().getLongitude())).getResult());
        equal(31.25, task.onSuccessTask(DIRECT, value -> Tasks.forResult(value.getLatitude())).getResult());
        // A continuation's independently created result is not another device-location query.
        equal(real, task.continueWith(DIRECT, ignored -> real).getResult());
        CountDownLatch continued = new CountDownLatch(3);
        task.continueWith(value -> { equal(31.25, value.getResult().getLatitude()); continued.countDown(); return 1; });
        task.continueWithTask(value -> { equal(31.25, value.getResult().getLatitude()); continued.countDown(); return Tasks.forResult(1); });
        task.onSuccessTask(value -> { equal(31.25, value.getLatitude()); continued.countDown(); return Tasks.forResult(1); });
        await(continued);
        service.task = Tasks.forResult(null); equal(null, client.getLastLocation(new LastLocationRequest.Builder().build()).getResult());
        service.task = null; equal(null, client.getLastLocation());
        SecurityException denial = new SecurityException("synthetic task denial");
        service.task = Tasks.forException(denial); Task<Location> failed = client.getLastLocation();
        equal(true, failed.isComplete()); equal(false, failed.isSuccessful()); equal(denial, failed.getException());
        try { failed.getResult(SecurityException.class); throw new AssertionError("failure lost"); }
        catch (SecurityException expected) { equal(denial, expected); }
        try { failed.getResult(); throw new AssertionError("failure lost"); }
        catch (RuntimeExecutionException expected) { equal(denial, expected.getCause()); }
        ArrayList<Exception> failures = new ArrayList<>(); failed.addOnFailureListener(DIRECT, failures::add); equal(denial, failures.get(0));
        equal(false, failed.continueWith(DIRECT, value -> value.isSuccessful()).getResult());
        equal(denial, failed.onSuccessTask(DIRECT, value -> Tasks.forResult(value)).getException());
        CancellationTokenSource token = new CancellationTokenSource();
        completion = new TaskCompletionSource<>(token.getToken()); service.task = completion.getTask();
        Task<Location> current = client.getCurrentLocation(Priority.PRIORITY_HIGH_ACCURACY, token.getToken());
        equal(token.getToken(), service.lastArguments[1]);
        CountDownLatch canceled = new CountDownLatch(1); current.addOnCanceledListener(DIRECT, canceled::countDown);
        token.cancel(); await(canceled);
        equal(true, current.isCanceled()); equal(true, current.isComplete()); equal(false, current.isSuccessful());
        int[] cancels = {0}; current.addOnCanceledListener(DIRECT, () -> cancels[0]++); equal(1, cancels[0]);
        service.task = Tasks.forResult(real);
        mapped(client.getCurrentLocation(new CurrentLocationRequest.Builder().build(), null).getResult(), real, optional);
        service.denied = true;
        try { client.getLastLocation(); throw new AssertionError("synchronous denial bypassed"); }
        catch (SecurityException expected) { equal("synthetic Google denial", expected.getMessage()); }
        service.denied = false;
    }
    private static void callbacks(Context context, FusedLocationProviderClient client, Service service, boolean optional) throws Exception {
        Location real = source(); ArrayList<Location> values = new ArrayList<>();
        LocationListener original = values::add; LocationRequest request = new LocationRequest.Builder(1000).build();
        equal(true, client.requestLocationUpdates(request, DIRECT, original).isSuccessful());
        LocationListener wrapper = (LocationListener) service.callback; equal(false, wrapper == original);
        equal(DIRECT, service.lastArguments[1]); equal(request, service.lastArguments[0]);
        wrapper.onLocationChanged(real); mapped(values.get(0), real, optional);
        original.onLocationChanged(real); equal(real, values.get(1));
        client.requestLocationUpdates(request, original, Looper.getMainLooper()); equal(wrapper, service.callback);
        Service other = new Service(); FusedLocationProviderClient otherClient = client(context, other);
        otherClient.removeLocationUpdates(original); equal(wrapper, other.removed);
        client.removeLocationUpdates(original); equal(wrapper, service.removed);
        ArrayList<LocationResult> results = new ArrayList<>(); ArrayList<LocationAvailability> availability = new ArrayList<>();
        LocationCallback callback = new LocationCallback() {
            public void onLocationResult(LocationResult result) { results.add(result); }
            public void onLocationAvailability(LocationAvailability value) { availability.add(value); }
        };
        client.requestLocationUpdates(request, callback, Looper.getMainLooper());
        LocationCallback transport = (LocationCallback) service.callback; equal(false, callback == transport);
        LocationResult batch = LocationResult.create(Arrays.asList(real, source())); transport.onLocationResult(batch);
        LocationResult changed = results.get(0); equal(false, changed == batch); equal(2, changed.getLocations().size());
        mapped(changed.getLastLocation(), batch.getLastLocation(), optional);
        for (int i = 0; i < 2; i++) mapped(changed.getLocations().get(i), batch.getLocations().get(i), optional);
        Parcel parcel = Parcel.obtain();
        try { changed.writeToParcel(parcel, 0); parcel.setDataPosition(0); mapped(LocationResult.CREATOR.createFromParcel(parcel).getLastLocation(), real, optional); }
        finally { parcel.recycle(); }
        transport.onLocationResult(null); equal(null, results.get(1));
        transport.onLocationResult(LocationResult.create(new ArrayList<>())); equal(0, results.get(2).getLocations().size());
        transport.onLocationAvailability(null); equal(null, availability.get(0));
        callback.onLocationResult(batch); equal(batch, results.get(3)); equal(10.0, batch.getLastLocation().getLatitude());
        client.requestLocationUpdates(request, DIRECT, callback); equal(transport, service.callback);
        client.removeLocationUpdates(callback); equal(transport, service.removed);
        class Dual extends LocationCallback implements LocationListener {
            public void onLocationChanged(Location value) { values.add(value); }
            public void onLocationResult(LocationResult value) { results.add(value); }
        }
        Dual dual = new Dual();
        client.requestLocationUpdates(request, DIRECT, (LocationListener) dual);
        Object dualListener = service.callback;
        client.requestLocationUpdates(request, DIRECT, (LocationCallback) dual);
        Object dualCallback = service.callback;
        equal(false, dualListener == dualCallback);
        client.removeLocationUpdates((LocationListener) dual); equal(dualListener, service.removed);
        client.removeLocationUpdates((LocationCallback) dual); equal(dualCallback, service.removed);
        LocationListener equalA = new EqualListener(), equalB = new EqualListener(); equal(true, equalA.equals(equalB));
        client.requestLocationUpdates(request, DIRECT, equalA); Object wrapperA = service.callback;
        client.requestLocationUpdates(request, DIRECT, equalB); Object wrapperB = service.callback;
        equal(false, wrapperA == wrapperB);
        client.removeLocationUpdates(equalA); equal(wrapperA, service.removed);
        client.removeLocationUpdates(equalB); equal(wrapperB, service.removed);
        java.util.concurrent.ExecutorService workers = java.util.concurrent.Executors.newFixedThreadPool(8);
        try {
            int offset = service.registered.size();
            ArrayList<java.util.concurrent.Callable<Boolean>> calls = new ArrayList<>();
            for (int i = 0; i < 100; i++) calls.add(() -> client.requestLocationUpdates(request, DIRECT, original).isSuccessful());
            for (java.util.concurrent.Future<Boolean> future : workers.invokeAll(calls)) equal(true, future.get());
            equal(offset + 100, service.registered.size());
            for (int i = offset; i < service.registered.size(); i++) equal(wrapper, service.registered.get(i));
        } finally { workers.shutdownNow(); }
        for (int i = 0; i < 100; i++) {
            ArrayList<Location> received = new ArrayList<>(); LocationListener listener = received::add;
            client.requestLocationUpdates(request, DIRECT, listener); Object registered = service.callback;
            ((LocationListener) registered).onLocationChanged(real); mapped(received.get(0), real, optional);
            client.removeLocationUpdates(listener); equal(registered, service.removed);
        }
        equal(null, client.getLocationAvailability().getResult()); equal(null, client.flushLocations().getResult());
        equal(true, client.equals(client)); equal(false, client.equals(otherClient));
    }
    private static final class EqualListener implements LocationListener {
        public void onLocationChanged(Location ignored) {}
        @Override public boolean equals(Object ignored) { return true; }
        @Override public int hashCode() { return 1; }
    }
    private static final class ActivityTask extends Task<Location> {
        final Location value = source();
        Activity activity;
        OnSuccessListener<? super Location> success;
        OnFailureListener failure;
        OnCompleteListener<Location> complete;
        OnCanceledListener canceled;
        public boolean isComplete() { return true; }
        public boolean isSuccessful() { return true; }
        public boolean isCanceled() { return false; }
        public Exception getException() { return null; }
        public Location getResult() { return value; }
        public <X extends Throwable> Location getResult(Class<X> type) throws X { return value; }
        public Task<Location> addOnSuccessListener(OnSuccessListener<? super Location> listener) { throw new AssertionError("lost Activity scope"); }
        public Task<Location> addOnSuccessListener(Executor executor, OnSuccessListener<? super Location> listener) { throw new AssertionError("lost Activity scope"); }
        public Task<Location> addOnSuccessListener(Activity owner, OnSuccessListener<? super Location> listener) { activity = owner; success = listener; return this; }
        public Task<Location> addOnFailureListener(OnFailureListener listener) { throw new AssertionError("lost Activity scope"); }
        public Task<Location> addOnFailureListener(Executor executor, OnFailureListener listener) { throw new AssertionError("lost Activity scope"); }
        public Task<Location> addOnFailureListener(Activity owner, OnFailureListener listener) { activity = owner; failure = listener; return this; }
        public Task<Location> addOnCompleteListener(Activity owner, OnCompleteListener<Location> listener) { activity = owner; complete = listener; return this; }
        public Task<Location> addOnCanceledListener(Activity owner, OnCanceledListener listener) { activity = owner; canceled = listener; return this; }
    }
    private static void activityArguments(FusedLocationProviderClient client, Service service, boolean optional) {
        ActivityTask original = new ActivityTask(); service.task = original;
        Task<Location> task = client.getLastLocation(); Activity activity = new Activity();
        ArrayList<Location> results = new ArrayList<>(); ArrayList<Task<Location>> finished = new ArrayList<>();
        equal(task, task.addOnSuccessListener(activity, results::add)); equal(activity, original.activity);
        original.success.onSuccess(original.value); mapped(results.get(0), original.value, optional);
        equal(task, task.addOnCompleteListener(activity, finished::add)); equal(activity, original.activity);
        original.complete.onComplete(original); equal(task, finished.get(0));
        OnFailureListener failure = error -> {}; OnCanceledListener canceled = () -> {};
        equal(task, task.addOnFailureListener(activity, failure)); equal(activity, original.activity); equal(failure, original.failure);
        equal(task, task.addOnCanceledListener(activity, canceled)); equal(activity, original.activity); equal(canceled, original.canceled);
        task.addOnSuccessListener(activity, null); equal(null, original.success);
        task.addOnCompleteListener(activity, null); equal(null, original.complete);
        // This checks argument delegation only, not a real Activity onStop lifecycle.
    }
    private static final class Released {
        final java.lang.ref.WeakReference<Object> wrapper;
        final LocationListener fallback;
        Released(java.lang.ref.WeakReference<Object> wrapper, LocationListener fallback) { this.wrapper = wrapper; this.fallback = fallback; }
    }
    private static Released fillAndRelease(FusedLocationProviderClient client, Service service) {
        ArrayList<LocationListener> originals = new ArrayList<>(); ArrayList<Object> wrappers = new ArrayList<>();
        LocationRequest request = new LocationRequest.Builder(1000).build();
        int unchanged = 0;
        for (int i = 0; i < 1025; i++) {
            LocationListener original = new EqualListener(); originals.add(original);
            client.requestLocationUpdates(request, DIRECT, original);
            wrappers.add(service.callback);
            if (service.callback == original) unchanged++;
        }
        equal(true, unchanged > 0);
        equal(false, originals.get(0) == wrappers.get(0));
        java.lang.ref.WeakReference<Object> released = new java.lang.ref.WeakReference<>(wrappers.get(0));
        for (int i = 0; i < originals.size(); i++) {
            client.removeLocationUpdates(originals.get(i)); equal(wrappers.get(i), service.removed);
        }
        LocationListener fallback = originals.get(1024); equal(fallback, wrappers.get(1024));
        originals.clear(); wrappers.clear(); service.registered.clear(); service.callback = null;
        return new Released(released, fallback);
    }
    private static boolean alive(java.lang.ref.WeakReference<?> value) { return value.get() != null; }
    private static void limits(FusedLocationProviderClient client, Service service) throws Exception {
        // Release the setup frame before GC: interpreter registers can keep the
        // last WeakReference.get() result alive across a GC in the same frame.
        Released released = fillAndRelease(client, service);
        for (int i = 0; i < 20; i++) {
            System.gc(); Thread.sleep(10);
            if (!alive(released.wrapper)) break;
        }
        equal(null, released.wrapper.get());
        LocationRequest request = new LocationRequest.Builder(1000).build();
        client.requestLocationUpdates(request, DIRECT, released.fallback); equal(released.fallback, service.callback);
        client.removeLocationUpdates(released.fallback); equal(released.fallback, service.removed);
    }
    public static String run(boolean optional, boolean capacity) throws Exception {
        if (Looper.getMainLooper() == null) {
            CountDownLatch ready = new CountDownLatch(1);
            Thread main = new Thread(() -> { Looper.prepareMainLooper(); ready.countDown(); Looper.loop(); }, "df-google-main");
            main.setDaemon(true); main.start(); await(ready);
        }
        Class<?> activityThread = Class.forName("android.app.ActivityThread");
        Method systemMain = activityThread.getDeclaredMethod("systemMain"); systemMain.setAccessible(true);
        Object thread = systemMain.invoke(null);
        Method getContext = activityThread.getDeclaredMethod("getSystemContext"); getContext.setAccessible(true);
        Context context = (Context) getContext.invoke(thread);
        Service service = new Service(); FusedLocationProviderClient client = client(context, service);
        tasks(client, service, optional); callbacks(context, client, service, optional); activityArguments(client, service, optional);
        if (capacity) limits(client, service);
        return "PASS " + checks + " Google SDK location checks; location=21.4.0 tasks=18.4.1 synthetic_service=1 capacity=" + capacity;
    }
}
