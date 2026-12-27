"""Compare a regenerated source archive inventory to the reviewed record."""
import json
from pathlib import Path
import sys

expected = json.loads(Path('docs/evidence/windows-source-license-inventory-20261227.json').read_text(encoding='utf-8-sig'))
actual = json.loads(Path(sys.argv[1]).read_text(encoding='utf-8-sig'))
if actual != expected:
    raise SystemExit('Exact source inventory differs; review dependency/asset changes and update evidence before proceeding.')
# Known declarations in the reviewed lock inventory. Not a legal license grant.
recognized = {'MIT', 'Apache-2.0 OR MIT', 'Apache-2.0', 'BSD-3-Clause', 'ISC'}
if any(row.get('license') not in recognized for row in actual['npm']):
    raise SystemExit('Unreviewed npm source license declaration')
print('Exact regenerated source archive and asset inventory matches; npm declarations recognized.')
