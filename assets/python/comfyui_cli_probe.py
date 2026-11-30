"""Inspect and validate the selected ComfyUI CLI without importing main or torch.

Input and output are UTF-8 JSON. The caller's working directory is deliberately
preserved: directory validators must see the same paths as the launched app.
"""
import contextlib
import enum
import importlib
import io
import json
import re
import sys


def checked_parse(parser, argv):
    output = io.StringIO()
    try:
        with contextlib.redirect_stdout(output), contextlib.redirect_stderr(output):
            parser.parse_args(argv)
    except SystemExit as error:
        if error.code:
            return output.getvalue().strip()
    return None


def inspect(request):
    sys.path.insert(0, request['root'])
    import comfy.options
    comfy.options.args_parsing = False
    cli = importlib.import_module('comfy.cli_args')
    parser = cli.parser
    actions = {flag: action for action in parser._actions for flag in action.option_strings}
    fields = {}
    for key, flags in request['fields'].items():
        if flags and not any(flag in actions for flag in flags):
            fields[key] = {'kind': 'unsupported', 'detail': ', '.join(flags)}
    groups = request['groups']
    unavailable = set()
    errors = []
    for group in groups:
        argv = group['argv']
        flag = argv[0]
        # The offline setting retains its original storage key and equivalent alias.
        if flag == '--offline' and flag not in actions and '--disable-api-nodes' in actions:
            argv[0] = flag = '--disable-api-nodes'
        action = actions.get(flag)
        unsupported = action is None
        if action is not None:
            values = argv[1:]
            maximum = 0 if action.nargs == 0 else 1 if action.nargs in (None, '?') else action.nargs
            if isinstance(maximum, int) and len(values) > maximum:
                unsupported = True
            choices = action.choices
            if choices is None and isinstance(action.type, type) and issubclass(action.type, enum.Enum):
                choices = [value.value for value in action.type]
            if flag == '--verbose' and hasattr(cli, 'LOG_LEVELS'):
                choices = cli.LOG_LEVELS
                values = values[:1]
            if choices is not None and any(value not in choices for value in values):
                unsupported = True
            if flag == '--cuda-device' and action.type is int:
                try:
                    int(argv[1])
                except ValueError:
                    unsupported = True
        if unsupported:
            for key in group['keys']:
                unavailable.add(key)
                fields[key] = {'kind': 'unsupported', 'detail': ' '.join(argv)}
        else:
            error = checked_parse(parser, argv)
            if error:
                errors.append(error)
                for key in group['keys']:
                    fields[key] = {'kind': 'invalid', 'detail': error}
            else:
                for key in group['keys']:
                    fields.setdefault(key, {'kind': 'active', 'detail': ''})
    argv = [arg for group in groups if not unavailable.intersection(group['keys']) for arg in group['argv']]
    argv.extend(request['extra'])
    if not errors:
        captured = io.StringIO()
        try:
            sys.argv = ['main.py', *argv]
            comfy.options.args_parsing = True
            with contextlib.redirect_stdout(captured), contextlib.redirect_stderr(captured):
                importlib.reload(cli)
        except SystemExit as error:
            if error.code:
                message = captured.getvalue().strip()
                errors.append(message)
                matched = False
                for group in groups:
                    if re.search(re.escape(group['argv'][0]) + r'(?![\w-])', message):
                        for key in group['keys']:
                            fields[key] = {'kind': 'invalid', 'detail': message}
                        matched = True
                if request['extra'] or not matched:
                    fields['extra_args'] = {'kind': 'invalid', 'detail': message}
    return {'argv': argv, 'fields': fields, 'errors': errors, 'omitted': sorted(unavailable)}


def main():
    request = json.loads(sys.stdin.buffer.read().decode('utf-8'))
    # Keep stdout exclusively for the protocol, even if an installed fork logs.
    captured = io.StringIO()
    with contextlib.redirect_stdout(captured):
        result = inspect(request)
    sys.stdout.buffer.write(json.dumps(result, ensure_ascii=False).encode('utf-8'))


if __name__ == '__main__':
    main()
