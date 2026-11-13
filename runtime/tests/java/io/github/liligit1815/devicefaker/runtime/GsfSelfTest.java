package io.github.liligit1815.devicefaker.runtime;

import android.database.CharArrayBuffer;
import android.database.Cursor;
import android.database.MatrixCursor;
import java.nio.charset.StandardCharsets;

public final class GsfSelfTest {
    private static int checks;
    private static void equal(Object expected, Object actual) {
        if (!java.util.Objects.equals(expected, actual)) throw new AssertionError("GSF check " + checks + " failed");
        checks++;
    }
    public static String run() {
        for (String key : new String[]{"name", "key"}) {
        for (String id : new String[]{"0", "00123456789", "9223372036854775808", "18446744073709551615"}) {
            MatrixCursor raw = new MatrixCursor(new String[]{"extra", "value", key});
            raw.addRow(new Object[]{"untouched", "7", "android_id"});
            raw.addRow(new Object[]{"untouched", "unchanged", "other"});
            raw.addRow(new Object[]{"untouched", null, "android_id"});
            raw.addRow(new Object[]{"untouched", "", "android_id"});
            RuntimeBootstrap.GsfCursor c = new RuntimeBootstrap.GsfCursor(raw, id);
            equal(true, c.isBeforeFirst()); equal(4, c.getCount()); c.moveToFirst();
            equal(id, c.getString(1)); equal("untouched", c.getString(0));
            equal(Long.parseUnsignedLong(id), c.getLong(1));
            equal((int) Long.parseUnsignedLong(id), c.getInt(1));
            equal((short) Long.parseUnsignedLong(id), c.getShort(1));
            equal(Float.parseFloat(id), c.getFloat(1)); equal(Double.parseDouble(id), c.getDouble(1));
            equal(id, new String(c.getBlob(1), StandardCharsets.UTF_8));
            equal(Cursor.FIELD_TYPE_STRING, c.getType(1)); equal(false, c.isNull(1));
            for (int size : new int[]{0, 2, 128}) {
                CharArrayBuffer buffer = new CharArrayBuffer(size); c.copyStringToBuffer(1, buffer);
                equal(id.length(), buffer.sizeCopied); equal(id, new String(buffer.data, 0, buffer.sizeCopied));
            }
            CharArrayBuffer nullData = new CharArrayBuffer((char[]) null); c.copyStringToBuffer(1, nullData);
            equal(id, new String(nullData.data, 0, nullData.sizeCopied));
            c.moveToNext(); equal("unchanged", c.getString(1));
            CharArrayBuffer other = new CharArrayBuffer(1); c.copyStringToBuffer(1, other);
            equal("unchanged", new String(other.data, 0, other.sizeCopied));
            c.moveToNext(); equal(null, c.getString(1)); equal(true, c.isNull(1));
            equal(Cursor.FIELD_TYPE_NULL, c.getType(1)); equal(0L, c.getLong(1));
            CharArrayBuffer absent = new CharArrayBuffer(8); c.copyStringToBuffer(1, absent); equal(0, absent.sizeCopied);
            equal(null, raw.getString(1)); // wrapper did not mutate provider storage
            c.moveToNext(); equal("", c.getString(1)); equal(false, c.isNull(1));
            c.copyStringToBuffer(1, absent); equal(0, absent.sizeCopied);
            c.moveToNext(); equal(true, c.isAfterLast()); c.close(); equal(true, raw.isClosed());
        }
        }
        for (String[] columns : new String[][]{{"unrelated", "value"}, {"name", "other"}, {"key", "other"}}) {
            MatrixCursor raw = new MatrixCursor(columns); raw.addRow(new Object[]{"android_id", "7"});
            RuntimeBootstrap.GsfCursor c = new RuntimeBootstrap.GsfCursor(raw, "123");
            c.moveToFirst(); equal("7", c.getString(1)); c.close();
        }
        for (String[] row : new String[][]{{"android_id", "other", "7"}, {"other", "android_id", "7"}}) {
            MatrixCursor raw = new MatrixCursor(new String[]{"name", "key", "value"}); raw.addRow(row);
            RuntimeBootstrap.GsfCursor c = new RuntimeBootstrap.GsfCursor(raw, "123");
            c.moveToFirst(); equal("7", c.getString(2)); c.close();
        }
        try (MatrixCursor raw = new MatrixCursor(new String[]{"key", "value"});
             RuntimeBootstrap.GsfCursor cursor = new RuntimeBootstrap.GsfCursor(raw, "123")) {
            equal(0, cursor.getCount()); equal(false, cursor.moveToFirst());
        }
        return "PASS " + checks + " GSF cursor checks (synthetic provider rows)";
    }
}
