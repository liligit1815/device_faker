#!/system/bin/sh
MODDIR=${0%/*}
umask 077
mkdir -p /data/adb/device_faker_ext/logs
"$MODDIR/bin/df_guardian" --watch "$MODDIR" </dev/null >>/data/adb/device_faker_ext/logs/recovery.log 2>&1 &
