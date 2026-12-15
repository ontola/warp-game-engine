"""Operate the private recording archive outside of the game and build workers.

archive GAME --originals DIR (--directory PRIVATE_ROOT | --s3)
fetch GAME --directory COOKED_DIR  (S3 read-only, edited clips only)
"""
import argparse
import json
import os
from pathlib import Path
import re
import tomllib
from urllib.parse import urlsplit

from recordings import checked, manifest, sha, verify

PREFIX = 'store-media/warp-recordings/v1/'
LIMIT = 64 * 1024 * 1024  # short takes, single PUT


def outside(game, folder):
    if folder.resolve().is_relative_to(game.resolve()) or folder.resolve().is_relative_to(Path(__file__).resolve().parents[2]):
        raise ValueError('Keep the recording archive and staging directory outside the checkout')


def objects(game, originals):
    outside(game, originals)
    required = verify(game, game)
    spec = tomllib.loads((game / 'scripts/recordings.toml').read_text(encoding='utf-8'))
    if not spec['archive']['rights'].strip():
        raise ValueError('Archive needs a rights statement')
    lock = tomllib.loads((game / 'samples.lock').read_text(encoding='utf-8'))
    # Retain the exact source-to-release mapping alongside the originals.
    result = {}
    for name, take in spec['take'].items():
        source = take['source_sha256']
        if not re.fullmatch('[0-9a-f]{64}', source):
            raise ValueError(f'{name}: invalid original SHA-256')
        take['recording'] = lock['file'][name]
        rel = take['recording']['path']
        cooked = required[rel]
        mp3 = originals / f'{name}.mp3'
        outside(game, mp3)
        result[f'private/originals/{source}.mp3'] = checked(mp3.read_bytes(), source, mp3)
        result[f'cooked/{cooked}.ogg'] = checked((game / rel).read_bytes(), cooked, rel)
    receipt = (json.dumps(spec, indent=2, sort_keys=True) + '\n').encode()
    result[f'private/receipts/{sha(receipt)}.json'] = receipt
    if any(not data or len(data) > LIMIT for data in result.values()):
        raise ValueError('Expected recordings between 1 byte and 64 MiB')
    return result


def write_once(path, data):
    path.parent.mkdir(mode=0o700, parents=True, exist_ok=True)
    try:
        with path.open('xb') as output:
            output.write(data)
    except FileExistsError:
        pass
    checked(path.read_bytes(), sha(data), path.name)


class Bucket:
    def __init__(self, *, archive):
        # The public build never receives the store's administrative configuration.
        prefix = 'GAMENIGHT_MEDIA_S3_' if archive else 'WARP_RECORDINGS_S3_'
        cfg = {key: os.getenv(prefix + key) for key in ('ENDPOINT', 'REGION', 'BUCKET', 'ACCESS_KEY', 'SECRET_KEY')}
        if not all(cfg.values()):
            raise ValueError(f'Incomplete {prefix}* configuration')
        url = urlsplit(cfg['ENDPOINT'])
        if url.scheme != 'https' or not url.hostname or url.username or url.password or url.query or url.fragment:
            raise ValueError('Expected a private S3 HTTPS endpoint without credentials or query')
        import boto3
        from botocore.config import Config
        self.bucket = cfg['BUCKET']
        self.client = boto3.client('s3', endpoint_url=cfg['ENDPOINT'], region_name=cfg['REGION'],
                                   aws_access_key_id=cfg['ACCESS_KEY'], aws_secret_access_key=cfg['SECRET_KEY'],
                                   config=Config(s3={'addressing_style': 'path'}, request_checksum_calculation='when_required'))

    def get(self, key, digest):
        response = self.client.get_object(Bucket=self.bucket, Key=PREFIX + key)
        with response['Body'] as body:
            data = body.read(LIMIT + 1)
        if len(data) > LIMIT or len(data) != response['ContentLength']:
            raise ValueError(f'{key}: unexpected recording size')
        return checked(data, digest, key)

    def publish_private(self, key, data):
        from botocore.exceptions import ClientError
        mime = {'.mp3': 'audio/mpeg', '.ogg': 'audio/ogg', '.json': 'application/json'}[Path(key).suffix]
        try:
            self.client.put_object(Bucket=self.bucket, Key=PREFIX + key, Body=data,
                                   ContentType=mime, IfNoneMatch='*')
        except ClientError as error:
            if error.response['ResponseMetadata']['HTTPStatusCode'] != 412:
                raise
        # A concurrent or earlier writer must also have stored the exact bytes.
        self.get(key, sha(data))


def archive(game, originals, directory=None):
    files = objects(game, originals)
    if directory is not None:
        outside(game, directory)
        directory.mkdir(mode=0o700, parents=True, exist_ok=True)
    else:
        store = Bucket(archive=True)
    for key, data in files.items():
        if directory is None:
            store.publish_private(key, data)
        else:
            write_once(directory / key, data)
        print(f'Verified {key} ({len(data)} bytes)')


def fetch(game, directory):
    outside(game, directory)
    required = manifest(game)
    if not required:
        raise ValueError('No recordings manifest')
    store = Bucket(archive=False)
    for digest in set(required.values()):
        key = f'cooked/{digest}.ogg'
        write_once(directory / f'{digest}.ogg', store.get(key, digest))
        print(f'Verified {key}')


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    commands = parser.add_subparsers(dest='operation', required=True)
    upload = commands.add_parser('archive')
    upload.add_argument('game', type=Path)
    upload.add_argument('--originals', required=True, type=Path)
    dest = upload.add_mutually_exclusive_group(required=True)
    dest.add_argument('--directory', type=Path)
    dest.add_argument('--s3', action='store_true')
    download = commands.add_parser('fetch')
    download.add_argument('game', type=Path)
    download.add_argument('--directory', required=True, type=Path)
    args = parser.parse_args()
    if os.name == 'posix':
        os.umask(0o077)
    try:
        if args.operation == 'archive':
            archive(args.game, args.originals, args.directory)
        else:
            fetch(args.game, args.directory)
    except (OSError, KeyError, ValueError, ImportError) as error:
        parser.exit(1, f'Recordings: {error}\n')
    except Exception as error:
        # Never log remote headers, service error bodies or signed requests.
        parser.exit(1, f'Recordings: storage operation failed ({type(error).__name__})\n')


if __name__ == '__main__':
    main()
