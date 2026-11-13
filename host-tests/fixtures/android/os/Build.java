package android.os;

// Deliberately omit SOC_MODEL to exercise unsupported-field preflight handling.
public final class Build {
    public static String MANUFACTURER = "real-manufacturer";
    public static String BRAND = "real-brand";
    public static String MODEL = "real-model";
    public static String DEVICE = "real-device";
    public static String PRODUCT = "real-product";
    public static String HARDWARE = "real-hardware";
    public static String BOARD = "real-board";
    public static String FINGERPRINT = "real-fingerprint";
    public static String ID = "real-id";
    public static String DISPLAY = "real-display";
    public static String TYPE = "real-type";
    public static String TAGS = "real-tags";
    public static final class VERSION {
        public static String RELEASE = "real-release";
        public static String INCREMENTAL = "real-incremental";
        public static String SECURITY_PATCH = "real-patch";
        public static String SDK = "31";
        public static int SDK_INT = 31;
    }
}
