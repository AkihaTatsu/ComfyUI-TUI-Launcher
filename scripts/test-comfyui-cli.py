#!/usr/bin/env python3
"""Offline CLI-contract tests; optional --comfy-root runs real Git revisions."""
import argparse
import json
from pathlib import Path
import subprocess
import sys
import tempfile
import unittest

ROOT = Path(__file__).resolve().parents[1]
PROBE = (ROOT / 'assets/python/comfyui_cli_probe.py').read_text()
FIXTURE = '''import argparse, enum, os, sys
import comfy.options
assert 'torch' not in sys.modules and 'nodes' not in sys.modules
class Feature(enum.Enum):
    first = 'fp16_accumulation'
    second = 'fp8_matrix_mult'
parser = argparse.ArgumentParser()
parser.add_argument('--cuda-device', type=int if OLD else str)
parser.add_argument('--fast', nargs='*', type=Feature)
parser.add_argument('--output-directory')
def directory(value):
    if not os.path.isdir(value): raise argparse.ArgumentTypeError('directory does not exist: ' + value)
    return value
parser.add_argument('--models-directory', type=directory)
parser.add_argument('--feature-flag', action='append')
cache = parser.add_mutually_exclusive_group()
cache.add_argument('--cache-classic', action='store_true')
cache.add_argument('--cache-lru', type=int)
cache.add_argument('--cache-ram', nargs='?' if OLD else '*', type=float)
if OLD:
    parser.add_argument('--directml', nargs='?', type=int)
    parser.add_argument('--disable-api-nodes', action='store_true')
    parser.add_argument('--verbose', nargs='?', choices=['INFO', 'DEBUG'])
else:
    LOG_LEVELS = ['INFO', 'DEBUG', 'DETAIL']
    class Verbose(argparse.Action):
        def __call__(self, parser, namespace, values, option_string=None):
            if len(values) > 2 or values and values[0] not in LOG_LEVELS: parser.error('invalid verbose output')
    parser.add_argument('--verbose', nargs='*', action=Verbose)
    parser.add_argument('--offline', action='store_true')
args = parser.parse_args() if comfy.options.args_parsing else parser.parse_args([])
if not OLD and args.cache_ram is not None and len(args.cache_ram) > 2:
    parser.error('--cache-ram accepts at most two values')
'''


def run_probe(root, groups, extra=(), fields=None, cwd=None):
    request = {'root': str(root), 'groups': groups, 'extra': list(extra), 'fields': fields or {}}
    result = subprocess.run([sys.executable, '-B', '-c', PROBE], input=json.dumps(request).encode(), capture_output=True, cwd=cwd)
    if result.returncode:
        raise AssertionError(result.stderr.decode())
    return json.loads(result.stdout)


def group(key, *argv):
    return {'keys': [key], 'argv': list(argv)}


class ContractTests(unittest.TestCase):
    def setUp(self):
        self.temp = tempfile.TemporaryDirectory()
        self.root = Path(self.temp.name)
        (self.root / 'comfy').mkdir()
        (self.root / 'comfy/options.py').write_text('args_parsing = False\n')
        self.version(False)

    def tearDown(self):
        self.temp.cleanup()

    def version(self, old):
        (self.root / 'comfy/cli_args.py').write_text('OLD = ' + repr(old) + '\n' + FIXTURE)

    def test_removed_flag_preserved_as_unavailable(self):
        configured = [group('gpu', '--directml', '0')]
        latest = run_probe(self.root, configured)
        self.assertEqual(latest['argv'], [])
        self.assertEqual(latest['omitted'], ['gpu'])
        self.version(True)
        self.assertEqual(run_probe(self.root, configured)['argv'], ['--directml', '0'])

    def test_older_shapes_and_choices_are_omitted(self):
        self.version(True)
        groups = [group('gpu', '--cuda-device', '0,1'), group('cache_ram', '--cache-ram', '4', '8'), group('verbose', '--verbose', 'DETAIL'), group('verbose_files', '--verbose', 'DEBUG', 'debug output.log')]
        result = run_probe(self.root, groups)
        self.assertFalse(result['errors'])
        self.assertEqual(result['argv'], [])
        self.assertEqual(len(result['omitted']), 4)

    def test_unknown_extra_arguments_are_errors(self):
        self.assertTrue(run_probe(self.root, [], ['--not-a-real-flag'])['errors'])

    def test_conflict_marks_sources(self):
        result = run_probe(self.root, [group('cache_strategy', '--cache-classic'), group('cache_lru', '--cache-lru', '4')])
        self.assertTrue(result['errors'])
        self.assertEqual(result['fields']['cache_strategy']['kind'], 'invalid')
        self.assertEqual(result['fields']['cache_lru']['kind'], 'invalid')

    def test_module_post_parse_validation_is_executed(self):
        result = run_probe(self.root, [], ['--cache-ram', '1', '2', '3'])
        self.assertIn('at most two', result['errors'][0])

    def test_invalid_values_are_not_omitted(self):
        result = run_probe(self.root, [group('cache_lru', '--cache-lru', 'no-number')])
        self.assertTrue(result['errors'])
        self.assertEqual(result['omitted'], [])

    def test_fast_never_degrades_to_bare_flag(self):
        result = run_probe(self.root, [{'keys': ['fast', 'fast_features'], 'argv': ['--fast', 'autotune']}])
        self.assertEqual(result['argv'], [])
        self.assertEqual(result['omitted'], ['fast', 'fast_features'])

    def test_offline_legacy_alias(self):
        self.version(True)
        result = run_probe(self.root, [group('disable_api_nodes', '--offline')])
        self.assertEqual(result['argv'], ['--disable-api-nodes'])
        self.assertFalse(result['errors'])

    def test_paths_and_repeated_arguments(self):
        groups = [group('output_directory', '--output-directory', 'a 中文 directory'), group('verbose_files', '--verbose', 'DEBUG', 'logs/output file.log'), group('verbose_files', '--verbose', 'INFO', 'other.log'), group('feature_flags', '--feature-flag', 'a=true'), group('feature_flags', '--feature-flag', 'b=two words')]
        result = run_probe(self.root, groups)
        self.assertFalse(result['errors'])
        self.assertEqual(result['argv'], [arg for item in groups for arg in item['argv']])

    def test_directory_validation_inherits_cwd(self):
        (self.root / 'relative models').mkdir()
        result = run_probe(self.root, [group('models_directory', '--models-directory', 'relative models')], cwd=self.root)
        self.assertFalse(result['errors'])
        result = run_probe(self.root, [group('models_directory', '--models-directory', 'missing directory')], cwd=self.root)
        self.assertTrue(result['errors'])
        self.assertFalse(result['omitted'])

    def test_default_fields_report_availability(self):
        result = run_probe(self.root, [], fields={'removed': ['--directml'], 'gpu': ['--cuda-device', '--cpu']})
        self.assertEqual(result['fields']['removed']['kind'], 'unsupported')
        self.assertNotIn('gpu', result['fields'])


def real_revisions(repo):
    for revision in ('v0.3.20', 'v0.22.0', 'HEAD'):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            (root / 'comfy').mkdir()
            for name in ('cli_args.py', 'options.py'):
                source = subprocess.check_output(['git', '-C', str(repo), 'show', f'{revision}:comfy/{name}'])
                (root / 'comfy' / name).write_bytes(source)
            baseline = run_probe(root, [])
            assert not baseline['errors'], baseline
            groups = [group('gpu', '--cuda-device', '0,1'), group('cache_ram', '--cache-ram', '4', '8'), group('verbose', '--verbose', 'DETAIL'), group('verbose_files', '--verbose', 'DEBUG', 'log output.txt')]
            result = run_probe(root, groups)
            assert not result['errors'], result
            if revision != 'HEAD':
                assert not result['argv'], result
            else:
                assert result['argv'] == [arg for item in groups for arg in item['argv']], result
            print(f'{revision}: parser and value compatibility passed')


if __name__ == '__main__':
    parser = argparse.ArgumentParser()
    parser.add_argument('--comfy-root', type=Path)
    args, remaining = parser.parse_known_args()
    suite = unittest.defaultTestLoader.loadTestsFromTestCase(ContractTests)
    if not unittest.TextTestRunner(verbosity=2).run(suite).wasSuccessful():
        sys.exit(1)
    if args.comfy_root:
        real_revisions(args.comfy_root)
