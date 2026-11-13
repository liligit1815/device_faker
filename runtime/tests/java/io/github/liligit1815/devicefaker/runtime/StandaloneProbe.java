package io.github.liligit1815.devicefaker.runtime;
import java.nio.file.Files;
import java.nio.file.Paths;

public final class StandaloneProbe {
    private static native String run(byte[] dex, String profile);
    public static void main(String[] args) throws Exception {
        String profile = new String(Files.readAllBytes(Paths.get(args[2])), java.nio.charset.StandardCharsets.UTF_8);
        System.setProperty("df.probe.profile", profile);
        System.setProperty("df.probe.realCpuCores", Integer.toString(Runtime.getRuntime().availableProcessors()));
        System.load(args[0]);
        String maps = new String(Files.readAllBytes(Paths.get("/proc/self/maps")), java.nio.charset.StandardCharsets.UTF_8);
        if (maps.contains("lspd") || maps.contains("lsposed")) throw new AssertionError("Probe is not independent of LSPosed");
        String result = run(Files.readAllBytes(Paths.get(args[1])), profile);
        System.out.println(result);
        // SDKs can own non-daemon workers after their results have been checked.
        // This dedicated process is the test boundary; never leave it running.
        System.exit(result.startsWith("PASS ") ? 0 : 1);
    }
}
