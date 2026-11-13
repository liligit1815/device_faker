"""Check the embedding guard against actual compiled adapter and SDK DEX files."""
from pathlib import Path
import subprocess
import sys
import tempfile

embed = Path(__file__).with_name('embed-google-adapter.py').resolve()
owned = Path(sys.argv[1]).resolve()
sdk = Path(sys.argv[2]).resolve()
with tempfile.TemporaryDirectory(prefix='df-google-embedding-') as directory:
    target = Path(directory) / 'Owned.java'
    success = subprocess.run([sys.executable, str(embed), str(owned), str(target)],
                             capture_output=True, text=True, check=True)
    assert target.read_text().startswith('package io.github.liligit1815.devicefaker.runtime;')
    print(success.stdout.strip())
    foreign = Path(directory) / 'Foreign.java'
    rejected = subprocess.run([sys.executable, str(embed), str(sdk), str(foreign)],
                              capture_output=True, text=True)
    assert rejected.returncode != 0 and 'Foreign class in adapter DEX' in rejected.stderr
    assert not foreign.exists()
    print('PASS owned DEX embedded and Google SDK DEX rejected without output')
