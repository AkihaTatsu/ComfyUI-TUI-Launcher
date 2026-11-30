# Contributing

## Build and check

Use stable Rust, Git, and Python 3.11 or newer for the test scripts.

```sh
cargo run
cargo fmt --check
cargo clippy --locked --all-targets -- -D warnings
cargo test --locked --all-targets
cargo clippy --locked --all-targets --features portable -- -D warnings
cargo test --locked --all-targets --features portable
python scripts/test-comfyui-cli.py
cargo build --locked --release
cargo build --locked --release --features portable
```

The Python contract tests use temporary parser fixtures without Torch or a running
ComfyUI server. To also test historical and current parsers from a local ComfyUI
Git checkout containing `v0.3.20`, `v0.22.0`, and `HEAD`:

```sh
python scripts/test-comfyui-cli.py --comfy-root /path/to/ComfyUI
COMFYUI_CLI_TEST_ROOT=/path/to/ComfyUI \
COMFYUI_CLI_TEST_PYTHON=/path/to/venv/bin/python \
cargo test --locked full_preparation_against_selected_installation
```

The environment variables in the second command use POSIX shell syntax. The
optional Rust integration test uses the configured interpreter; the Python script
uses the interpreter that runs it. Clipboard integration checks are documented in
`scripts/test-clipboard-multiplexers.sh` and use isolated terminal sessions.

## Project layout

- `src/core/`: configuration, embedded schema, Git, Python, processes, and CLI preparation.
- `src/widgets/`: reusable UI primitives.
- `src/screens/`: screen layouts and input handling.
- `assets/comfyui_schema.toml` and `assets/launcher_schema.toml`: embedded settings schemas.
- `assets/i18n/`: embedded locale catalogs.
- `assets/python/comfyui_cli_probe.py`: installed-parser inspection and validation.
- `scripts/`: offline contract tests and release checks.

## Adding a ComfyUI setting

Edit `assets/comfyui_schema.toml`, then rebuild. Schemas are never loaded from the
user's configuration directory. Persisted overrides use each field's stable
`key`; preserve these keys when changing a CLI flag.

```toml
[[tab.field]]
key = "my_new_flag"
name = "cs_my_new_flag"
desc = "cs_my_new_flag_desc"
type = "toggle"
cli = "--my-new-flag"
default = false
```

Field types are `toggle`, `choice`, `custom`, and `gpu_choice`. Names,
descriptions, and option labels are translation keys. Empty strings and false
switches delegate to ComfyUI defaults. Choice templates can use `--{value}`;
scalar templates use `--flag {value}`.

Custom fields use `argument_mode = "single"` implicitly. A scalar is one argument,
including spaces and backslashes. `list`, `repeat`, `pairs`, and `raw` split input
with shell-style quoting without executing a shell. Use `value_type = "int"` or
`"float"` for numeric fields. See [input syntax](docs/comfyui-settings.md#input-syntax).

Update every locale, the settings reference, and CLI contract tests. The embedded
schema describes known inputs; the selected ComfyUI parser decides availability,
accepted forms, and conflicts. Keep independent controls independent. Unsupported
managed fields remain saved and are omitted as complete fields. Invalid inputs
and raw extra arguments must produce visible errors. Do not import `main`, Torch,
or custom nodes to discover CLI support.

The shared preparation result supplies field status, command preview, and launch
arguments. Config changes, screen entry, repository changes, and a launch request
invalidate it; stale background results must not authorize a new launch.

## Adding a translation

Copy `assets/i18n/en-US.toml` to a new locale code and translate the values,
including its native `locale_name`. Preserve placeholders and keys. Rebuild the
binary. Existing supported catalogs are `zh-CN`, `en-US`, and `en-UK`; schema and
CLI diagnostic coverage is checked by Rust tests.

## Release

Update `Cargo.toml`, `Cargo.lock`, and `CHANGELOG.md` together. Use a concise commit
such as `Release v0.2.1` and a matching `v0.2.1` tag. Before pushing, run the checks
above, `actionlint`, and `python scripts/check-release.py --tag v0.2.1`. Build and
verify available local release binaries with that script as well.

CI runs on `master` pushes and pull requests, checking system and portable builds
on Linux, macOS, and Windows, plus BSD compile checks. FreeBSD is checked with a
cross target; NetBSD and OpenBSD use native VMs and packaged Rust to supply their
C toolchains and standard libraries. A release tag runs checks
and builds for all six release assets. The publish job waits for all six, checks
the exact filename set, binary architecture, and tag/package version, then
publishes them together. Linux and Windows assets are x86-64; macOS assets are
Apple Silicon. See `.github/workflows/release.yml` for the existing filename contract.

A local check cannot establish that unpublished changes pass GitHub-hosted
runners. For a release using one formal push, push the branch and tag atomically
after local checks, then verify both Actions runs and all six published assets.
