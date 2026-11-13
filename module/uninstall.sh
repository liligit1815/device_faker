#!/system/bin/sh
MODDIR=${0%/*}
# Stop the live companion from reapplying while the independent tool restores.
touch "$MODDIR/disable"
if [ -x "$MODDIR/bin/df_guardian" ]; then
    "$MODDIR/bin/df_guardian" --restore
fi
# Preserve user profiles under /data/adb/device_faker_ext for reinstallation.
# Preserve any pending recovery record as well; never erase a failed undo.
