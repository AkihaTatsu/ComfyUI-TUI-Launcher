#!/usr/bin/env python3
"""Check the release version and the six existing binary asset contracts."""
import argparse
import hashlib
import json
from pathlib import Path
import struct
import subprocess

ASSETS = {
    'comfyui-tui-launcher-linux': 'linux',
    'comfyui-tui-launcher-linux-portable': 'linux',
    'comfyui-tui-launcher-macos': 'macos',
    'comfyui-tui-launcher-macos-portable': 'macos',
    'comfyui-tui-launcher-windows.exe': 'windows',
    'comfyui-tui-launcher-windows-portable.exe': 'windows',
}


def verify(path):
    data = path.read_bytes()
    platform = ASSETS[path.name]
    if platform == 'linux':
        valid = len(data) >= 20 and data[:6] == b'\x7fELF\x02\x01' and struct.unpack_from('<H', data, 18)[0] == 62
    elif platform == 'macos':
        valid = len(data) >= 8 and data[:4] == b'\xcf\xfa\xed\xfe' and struct.unpack_from('<I', data, 4)[0] == 0x100000c
    else:
        valid = len(data) >= 64 and data[:2] == b'MZ'
        if valid:
            offset = struct.unpack_from('<I', data, 60)[0]
            valid = len(data) >= offset + 6 and data[offset:offset + 4] == b'PE\0\0' and struct.unpack_from('<H', data, offset + 4)[0] == 0x8664
    if not valid:
        raise SystemExit(f'{path}: expected a non-empty {platform} release binary with the configured architecture')
    print(f'{path.name}: {len(data)} bytes; sha256 {hashlib.sha256(data).hexdigest()}')


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument('files', nargs='*', type=Path)
    parser.add_argument('--directory', type=Path)
    parser.add_argument('--tag')
    args = parser.parse_args()
    if args.tag:
        metadata = json.loads(subprocess.check_output(['cargo', 'metadata', '--locked', '--no-deps', '--format-version', '1']))
        package = next(package for package in metadata['packages'] if package['name'] == 'comfyui-tui-launcher')
        expected = 'v' + package['version']
        if args.tag != expected:
            raise SystemExit(f'Tag {args.tag} does not match package version {expected}')
        print(f'Version verified: {expected}')
    if args.directory:
        actual = {path.name for path in args.directory.iterdir() if path.is_file()}
        if actual != set(ASSETS):
            raise SystemExit(f'Expected exactly six release assets; missing={set(ASSETS) - actual}, extra={actual - set(ASSETS)}')
        args.files.extend(args.directory / name for name in ASSETS)
    for path in args.files:
        verify(path)


if __name__ == '__main__':
    main()
