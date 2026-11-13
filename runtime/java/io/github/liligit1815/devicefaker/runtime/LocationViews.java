package io.github.liligit1815.devicefaker.runtime;

import android.location.Location;
import java.lang.reflect.Method;
import java.util.ArrayList;
import java.util.List;
import org.json.JSONObject;

/** Maps framework delivery boundaries, leaving registration and cancellation to Android. */
final class LocationViews {
    static final String[] KEYS = {"latitude", "longitude", "altitude", "accuracy"};
    private final double latitude, longitude;
    private final Double altitude;
    private final Float accuracy;
    private volatile boolean enabled;

    LocationViews(JSONObject p) throws Exception {
        latitude = p.getDouble("latitude");
        longitude = p.getDouble("longitude");
        altitude = p.isNull("altitude") ? null : p.getDouble("altitude");
        accuracy = p.isNull("accuracy") ? null : (float) p.getDouble("accuracy");
        if (!Double.isFinite(latitude) || Math.abs(latitude) > 90 ||
            !Double.isFinite(longitude) || Math.abs(longitude) > 180 ||
            (altitude != null && !Double.isFinite(altitude)) ||
            (accuracy != null && (!Float.isFinite(accuracy) || accuracy <= 0))) {
            throw new IllegalArgumentException("Invalid location profile");
        }
    }

    Location copy(Location source) {
        if (source == null) return null;
        Location result = new Location(source);
        result.setLatitude(latitude);
        result.setLongitude(longitude);
        if (altitude != null) result.setAltitude(altitude);
        if (accuracy != null) result.setAccuracy(accuracy);
        return result;
    }

    private Object copyBatch(Object source) {
        if (!(source instanceof List<?>)) return source;
        List<?> input = (List<?>) source;
        // Do not change unfamiliar payloads or turn malformed input into success.
        for (Object item : input) if (!(item instanceof Location)) return source;
        ArrayList<Location> output = new ArrayList<>(input.size());
        for (Object item : input) output.add(copy((Location) item));
        return output;
    }

    static boolean install(JSONObject p) {
        try {
            LocationViews view = new LocationViews(p);
            ClassLoader boot = ClassLoader.getSystemClassLoader();
            Class<?> manager = Class.forName("android.location.LocationManager", false, boot);
            Class<?> current = Class.forName("android.location.LocationManager$GetCurrentLocationTransport", false, boot);
            Class<?> listener = Class.forName("android.location.LocationManager$LocationListenerTransport", false, boot);
            Class<?> complete = Class.forName("android.os.IRemoteCallback", false, boot);
            Method one = PlatformReflection.method(current, "onLocation", Location.class);
            Method batch = PlatformReflection.method(listener, "onLocationChanged", List.class, complete);
            if (one.getReturnType() != void.class || batch.getReturnType() != void.class) return false;
            ArrayList<Method> last = new ArrayList<>();
            for (Method method : PlatformReflection.methods(manager)) {
                if (method.getReturnType() == Location.class &&
                    (method.getName().equals("getLastKnownLocation") || method.getName().equals("getLastLocation"))) last.add(method);
            }
            if (last.isEmpty()) return false;
            // Resolve every required entry before patching. Partial failures leave
            // already-installed callbacks resident, disabled and passing through.
            for (Method method : last) {
                if (!HookBridge.install(method, call -> {
                    Object original = call.original();
                    return view.enabled && original instanceof Location ? view.copy((Location) original) : original;
                })) return false;
            }
            if (!HookBridge.install(one, call -> {
                if (view.enabled && call.args[0] instanceof Location) call.args[0] = view.copy((Location) call.args[0]);
                return call.original();
            })) return false;
            if (!HookBridge.install(batch, call -> {
                if (view.enabled) call.args[0] = view.copyBatch(call.args[0]);
                return call.original();
            })) return false;
            view.enabled = true;
            return true;
        } catch (Throwable failure) {
            return false;
        }
    }
}
