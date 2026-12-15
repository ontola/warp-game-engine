"""Stage required offline recordings. Only edited Oggs cross the build boundary.

python engine/tools/recordings.py games/warp-theft-auto [--cooked DIR]
DIR contains <sha256>.ogg files. Supplying it or WARP_RECORDINGS_DIR makes
the archive mandatory. Otherwise use the game's own files. See audio.md.
"""
import argparse
import hashlib
import os
from pathlib import Path
import re
import tomllib


def sha(data):
    return hashlib.sha256(data).hexdigest()


def checked(data, digest, name):
    if sha(data) != digest:
        raise ValueError(f'{name}: SHA-256 mismatch (expected {digest})')
    return data


def manifest(game):
    """Only listed IDs may add a file. Paths and digests come from samples.lock."""
    spec = game / 'scripts/recordings.toml'
    if not spec.is_file():
        return {}
    takes = tomllib.loads(spec.read_text(encoding='utf-8'))['take']
    lock = tomllib.loads((game / 'samples.lock').read_text(encoding='utf-8'))
    if not takes:
        raise ValueError(f'{spec}: empty take list')
    required = {}
    for name in takes:
        entry = lock['file'].get(name, {})
        path = f'assets/audio/{name}.ogg'
        samples = [s for s in lock['sample'] if s['name'] == name]
        if (not re.fullmatch('[a-z0-9_-]+', name) or entry.get('path') != path
                or samples != [{'name': name, 'file': name}] or 'url' in entry or 'source' in entry
                or not re.fullmatch('[0-9a-f]{64}', entry.get('sha256', ''))):
            raise ValueError(f'{spec}: {name} needs a referenced local Ogg and SHA-256 in samples.lock')
        required[path] = entry['sha256']
    return required


def reject_originals(folder):
    for path in folder.rglob('*'):
        if path.suffix.lower() == '.mp3':
            raise ValueError(f'{path}: keep original MP3s outside the game and build')


def verify(game, package):
    """Verify the actual release bytes independently of any staging directory."""
    required = manifest(game)
    if required:
        reject_originals(package)
    for rel, digest in required.items():
        path = package / rel
        if not path.is_file():
            raise ValueError(f'{rel}: required recording missing from package')
        checked(path.read_bytes(), digest, rel)
    return required


def stage(game, dest, cooked=None):
    """Verify all inputs before adding any missing files. Never repair dirty files silently."""
    required = manifest(game)
    if not required:
        return required
    reject_originals(game)
    cooked = cooked or os.getenv('WARP_RECORDINGS_DIR')
    writes = {}
    for rel, digest in required.items():
        path = Path(cooked) / f'{digest}.ogg' if cooked else game / rel
        if not path.is_file():
            raise ValueError(f'{rel}: required recording missing. Stage {digest}.ogg in WARP_RECORDINGS_DIR')
        audio = checked(path.read_bytes(), digest, path)
        if cooked and game != dest and (game / rel).is_file():
            checked((game / rel).read_bytes(), digest, rel)
        target = dest / rel
        if not target.resolve().is_relative_to(dest.resolve()):
            raise ValueError(f'{target}: outside the game')
        if target == path:
            continue
        if target.exists():
            checked(target.read_bytes(), digest, target)
        else:
            writes[target] = audio
    for target, data in writes.items():
        target.parent.mkdir(parents=True, exist_ok=True)
        with target.open('xb') as out:
            out.write(data)
    return verify(game, dest)


if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('game', type=Path)
    parser.add_argument('--dest', type=Path, help='package game folder (defaults to the source game)')
    parser.add_argument('--cooked', type=Path, help='directory of <sha256>.ogg files')
    args = parser.parse_args()
    try:
        staged = stage(args.game, args.dest or args.game, args.cooked)
        if not staged:
            parser.exit(1, f'{args.game}: no scripts/recordings.toml\n')
        for path, digest in staged.items():
            print(f'{digest}  {path}')
    except (OSError, KeyError, ValueError) as error:
        parser.exit(1, f'Required recordings: {error}\n')
