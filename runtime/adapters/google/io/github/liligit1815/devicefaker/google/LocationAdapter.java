package io.github.liligit1815.devicefaker.google;

import android.app.Activity;
import android.location.Location;
import com.google.android.gms.location.LocationAvailability;
import com.google.android.gms.location.LocationCallback;
import com.google.android.gms.location.LocationListener;
import com.google.android.gms.location.LocationResult;
import com.google.android.gms.tasks.*;
import java.lang.ref.WeakReference;
import java.lang.reflect.InvocationHandler;
import java.lang.reflect.InvocationTargetException;
import java.lang.reflect.Method;
import java.lang.reflect.Proxy;
import java.util.ArrayList;
import java.util.Iterator;
import java.util.concurrent.Executor;
import java.util.function.Function;

/** Loaded under the application's SDK loader. Google classes are compile-only dependencies. */
public final class LocationAdapter {
    private static final int MAX_CALLBACKS = 1024;
    private static final ArrayList<Entry> callbacks = new ArrayList<>();
    private static boolean callbackLimitReached;
    private static final class Entry {
        final WeakReference<Object> original, wrapper;
        final Class<?> kind;
        Entry(Object original, Object wrapper, Class<?> kind) {
            this.original = new WeakReference<>(original);
            this.wrapper = new WeakReference<>(wrapper);
            this.kind = kind;
        }
    }
    private static Location mapped(Location source, Function<Location, Location> map) {
        return source == null ? null : map.apply(source);
    }
    private static synchronized Object callback(Object source, Class<?> kind, Function<Location, Location> map, boolean create) {
        if (source == null) return null;
        for (Iterator<Entry> it = callbacks.iterator(); it.hasNext();) {
            Entry entry = it.next();
            Object key = entry.original.get(), wrapper = entry.wrapper.get();
            if (key == null || wrapper == null) { it.remove(); continue; }
            if (key == source && entry.kind == kind) return wrapper;
        }
        if (!create || callbackLimitReached) return source;
        if (callbacks.size() >= MAX_CALLBACKS) {
            // Do not later change a transparently registered callback's identity.
            callbackLimitReached = true;
            return source;
        }
        final Object wrapper;
        if (kind == LocationListener.class && source instanceof LocationListener) {
            LocationListener original = (LocationListener) source;
            wrapper = (LocationListener) location -> original.onLocationChanged(mapped(location, map));
        } else if (kind == LocationCallback.class && source instanceof LocationCallback) {
            LocationCallback original = (LocationCallback) source;
            wrapper = new LocationCallback() {
                @Override public void onLocationResult(LocationResult result) {
                    if (result == null) { original.onLocationResult(null); return; }
                    ArrayList<Location> values = new ArrayList<>();
                    for (Location location : result.getLocations()) values.add(mapped(location, map));
                    original.onLocationResult(LocationResult.create(values));
                }
                @Override public void onLocationAvailability(LocationAvailability availability) {
                    original.onLocationAvailability(availability);
                }
            };
        } else return source;
        callbacks.add(new Entry(source, wrapper, kind));
        return wrapper;
    }

    public static Object wrap(Object client, Function<Location, Location> map) throws Exception {
        if (client == null) return null;
        Class<?> type = Class.forName("com.google.android.gms.location.FusedLocationProviderClient", false,
            LocationAdapter.class.getClassLoader());
        if (!type.isInterface() || !type.isInstance(client)) return client;
        if (Proxy.isProxyClass(client.getClass()) && Proxy.getInvocationHandler(client) instanceof Client) return client;
        return Proxy.newProxyInstance(type.getClassLoader(), new Class<?>[]{type}, new Client(client, map));
    }
    public static synchronized String status() {
        return callbackLimitReached ? "callback_capacity_reached" : "ready";
    }
    private static final class Client implements InvocationHandler {
        final Object original;
        final Function<Location, Location> map;
        Client(Object original, Function<Location, Location> map) { this.original = original; this.map = map; }
        @Override @SuppressWarnings("unchecked")
        public Object invoke(Object proxy, Method method, Object[] arguments) throws Throwable {
            if (method.getDeclaringClass() == Object.class) {
                switch (method.getName()) {
                    case "equals": return proxy == arguments[0];
                    case "hashCode": return System.identityHashCode(proxy);
                    case "toString": return "FusedLocationProviderClient view";
                    default: break;
                }
            }
            String name = method.getName();
            Object[] args = arguments == null ? null : arguments.clone();
            if (args != null && (name.equals("requestLocationUpdates") || name.equals("removeLocationUpdates"))) {
                Class<?>[] parameters = method.getParameterTypes();
                for (int i = 0; i < parameters.length; i++) {
                    if (parameters[i] == LocationListener.class || parameters[i] == LocationCallback.class)
                        args[i] = callback(args[i], parameters[i], map, name.equals("requestLocationUpdates"));
                }
            }
            final Object result;
            try { result = method.invoke(original, args); }
            catch (InvocationTargetException error) { throw error.getCause(); }
            if ((name.equals("getLastLocation") || name.equals("getCurrentLocation")) && result instanceof Task<?>)
                return new LocationTask((Task<Location>) result, map);
            return result;
        }
    }

    /** Delegate scheduling, lifecycle cancellation and failure state to the original Task. */
    private static final class LocationTask extends Task<Location> {
        final Task<Location> original;
        final Function<Location, Location> map;
        LocationTask(Task<Location> original, Function<Location, Location> map) { this.original = original; this.map = map; }
        @Override public boolean isComplete() { return original.isComplete(); }
        @Override public boolean isSuccessful() { return original.isSuccessful(); }
        @Override public boolean isCanceled() { return original.isCanceled(); }
        @Override public Exception getException() { return original.getException(); }
        @Override public Location getResult() { return mapped(original.getResult(), map); }
        @Override public <X extends Throwable> Location getResult(Class<X> type) throws X { return mapped(original.getResult(type), map); }
        private OnSuccessListener<Location> success(OnSuccessListener<? super Location> listener) {
            return listener == null ? null : value -> listener.onSuccess(mapped(value, map));
        }
        private OnCompleteListener<Location> complete(OnCompleteListener<Location> listener) {
            return listener == null ? null : ignored -> listener.onComplete(this);
        }
        @Override public Task<Location> addOnSuccessListener(OnSuccessListener<? super Location> listener) { original.addOnSuccessListener(success(listener)); return this; }
        @Override public Task<Location> addOnSuccessListener(Executor executor, OnSuccessListener<? super Location> listener) { original.addOnSuccessListener(executor, success(listener)); return this; }
        @Override public Task<Location> addOnSuccessListener(Activity activity, OnSuccessListener<? super Location> listener) { original.addOnSuccessListener(activity, success(listener)); return this; }
        @Override public Task<Location> addOnCompleteListener(OnCompleteListener<Location> listener) { original.addOnCompleteListener(complete(listener)); return this; }
        @Override public Task<Location> addOnCompleteListener(Executor executor, OnCompleteListener<Location> listener) { original.addOnCompleteListener(executor, complete(listener)); return this; }
        @Override public Task<Location> addOnCompleteListener(Activity activity, OnCompleteListener<Location> listener) { original.addOnCompleteListener(activity, complete(listener)); return this; }
        @Override public Task<Location> addOnFailureListener(OnFailureListener listener) { original.addOnFailureListener(listener); return this; }
        @Override public Task<Location> addOnFailureListener(Executor executor, OnFailureListener listener) { original.addOnFailureListener(executor, listener); return this; }
        @Override public Task<Location> addOnFailureListener(Activity activity, OnFailureListener listener) { original.addOnFailureListener(activity, listener); return this; }
        @Override public Task<Location> addOnCanceledListener(OnCanceledListener listener) { original.addOnCanceledListener(listener); return this; }
        @Override public Task<Location> addOnCanceledListener(Executor executor, OnCanceledListener listener) { original.addOnCanceledListener(executor, listener); return this; }
        @Override public Task<Location> addOnCanceledListener(Activity activity, OnCanceledListener listener) { original.addOnCanceledListener(activity, listener); return this; }
        private <R> Continuation<Location, R> continuation(Continuation<Location, R> next) {
            return next == null ? null : ignored -> next.then(this);
        }
        private <R> SuccessContinuation<Location, R> successContinuation(SuccessContinuation<Location, R> next) {
            return next == null ? null : value -> next.then(mapped(value, map));
        }
        @Override public <R> Task<R> continueWith(Continuation<Location, R> next) { return original.continueWith(continuation(next)); }
        @Override public <R> Task<R> continueWith(Executor executor, Continuation<Location, R> next) { return original.continueWith(executor, continuation(next)); }
        @Override public <R> Task<R> continueWithTask(Continuation<Location, Task<R>> next) { return original.continueWithTask(continuation(next)); }
        @Override public <R> Task<R> continueWithTask(Executor executor, Continuation<Location, Task<R>> next) { return original.continueWithTask(executor, continuation(next)); }
        @Override public <R> Task<R> onSuccessTask(SuccessContinuation<Location, R> next) { return original.onSuccessTask(successContinuation(next)); }
        @Override public <R> Task<R> onSuccessTask(Executor executor, SuccessContinuation<Location, R> next) { return original.onSuccessTask(executor, successContinuation(next)); }
    }
}
