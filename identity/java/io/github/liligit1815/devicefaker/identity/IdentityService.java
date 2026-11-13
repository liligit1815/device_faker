package io.github.liligit1815.devicefaker.identity;

import android.content.pm.PackageInfo;
import android.content.pm.PackageManager;
import android.content.pm.Signature;
import android.content.pm.SigningInfo;
import android.net.LocalServerSocket;
import android.net.LocalSocket;
import android.net.LocalSocketAddress;
import android.os.Process;
import android.system.Os;
import android.system.OsConstants;
import android.system.StructStat;
import java.io.DataInputStream;
import java.io.DataOutputStream;
import java.io.File;
import java.io.FileDescriptor;
import java.io.FileOutputStream;
import java.lang.reflect.InvocationTargetException;
import java.lang.reflect.Method;
import java.nio.ByteBuffer;
import java.nio.channels.FileLock;
import java.nio.charset.CodingErrorAction;
import java.nio.charset.StandardCharsets;
import java.security.MessageDigest;
import java.util.Arrays;
import java.util.TreeSet;
import java.util.UUID;
import java.util.concurrent.ArrayBlockingQueue;
import java.util.concurrent.ThreadPoolExecutor;
import java.util.concurrent.TimeUnit;
import org.json.JSONArray;
import org.json.JSONObject;

/** Root-only, read-only package-manager bridge, outside every target app/zygote. */
public final class IdentityService {
    private static final int MAX_FRAME = 16384;
    private static final String SOCKET = "/data/adb/device_faker_ext/identity/service.sock";
    private final Object packages;
    private final Method query;
    private final boolean longFlags;

    private IdentityService() throws Exception {
        Class<?> globals = Class.forName("android.app.AppGlobals");
        Method getter = globals.getDeclaredMethod("getPackageManager"); getter.setAccessible(true);
        packages = getter.invoke(null);
        if (packages == null) throw new IllegalStateException("package_service_unavailable");
        Class<?> api = Class.forName("android.content.pm.IPackageManager");
        Method found;
        boolean wide;
        try { found = api.getMethod("getPackageInfo", String.class, long.class, int.class); wide = true; }
        catch (NoSuchMethodException older) { found = api.getMethod("getPackageInfo", String.class, int.class, int.class); wide = false; }
        found.setAccessible(true); query = found; longFlags = wide;
    }

    static boolean packageName(String value) {
        return value != null && value.length() <= 255 && value.matches("[A-Za-z_][A-Za-z0-9_]*(\\.[A-Za-z_][A-Za-z0-9_]*)+");
    }
    private static String[] hashes(Signature[] values) throws Exception {
        if (values == null || values.length == 0 || values.length > 32) throw new IllegalStateException("missing_signers");
        TreeSet<String> result = new TreeSet<>();
        for (Signature signature : values) {
            byte[] certificate = signature.toByteArray();
            if (certificate.length == 0 || certificate.length > 1048576) throw new IllegalStateException("invalid_certificate");
            byte[] digest = MessageDigest.getInstance("SHA-256").digest(certificate);
            StringBuilder hex = new StringBuilder(64);
            for (byte item : digest) { hex.append(Character.forDigit((item >>> 4) & 15, 16)); hex.append(Character.forDigit(item & 15, 16)); }
            result.add(hex.toString());
        }
        if (result.size() != values.length) throw new IllegalStateException("duplicate_signers");
        return result.toArray(new String[0]);
    }

    private JSONObject lookup(String name, int user) throws Exception {
        if (!packageName(name) || user < 0 || user > 21473) throw new IllegalArgumentException("invalid_target");
        // Query the live binder API, not an on-disk settings snapshot or app-side cache.
        Object flags = longFlags ? (Object) Long.valueOf(PackageManager.GET_SIGNING_CERTIFICATES) : Integer.valueOf(PackageManager.GET_SIGNING_CERTIFICATES);
        PackageInfo info;
        try { info = (PackageInfo) query.invoke(packages, name, flags, user); }
        catch (InvocationTargetException failure) { throw new IllegalStateException("package_query_failed"); }
        if (info == null || info.applicationInfo == null || !name.equals(info.packageName)) throw new IllegalStateException("not_installed");
        if (info.sharedUserId != null) throw new IllegalStateException("unsupported_shared_uid");
        int uid = info.applicationInfo.uid;
        if (uid < 0 || uid / 100000 != user || uid % 100000 < 10000 || uid % 100000 >= 99000) throw new IllegalStateException("unsupported_uid");
        SigningInfo signing = info.signingInfo;
        if (signing == null) throw new IllegalStateException("missing_signers");
        String[] current = hashes(signing.getApkContentsSigners());
        String[] history = signing.hasMultipleSigners() ? new String[0] : hashes(signing.getSigningCertificateHistory());
        if ((current.length > 1) != signing.hasMultipleSigners()) throw new IllegalStateException("invalid_signing_info");
        if (current.length == 1 && !Arrays.asList(history).contains(current[0])) throw new IllegalStateException("invalid_signing_history");
        return new JSONObject().put("package", name).put("user", user).put("uid", uid)
            .put("signers", new JSONArray(current)).put("history", new JSONArray(history));
    }

    private void handle(LocalSocket connection) {
        try (LocalSocket socket = connection) {
            if (socket.getPeerCredentials().getUid() != 0) return;
            socket.setSoTimeout(500);
            DataInputStream input = new DataInputStream(socket.getInputStream());
            int length = input.readInt();
            if (length <= 0 || length > MAX_FRAME) return;
            byte[] bytes = new byte[length]; input.readFully(bytes);
            String text = StandardCharsets.UTF_8.newDecoder().onMalformedInput(CodingErrorAction.REPORT)
                .onUnmappableCharacter(CodingErrorAction.REPORT).decode(ByteBuffer.wrap(bytes)).toString();
            JSONObject request = new JSONObject(text);
            if (request.length() != 4 || !(request.get("version") instanceof Integer) || request.getInt("version") != 1) return;
            String id = request.getString("request_id");
            if (!id.matches("[0-9a-f]{32}")) return;
            Object rawUser = request.get("user");
            if (!(rawUser instanceof Integer)) return;
            JSONObject response = new JSONObject().put("version", 1).put("request_id", id);
            try { response.put("record", lookup(request.getString("package"), (Integer) rawUser)); }
            catch (Exception failure) { response.put("error", reason(failure)); }
            byte[] reply = response.toString().getBytes(StandardCharsets.UTF_8);
            if (reply.length > MAX_FRAME) return;
            DataOutputStream output = new DataOutputStream(socket.getOutputStream());
            output.writeInt(reply.length); output.write(reply); output.flush();
        } catch (Exception failure) {
            // Malformed/unavailable queries fail closed. Never log certificate or profile data.
        }
    }

    private static String reason(Exception failure) {
        String value = failure.getMessage();
        return value != null && value.matches("[a-z_]{1,40}") ? value : "lookup_unavailable";
    }
    private static boolean disabled(File module) {
        return !new File(module, "module.prop").isFile() || new File(module, "disable").exists() || new File(module, "remove").exists();
    }
    private void serve(File module, String path) throws Exception {
        if (!module.isAbsolute() || disabled(module)) throw new IllegalStateException("module_unavailable");
        final int owner = Os.getppid();
        if (owner <= 1) throw new IllegalStateException("service_owner_unavailable");
        File directory = new File(path).getParentFile();
        if (!directory.isAbsolute() || !directory.getCanonicalPath().equals(directory.getPath())) throw new IllegalArgumentException("invalid_socket_directory");
        if (!directory.exists()) { if (!directory.mkdir()) throw new IllegalStateException("socket_directory_failed"); Os.chmod(directory.getPath(), 0700); }
        StructStat dir = Os.lstat(directory.getPath());
        if (!OsConstants.S_ISDIR(dir.st_mode) || dir.st_uid != 0 || (dir.st_mode & 0077) != 0) throw new IllegalStateException("untrusted_socket_directory");
        FileDescriptor lockFd = Os.open(new File(directory, "service.lock").getPath(), OsConstants.O_CREAT | OsConstants.O_RDWR | OsConstants.O_CLOEXEC | OsConstants.O_NOFOLLOW, 0600);
        try (FileOutputStream lockFile = new FileOutputStream(lockFd); FileLock lock = lockFile.getChannel().tryLock()) {
            StructStat lockStat = Os.fstat(lockFd);
            if (!OsConstants.S_ISREG(lockStat.st_mode) || lockStat.st_uid != 0 || lockStat.st_nlink != 1 || (lockStat.st_mode & 0077) != 0) throw new IllegalStateException("untrusted_lock_file");
            if (lock == null) throw new IllegalStateException("already_running");
            if (new File(path).exists()) {
                StructStat old = Os.lstat(path);
                if (!OsConstants.S_ISSOCK(old.st_mode) || old.st_uid != 0) throw new IllegalStateException("untrusted_socket_path");
                if (!new File(path).delete()) throw new IllegalStateException("stale_socket_cleanup_failed");
            }
            ThreadPoolExecutor workers = new ThreadPoolExecutor(2, 4, 10, TimeUnit.SECONDS, new ArrayBlockingQueue<>(8), runnable -> {
                Thread thread = new Thread(runnable, "df-identity-query"); thread.setDaemon(true); return thread;
            });
            long ownInode = 0;
            try (LocalSocket endpoint = new LocalSocket()) {
                endpoint.bind(new LocalSocketAddress(path, LocalSocketAddress.Namespace.FILESYSTEM)); Os.chmod(path, 0600);
                ownInode = Os.lstat(path).st_ino;
                try (LocalServerSocket server = new LocalServerSocket(endpoint.getFileDescriptor())) {
                    Thread watcher = new Thread(() -> {
                        try { while (!disabled(module) && Os.getppid() == owner) Thread.sleep(500); }
                        catch (InterruptedException ignored) { Thread.currentThread().interrupt(); }
                        // close() alone does not wake a concurrent accept() on Android AF_UNIX.
                        try { Os.shutdown(server.getFileDescriptor(), OsConstants.SHUT_RDWR); }
                        catch (Exception ignored) { }
                        try { server.close(); } catch (Exception ignored) { }
                    }, "df-identity-lifecycle");
                    watcher.setDaemon(true); watcher.start();
                    System.out.println("identity_service_ready pid=" + Process.myPid());
                    while (!disabled(module) && Os.getppid() == owner) {
                        LocalSocket socket;
                        try { socket = server.accept(); }
                        catch (java.io.IOException closed) { if (disabled(module) || Os.getppid() != owner) break; throw closed; }
                        if (socket.getPeerCredentials().getUid() != 0) { socket.close(); continue; }
                        try { workers.execute(() -> handle(socket)); }
                        catch (java.util.concurrent.RejectedExecutionException busy) { socket.close(); }
                    }
                }
            } finally {
                workers.shutdownNow();
                if (ownInode != 0 && new File(path).exists()) {
                    StructStat current = Os.lstat(path);
                    if (current.st_ino == ownInode && current.st_uid == 0 && OsConstants.S_ISSOCK(current.st_mode)) new File(path).delete();
                }
            }
        }
    }

    public static void main(String[] args) {
        try {
            if (Process.myUid() != 0) throw new SecurityException("root_required");
            IdentityService service = new IdentityService();
            if (args.length >= 2 && args[0].equals("--serve")) {
                if (args.length > 3) throw new IllegalArgumentException("invalid_arguments");
                service.serve(new File(args[1]), args.length == 3 ? args[2] : SOCKET);
            } else if (args.length >= 2 && args.length <= 257 && args[0].equals("--query")) {
                JSONObject records = new JSONObject(), errors = new JSONObject();
                for (int i = 1; i < args.length; i++) {
                    String key = args[i]; int at = key.lastIndexOf('@');
                    try {
                        if (at < 1 || !key.substring(at + 1).matches("0|[1-9][0-9]{0,4}")) throw new IllegalArgumentException("invalid_target");
                        records.put(key, service.lookup(key.substring(0, at), Integer.parseInt(key.substring(at + 1))));
                    } catch (Exception failure) { errors.put(key, reason(failure)); }
                }
                System.out.println(new JSONObject().put("version", 1).put("revision", UUID.randomUUID().toString()).put("records", records).put("errors", errors));
            } else throw new IllegalArgumentException("invalid_arguments");
        } catch (Exception failure) { System.err.println("identity_service: " + reason(failure)); System.exit(1); }
    }
}
