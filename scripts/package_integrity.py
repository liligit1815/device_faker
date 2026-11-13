#!/usr/bin/env python3
"""Inventory complete product packages and reject incomplete/stale-format ZIPs."""
import hashlib
import json
from pathlib import Path, PurePosixPath
import struct
import subprocess
import sys
import zipfile

REPO = Path(__file__).resolve().parent.parent
REQUIRED = {
    'module.prop', 'config.toml', 'customize.sh', 'service.sh', 'uninstall.sh',
    'zygisk/arm64-v8a.so', 'runtime/arm64-v8a/libdf_runtime.so', 'runtime/runtime.dex',
    'bin/df_guardian', 'identity/identity.dex', 'webroot/index.html', 'LICENSE', 'THIRD_PARTY.txt',
    'licenses/LSPlant.txt', 'licenses/Dobby.txt', 'licenses/xDL.txt',
    'licenses/DexBuilder.txt', 'licenses/parallel-hashmap.txt', 'licenses/NDK-NOTICE.txt',
}
NATIVE = ('zygisk/arm64-v8a.so', 'runtime/arm64-v8a/libdf_runtime.so', 'bin/df_guardian')


def digest(data):
    return hashlib.sha256(data).hexdigest()


def safe_name(name):
    path = PurePosixPath(name)
    return not path.is_absolute() and '..' not in path.parts and '\\' not in name


def git(*args):
    return subprocess.check_output(['git', '-c', f'safe.directory={REPO}', *args], cwd=REPO, text=True).strip()


def validate(files):
    missing = REQUIRED - files.keys()
    if missing:
        raise ValueError(f'missing package entries: {sorted(missing)}')
    for name, data in files.items():
        path = PurePosixPath(name)
        if not safe_name(name) or not data:
            raise ValueError(f'unsafe or empty entry: {name}')
        if 'probe' in name.lower() or 'node_modules' in path.parts or '.git' in path.parts:
            raise ValueError(f'non-product entry: {name}')
        if path.parts[0] in ('runtime', 'zygisk', 'bin', 'identity') and name not in REQUIRED:
            raise ValueError(f'unexpected runtime entry: {name}')
        if name.endswith('.sh') or name.startswith('META-INF/'):
            if b'\r' in data:
                raise ValueError(f'shell/installer line endings: {name}')
    properties = dict(line.split('=', 1) for line in files['module.prop'].decode().splitlines() if '=' in line)
    if properties.get('id') != 'device_faker_ext' or 'updateJson' in properties:
        raise ValueError('incorrect fork identity or upstream update channel')
    for name in ('runtime/runtime.dex', 'identity/identity.dex'):
        if not files[name].startswith(b'dex\n'):
            raise ValueError(f'not DEX: {name}')
    import tomllib
    defaults = tomllib.loads(files['config.toml'].decode())
    if defaults.get('apps') or defaults.get('templates') or defaults.get('default_hide_maps'):
        raise ValueError('new installs must start without selected apps or legacy mapping removal')
    for name in NATIVE:
        data = files[name]
        if len(data) < 64 or data[:6] != b'\x7fELF\x02\x01' or struct.unpack_from('<H', data, 18)[0] != 183:
            raise ValueError(f'not an AArch64 ELF: {name}')
        offset = struct.unpack_from('<Q', data, 32)[0]
        size, count = struct.unpack_from('<HH', data, 54)
        if size < 56 or not count or offset + size * count > len(data):
            raise ValueError(f'invalid ELF program headers: {name}')
        loads = 0
        for i in range(count):
            kind, _, start, address, _, file_size, _, alignment = struct.unpack_from('<IIQQQQQQ', data, offset + i * size)
            if kind == 1:
                loads += 1
                if alignment < 16384 or start % 16384 != address % 16384 or start + file_size > len(data):
                    raise ValueError(f'ELF LOAD is not 16 KB compatible: {name}')
        if not loads:
            raise ValueError(f'ELF has no LOAD segment: {name}')


def prepare(directory):
    directory = directory.resolve()
    # This command changes only the package staging tree owned by this repository.
    if not directory.is_relative_to(REPO / 'output' / '.temp'):
        raise ValueError('staging directory must be under output/.temp')
    files = {}
    for entry in sorted(directory.rglob('*')):
        if entry.is_symlink():
            raise ValueError(f'package symlink: {entry}')
        if not entry.is_file():
            continue
        name = entry.relative_to(directory).as_posix()
        if name == 'build-manifest.json':
            continue
        data = entry.read_bytes()
        if name.endswith('.sh') or name.startswith('META-INF/'):
            data = data.replace(b'\r\n', b'\n')
            entry.write_bytes(data)
        files[name] = data
    validate(files)
    revision = git('rev-parse', 'HEAD')
    # Mark locally modified builds honestly. Do not edit the source module.prop.
    dirty = bool(git('status', '--porcelain', '--untracked-files=no'))
    suffix = revision[:7] + ('-dirty' if dirty else '')
    prop = files['module.prop'].decode()
    prop = '\n'.join(line + f' ({suffix})' if line.startswith('version=') else line for line in prop.splitlines()) + '\n'
    files['module.prop'] = prop.encode()
    (directory / 'module.prop').write_bytes(files['module.prop'])
    manifest = {
        'format': 1, 'revision': revision, 'dirty': dirty,
        'minimum_api': 31, 'abi': 'arm64-v8a', 'lsposed_required': False,
        'files': {name: digest(data) for name, data in files.items()},
    }
    (directory / 'build-manifest.json').write_text(json.dumps(manifest, indent=2, sort_keys=True) + '\n')
    print(f'Validated {len(files)} product files; revision {suffix}')


def verify(archive):
    with zipfile.ZipFile(archive) as package:
        names = package.namelist()
        if not all(safe_name(name) for name in names):
            raise ValueError('unsafe ZIP entry name')
        if len(names) != len(set(names)):
            raise ValueError('duplicate ZIP entry')
        bad = package.testzip()
        if bad:
            raise ValueError(f'ZIP CRC mismatch: {bad}')
        files = {item.filename: package.read(item) for item in package.infolist() if not item.is_dir()}
        for name in ('bin/df_guardian', 'service.sh', 'customize.sh'):
            if package.getinfo(name).external_attr >> 16 & 0o111 == 0:
                raise ValueError(f'entry is not executable: {name}')
    manifest = json.loads(files.pop('build-manifest.json'))
    validate(files)
    if manifest.get('format') != 1 or manifest.get('files') != {name: digest(data) for name, data in files.items()}:
        raise ValueError('package inventory or SHA256 mismatch')
    checksum = digest(archive.read_bytes())
    archive.with_suffix(archive.suffix + '.sha256').write_text(f'{checksum}  {archive.name}\n')
    print(f'PASS complete module ZIP: {len(files)} files; SHA256 {checksum}')


if __name__ == '__main__':
    if len(sys.argv) != 3 or sys.argv[1] not in ('prepare', 'verify'):
        sys.exit('usage: package_integrity.py prepare STAGING | verify MODULE.zip')
    {'prepare': prepare, 'verify': verify}[sys.argv[1]](Path(sys.argv[2]))
