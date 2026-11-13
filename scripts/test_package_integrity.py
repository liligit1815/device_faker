#!/usr/bin/env python3
"""Exercise package rejection against an actual complete build, not fake ELFs."""
import copy
from pathlib import Path
import struct
import sys
import tempfile
import zipfile
import package_integrity as product

source = Path(sys.argv[1])
with zipfile.ZipFile(source) as archive:
    entries = [(item, archive.read(item)) for item in archive.infolist()]


def rejected(label, change):
    with tempfile.TemporaryDirectory(prefix='device-faker-package-test-') as directory:
        target = Path(directory) / 'candidate.zip'
        changed = change([(copy.copy(item), data) for item, data in entries])
        with zipfile.ZipFile(target, 'w', compression=zipfile.ZIP_DEFLATED) as archive:
            for item, data in changed:
                archive.writestr(item, data)
        try:
            product.verify(target)
        except (ValueError, KeyError):
            print(f'PASS rejects {label}')
            return
        raise AssertionError(f'accepted {label}')


rejected('missing resident DEX', lambda items: [(i, b) for i, b in items if i.filename != 'runtime/runtime.dex'])
rejected('missing installation identity DEX', lambda items: [(i, b) for i, b in items if i.filename != 'identity/identity.dex'])
rejected('changed WebUI content', lambda items: [(i, b + b' changed' if i.filename == 'webroot/index.html' else b) for i, b in items])
rejected('path traversal directory', lambda items: items + [(zipfile.ZipInfo('../outside/'), b'')])


def no_execute(items):
    for item, _ in items:
        if item.filename == 'bin/df_guardian':
            item.external_attr = (0o100644 << 16)
    return items


def bad_alignment(items):
    result = []
    for item, data in items:
        if item.filename == 'runtime/arm64-v8a/libdf_runtime.so':
            data = bytearray(data)
            offset = struct.unpack_from('<Q', data, 32)[0]
            size, count = struct.unpack_from('<HH', data, 54)
            for n in range(count):
                if struct.unpack_from('<I', data, offset + n * size)[0] == 1:
                    struct.pack_into('<Q', data, offset + n * size + 48, 4096)
                    break
        result.append((item, data))
    return result


rejected('nonexecutable recovery service', no_execute)
rejected('4 KB-only native alignment', bad_alignment)
rejected('probe library in product', lambda items: items + [(zipfile.ZipInfo('runtime/probe.so'), b'probe')])
print('PASS 7 complete-package rejection checks')
