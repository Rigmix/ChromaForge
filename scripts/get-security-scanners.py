"""Download pinned Windows x64 portable scanners into a new owned directory."""
import argparse
import hashlib
from pathlib import Path
import tarfile
from urllib.request import urlopen
import zipfile

FILES = {
    'gitleaks_8.30.1_windows_x64.zip': ('https://github.com/gitleaks/gitleaks/releases/download/v8.30.1/', 8438883, 'd29144deff3a68aa93ced33dddf84b7fdc26070add4aa0f4513094c8332afc4e'),
    'gitleaks_8.30.1_checksums.txt': ('https://github.com/gitleaks/gitleaks/releases/download/v8.30.1/', 999, '061476c21adaf5441516f96f185c1a4706a83cd6329b9b38762271b3d4a52fae'),
    'cargo-deny-0.22.3-x86_64-pc-windows-msvc.tar.gz': ('https://github.com/EmbarkStudios/cargo-deny/releases/download/0.22.3/', 4887964, '244ce1116e926a0c16dec32fffcaac92f6580c14768c8609c3be6861291d724c'),
    'cargo-deny-0.22.3-x86_64-pc-windows-msvc.tar.gz.sha256': ('https://github.com/EmbarkStudios/cargo-deny/releases/download/0.22.3/', 64, 'c00eb1eb8ff01468ba8b3f0e09050f216d1c100d229a46d74897a5deca70f2fa'),
}
EXECUTABLES = {
    'gitleaks.exe': '17157e2ee8b76fc8b1d8bee607a250e34b8a8023c8bc81822d4b5ee4d78fcb7c',
    'cargo-deny.exe': '634edbb3b40146edad493c73167f40d39f83635488282b2ee16ce122119b2552',
}


def require(condition, message):
    if not condition:
        raise ValueError(message)


def sha(data):
    return hashlib.sha256(data).hexdigest()


def provision(root):
    require(root.is_absolute(), 'Use absolute owned scratch directory')
    root.mkdir(exist_ok=False)
    for name, (base, size, expected) in FILES.items():
        with urlopen(base + name, timeout=120) as response:
            data = response.read(size + 1)
        require(len(data) == size and sha(data) == expected, f'Scanner download mismatch: {name}')
        (root/name).write_bytes(data)
    gitleaks = 'gitleaks_8.30.1_windows_x64.zip'
    deny = 'cargo-deny-0.22.3-x86_64-pc-windows-msvc.tar.gz'
    checks = (root/'gitleaks_8.30.1_checksums.txt').read_text().splitlines()
    require([line.split()[0].lower() for line in checks if line.split()[-1:] == [gitleaks]] == [FILES[gitleaks][2]], 'Gitleaks publisher checksum mismatch')
    require((root/(deny+'.sha256')).read_text().strip().lower() == FILES[deny][2], 'Cargo Deny publisher checksum mismatch')
    with zipfile.ZipFile(root/gitleaks) as archive:
        members = [m for m in archive.infolist() if m.filename.endswith('gitleaks.exe') and not m.is_dir()]
        require(len(members) == 1, 'Unexpected Gitleaks archive')
        binaries = {'gitleaks.exe': archive.read(members[0])}
    with tarfile.open(root/deny) as archive:
        members = [m for m in archive.getmembers() if m.name.endswith('/cargo-deny.exe') and m.isfile()]
        require(len(members) == 1, 'Unexpected Cargo Deny archive')
        binaries['cargo-deny.exe'] = archive.extractfile(members[0]).read()
    for name, data in binaries.items():
        require(sha(data) == EXECUTABLES[name], f'Scanner executable mismatch: {name}')
        with (root/name).open('xb') as f:
            f.write(data)
        print(f'{name}: SHA-256 {EXECUTABLES[name]}')


if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('root', type=Path)
    provision(parser.parse_args().root)
