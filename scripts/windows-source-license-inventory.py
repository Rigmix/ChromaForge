"""Inventory verified Windows source archives. Never extracts or downloads packages."""
import argparse
import base64
import hashlib
import json
from pathlib import Path
import re
import subprocess
import tarfile
import tomllib

LOCKS = ['Cargo.lock', 'desktop/src-tauri/Cargo.lock',
         'platform/sqlite-profiles/Cargo.lock', 'platform/wallpaper-engine/Cargo.lock']
GRAPHS = ['native', 'mock', 'sqlite', 'wallpaper']


def require(condition, message):
    if not condition:
        raise ValueError(message)


def digest(data):
    return hashlib.sha256(data).hexdigest()


def tracked_bytes(repo, path):
    """Use canonical Git bytes, rejecting worktree content changes."""
    def git(*args):
        return subprocess.check_output(["git", "-C", str(repo), *args])
    expected = git("rev-parse", f"HEAD:{path}").strip()
    actual = git("hash-object", f"--path={path}", "--", path).strip()
    require(actual == expected, f"Input differs from tracked source: {path}")
    return git("show", f"HEAD:{path}")


def key(package):
    return (package['name'], package['version'], package['source'])


def read_member(archive, member):
    require(member.isfile(), f'Not a regular archive member: {member.name}')
    return archive.extractfile(member).read()


def inventory_archive(path, checksum, algorithm, manifest_name):
    with path.open('rb') as stream:
        require(hashlib.file_digest(stream, algorithm).hexdigest() == checksum,
                f'Archive digest mismatch: {path.name}')
    with tarfile.open(path, 'r:*') as archive:
        members = [m for m in archive.getmembers() if m.isfile()]
        manifests = [m for m in members if m.name.count('/') == 1 and m.name.endswith('/' + manifest_name)]
        require(len(manifests) == 1, f'Missing or duplicate root manifest: {path.name}')
        data = read_member(archive, manifests[0])
        manifest = tomllib.loads(data.decode('utf-8'))['package'] if manifest_name == 'Cargo.toml' else json.loads(data)
        candidates = []
        binaries = []
        for member in members:
            name = member.name.split('/', 1)[1] if '/' in member.name else member.name
            base = name.rsplit('/', 1)[-1]
            if re.match(r'(?i)^(license|licence|copying|notice|copyright|unlicense|authors|third[-_ ]?party)', base):
                candidates.append({'path': name, 'sha256': digest(read_member(archive, member))})
            if re.search(r'(?i)\.(dll|lib|exe|so|dylib|a|node)$', base):
                b = read_member(archive, member)
                binaries.append({'path': name, 'size': len(b), 'sha256': digest(b), 'git_blob_sha1': hashlib.sha1(f'blob {len(b)}\0'.encode()+b).hexdigest()})
        return {'manifest_sha256': digest(data), 'license': manifest.get('license'),
                'license_file': manifest.get('license-file'),
                'notice_candidates': sorted(candidates, key=lambda x:x['path']),
                'native_binary_candidates': sorted(binaries, key=lambda x:x['path']),
                'manifest_name': manifest['name'], 'manifest_version': manifest['version']}


def inventory(repo, cache, metadata):
    rows = {}
    input_hashes = {}
    for lock in LOCKS:
        b = tracked_bytes(repo, lock)
        input_hashes[lock] = digest(b)
        for pkg in tomllib.loads(b.decode())['package']:
            if 'source' not in pkg:
                continue
            k = key(pkg)
            row = rows.setdefault(k, {'name':k[0], 'version':k[1], 'source':k[2],
                                     'sha256':pkg['checksum'], 'locks':[], 'graphs':[]})
            require(row['sha256'] == pkg['checksum'], f'Inconsistent locked checksum: {k}')
            row['locks'].append(lock)
    for graph in GRAPHS:
        m = json.loads((metadata/f'metadata-license-{graph}.json').read_text(encoding='utf-8-sig'))
        ids = {x['id'] for x in m['resolve']['nodes']}
        for pkg in m['packages']:
            if pkg['source'] is None or pkg['id'] not in ids:
                continue
            k = key(pkg)
            require(k in rows, f'Graph package missing from locks: {k}')
            rows[k]['graphs'].append(graph)
    for row in rows.values():
        if not row['graphs']:
            row['archive_verified'] = False
            continue
        matches = list((cache/'cargo-home/registry/cache').glob(f'*/{row["name"]}-{row["version"]}.crate'))
        require(len(matches) == 1, f'Missing or ambiguous locked crate: {row["name"]}')
        ev = inventory_archive(matches[0], row['sha256'], 'sha256', 'Cargo.toml')
        require((ev.pop('manifest_name'), ev.pop('manifest_version')) == (row['name'], row['version']), 'Crate manifest mismatch')
        require(ev['license'] or ev['license_file'], 'Missing crate license declaration')
        row.update(ev, archive_verified=True)
    npm_lock = 'desktop/package-lock.json'
    b = tracked_bytes(repo, npm_lock)
    input_hashes[npm_lock] = digest(b)
    installed = json.loads((repo/'desktop/node_modules/.package-lock.json').read_text(encoding='utf-8'))['packages']
    locked = json.loads(b)['packages']
    require(set(installed) <= set(locked), 'Unexpected installed npm packages')
    npm = []
    for path, pkg in sorted(locked.items()):
        if not path:
            continue
        row = {'path':path, **{k:pkg[k] for k in ('version','resolved','integrity','license')},
               'dev': pkg.get('dev',False), 'optional': pkg.get('optional',False), 'archive_verified': False}
        if path in installed:
            require(all(installed[path].get(k)==pkg[k] for k in ('version','resolved','integrity')), f'Installed npm lock mismatch: {path}')
            algorithm, encoded = pkg['integrity'].split('-',1)
            checksum = base64.b64decode(encoded, validate=True).hex()
            archive = cache/f'npm-cache/_cacache/content-v2/{algorithm}/{checksum[:2]}/{checksum[2:4]}/{checksum[4:]}'
            ev = inventory_archive(archive, checksum, algorithm, 'package.json')
            require(ev.pop('manifest_name') == path.split('node_modules/')[-1] and ev.pop('manifest_version') == pkg['version'], f'Package manifest mismatch: {path}')
            require(ev['license']==pkg['license'], f'Npm license declaration mismatch: {path}')
            row.update(ev,archive_verified=True)
        npm.append(row)
    assets = []
    for path in ('LICENSE','desktop/src-tauri/icons/icon.svg','desktop/src-tauri/icons/icon.ico'):
        b = tracked_bytes(repo, path)
        assets.append({'path':path,'size':len(b),'sha256':digest(b)})
    return {'scope':'source archive evidence only; not an artifact SBOM or approval',
            'inputs':input_hashes, 'rust': [rows[k] for k in sorted(rows)], 'npm':npm, 'project_assets':assets}


if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--repo', type=Path, default=Path('.'))
    parser.add_argument('--cache', type=Path, required=True)
    parser.add_argument('--metadata', type=Path, required=True)
    args = parser.parse_args()
    print(json.dumps(inventory(args.repo, args.cache, args.metadata), indent=2, sort_keys=True))
