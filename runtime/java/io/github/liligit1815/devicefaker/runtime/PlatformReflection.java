package io.github.liligit1815.devicefaker.runtime;

import java.lang.reflect.Constructor;
import java.lang.reflect.Field;
import java.lang.reflect.Method;
import java.util.Arrays;
import java.util.HashMap;

/** Resolves boot-class members for this runtime without changing app-wide hidden API policy. */
final class PlatformReflection {
    private static final ClassLoader PLATFORM = android.os.Build.class.getClassLoader();
    private static final HashMap<Class<?>, Entry> cache = new HashMap<>();
    private static final class Entry {
        Method[] methods;
        Field[] fields;
        Constructor<?>[] constructors;
    }
    private static Entry entry(Class<?> type) throws ReflectiveOperationException {
        synchronized (cache) {
            Entry entry = cache.get(type);
            if (entry == null) {
                if (cache.size() >= 128) throw new ReflectiveOperationException("Platform member cache capacity reached");
                entry = new Entry(); cache.put(type, entry);
            }
            return entry;
        }
    }
    static Method[] methods(Class<?> type) throws ReflectiveOperationException {
        if (type.getClassLoader() != PLATFORM) return type.getDeclaredMethods();
        Entry entry = entry(type);
        synchronized (entry) {
            if (entry.methods == null) entry.methods = (Method[]) members(type, 0);
            return entry.methods.clone();
        }
    }
    static Method method(Class<?> type, String name, Class<?>... parameters) throws ReflectiveOperationException {
        Method selected = null;
        for (Method method : methods(type)) {
            if (method.getName().equals(name) && Arrays.equals(method.getParameterTypes(), parameters)) {
                if (selected == null || selected.getReturnType().isAssignableFrom(method.getReturnType())) selected = method;
            }
        }
        if (selected != null) { selected.setAccessible(true); return selected; }
        throw new NoSuchMethodException(type.getName() + "." + name);
    }
    static Field[] fields(Class<?> type) throws ReflectiveOperationException {
        if (type.getClassLoader() != PLATFORM) return type.getDeclaredFields();
        Entry entry = entry(type);
        synchronized (entry) {
            if (entry.fields == null) entry.fields = (Field[]) members(type, 1);
            return entry.fields.clone();
        }
    }
    static Field field(Class<?> type, String name) throws ReflectiveOperationException {
        for (Field field : fields(type)) if (field.getName().equals(name)) { field.setAccessible(true); return field; }
        throw new NoSuchFieldException(type.getName() + "." + name);
    }
    @SuppressWarnings("unchecked")
    static <T> Constructor<T> constructor(Class<T> type, Class<?>... parameters) throws ReflectiveOperationException {
        if (type.getClassLoader() != PLATFORM) return type.getDeclaredConstructor(parameters);
        Entry entry = entry(type);
        synchronized (entry) {
            if (entry.constructors == null) entry.constructors = (Constructor<?>[]) members(type, 2);
            for (Constructor<?> constructor : entry.constructors) if (Arrays.equals(constructor.getParameterTypes(), parameters)) {
                constructor.setAccessible(true); return (Constructor<T>) constructor;
            }
        }
        throw new NoSuchMethodException(type.getName() + ".<init>");
    }
    private static native Object[] members(Class<?> type, int kind) throws ReflectiveOperationException;
}
