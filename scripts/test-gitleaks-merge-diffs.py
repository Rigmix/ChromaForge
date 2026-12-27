"""Synthetic noncredential regression: a value added only by a merge must be detected."""
import hashlib
from pathlib import Path
import string
import subprocess
import sys

scanner, root, config, ignore = map(Path, sys.argv[1:])
root.mkdir(exist_ok=False)


def git(*args):
    return subprocess.check_output(['git', '-C', str(root), '-c', 'user.name=Fixture',
                                    '-c', 'user.email=fixture@example.invalid', *args],
                                   stderr=subprocess.DEVNULL, text=True).strip()


git('init', '--initial-branch=main', '--object-format=sha256')
(root/'base.txt').write_text('base\n', encoding='utf-8')
git('add', 'base.txt')
git('commit', '-m', 'base')
git('switch', '-c', 'side')
(root/'side.txt').write_text('side\n', encoding='utf-8')
git('add', 'side.txt')
git('commit', '-m', 'side')
git('switch', 'main')
(root/'main.txt').write_text('main\n', encoding='utf-8')
git('add', 'main.txt')
git('commit', '-m', 'main')
git('merge', '--no-ff', '--no-commit', 'side')
# Construct a deterministic synthetic pattern; never a real credential or output value.
alphabet = string.ascii_letters + string.digits
fixture = 'ghp' + '_' + ''.join(alphabet[b % len(alphabet)] for b in hashlib.shake_256(b'noncredential fixture').digest(36))
(root/'merge.txt').write_text('github_token=' + fixture + '\n', encoding='utf-8')
git('add', 'merge.txt')
git('commit', '-m', 'merge-only fixture')
head = git('rev-parse', 'HEAD')
results = []
for opts in (f'--root {head}', f'--root --diff-merges=separate {head}'):
    scan = subprocess.run([str(scanner), 'git', '--config', str(config),
                           '--gitleaks-ignore-path', str(ignore), '--ignore-gitleaks-allow',
                           '--log-opts=' + opts, '--exit-code=23', '--redact=100', '--no-banner', '--no-color',
                           str(root)], capture_output=True, timeout=30)
    results.append(scan.returncode)
if results != [0, 23]:
    raise SystemExit(f'Synthetic merge-only regression failed: exit codes {results}')
print('Synthetic merge-only regression: default diff exit 0, separate merge diff finding exit 23')
