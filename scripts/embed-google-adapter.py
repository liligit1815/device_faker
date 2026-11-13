"""Embed only our adapter's DEX; never redistribute Google SDK implementations in the module."""
import base64
from pathlib import Path
import struct
import sys

data = Path(sys.argv[1]).read_bytes()
assert data.startswith(b'dex\n')
strings_count, strings_offset, types_count, types_offset = struct.unpack_from('<4I', data, 56)
classes_count, classes_offset = struct.unpack_from('<2I', data, 96)
assert classes_count > 0, 'Adapter DEX has no implementation classes'

def string(index):
    assert index < strings_count
    offset, = struct.unpack_from('<I', data, strings_offset + index * 4)
    while data[offset] & 128:
        offset += 1
    offset += 1
    return data[offset:data.index(0, offset)].decode('ascii')

for index in range(classes_count):
    type_index, = struct.unpack_from('<I', data, classes_offset + index * 32)
    assert type_index < types_count
    name_index, = struct.unpack_from('<I', data, types_offset + type_index * 4)
    assert string(name_index).startswith('Lio/github/liligit1815/devicefaker/google/'), 'Foreign class in adapter DEX'
encoded = base64.b64encode(data).decode('ascii')
chunks = ',\n'.join('"' + encoded[i:i + 16000] + '"' for i in range(0, len(encoded), 16000))
Path(sys.argv[2]).write_text('''package io.github.liligit1815.devicefaker.runtime;
final class GoogleAdapterDex {
    static byte[] bytes() {
        String[] chunks = {''' + chunks + '''};
        return android.util.Base64.decode(String.join("", chunks), android.util.Base64.DEFAULT);
    }
}
''', encoding='utf-8')
print(f'Embedded {classes_count} owned adapter classes ({len(data)} bytes); no Google SDK classes')
