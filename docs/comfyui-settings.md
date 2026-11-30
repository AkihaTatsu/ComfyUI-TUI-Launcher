# ComfyUI settings reference

The embedded field baseline is [ComfyUI CLI at `77a66bf`](https://github.com/Comfy-Org/ComfyUI/blob/77a66bf383752e8de414fded865bbe72d27e7e7f/comfy/cli_args.py), checked on 2026-11-30.
The selected installation's parser determines which arguments are usable. Settings
and diagnostics are available in Simplified Chinese, US English, and UK English;
native parser error text is preserved as emitted by ComfyUI.

## Defaults and compatibility

Every toggle defaults to false and every other field defaults to an empty string.
These defaults emit no arguments, leaving the installed ComfyUI version's defaults
in control. A false toggle means “do not pass this flag”; it does not necessarily
disable an upstream feature that is already enabled by default.

The launcher checks arguments in a background Python process without importing
ComfyUI's server, Torch, or custom nodes. It uses the configured interpreter,
environment, and the launcher's working directory. Existing directory validators
therefore see the same relative paths as the launched process. Checking arguments
does not prove GPU/backend availability or validate model loading.

- Unsupported managed flags, choices, and argument forms are marked unavailable,
  remain saved, and are omitted as whole fields. Switching to a supporting version
  restores their effect. The main screen lists omitted configured fields.
- Invalid values and parser conflicts block launch and keep the TUI open. Cache,
  VRAM, allocator, and Manager controls remain independent; resolve conflicts in
  the settings that produced them. The launcher does not choose a winner.
- Extra arguments are validated as entered, including conflicts with managed
  fields. Unknown extra flags block launch instead of being removed.
- An interpreter or parser import failure is displayed and blocks launch.
- The command preview and process use the same checked argument vector. Launching
  requests a fresh check; configuration and repository changes invalidate cached
  results. Re-enter settings or the main screen after external installation edits.

The `disable_api_nodes` storage key now emits `--offline`. On older installations
that expose only `--disable-api-nodes`, that equivalent flag is used. Legacy
DirectML selections stay saved and are unavailable on versions that removed
`--directml`. Device detection alone does not establish CLI/backend support.

## Input syntax

Single-value fields accept their entire input as one argument. Enter a path such
as `C:\Models\output images` or `/data/output images` directly, without surrounding
quotes. Values are passed directly to the process, without shell expansion.

List, repeated, paired, and extra-argument fields use shell-style quoting on all
platforms. Quote paths containing spaces; single quotes also preserve Windows
backslashes, for example `'C:\Models\first config.yaml'`. Unclosed quotes are errors.
No shell runs, and `$HOME`, wildcards, and command substitutions are not expanded.

| Input kind | Fields | Example input | Meaning |
|------------|--------|---------------|---------|
| List | `extra_model_paths_config` | `'first config.yaml' second.yaml` | One flag followed by two paths |
| List | `whitelist_custom_nodes` | `node_a 'node b'` | One flag followed by node names |
| List | `cache_ram` | `4 8` | Active-cache and inactive-cache headroom in GB; at most two values |
| List | `fast_features` | `fp16_accumulation autotune` | Selected fast features, only when `fast` is enabled |
| Repeated | `feature_flags` | `show_signin_button=false 'title=My UI'` | A separate `--feature-flag` for each item |
| Paired | `verbose_files` | `DEBUG 'debug output.log' INFO info.log` | A separate `--verbose LEVEL FILE` for each pair |
| Raw arguments | `extra_args` | `--listen 127.0.0.1 --port 8190` | Appended arguments, checked together with all managed fields |

An enabled `fast` switch with empty `fast_features` emits bare `--fast`, retaining
ComfyUI's meaning of all fast features. If any selected feature is unavailable,
the whole fast group is omitted; it never falls back to enabling all features.
Older parsers may accept only one cache threshold or a single logging level;
unsupported newer forms are retained but omitted.

GPU choices include automatic selection (no device flag), detected devices, all
visible CUDA devices, and custom CUDA IDs such as `0,1`. Device IDs are interpreted
by ComfyUI; the launcher does not rewrite them to detected list positions. A saved
MPS selection emits no CUDA flag. On Windows the copied launch command uses
PowerShell quoting; on Unix it uses POSIX shell quoting.

Diagnostic/standalone flags `--quick-test-for-ci`, `--windows-standalone-build`, and
`--list-feature-flags` remain available through extra arguments rather than normal
settings controls. They retain their upstream behavior, including early exit.

## Field reference

The following tables list every embedded field. `single` is an unsplit scalar;
`switch` and `choice` are UI controls. Empty choice options mean the upstream
default. The key is the name persisted in `comfyui_config.toml`.

### Performance

| Key / setting | CLI / input | Description |
|---------------|-------------|-------------|
| `gpu` — GPU Selection | `--cuda-device / --cpu / legacy --directml` (device) | Select a device or enter CUDA device IDs/all. Hardware is enumerated using system tools; Python backend availability is not inferred. Default lets ComfyUI choose. |
| `vram` — VRAM Mode | `--highvram, --lowvram, --novram, --cpu` (choice) | Select a memory mode. Mutually exclusive with GPU Only and CPU mode in the device picker. Low VRAM has no effect while dynamic VRAM is enabled. |
| `gpu_only` — GPU Only | `--gpu-only` (switch) | Keep text encoders / CLIP / VAE on the GPU as well. Avoids CPU-GPU transfers for faster runs, but uses more VRAM. |
| `reserve_vram` — Reserve VRAM (GB) | `--reserve-vram {value}` (single) | VRAM held back for the OS / other apps (float; empty = ComfyUI default). Too much limits loadable model size; too little risks system stuttering or OOM crashes. |
| `disable_smart_memory` — Disable Smart Memory | `--disable-smart-memory` (switch) | Aggressively offload to RAM instead of keeping models in VRAM. Frees VRAM for larger models but increases load times between steps. |
| `enable_dynamic_vram` — Enable Dynamic VRAM | `--enable-dynamic-vram` (switch) | Force dynamic VRAM management on systems where it isn't default. Improves VRAM utilization for multi-model workflows, but may cause instability on some drivers. If both dynamic VRAM switches are selected, this option takes precedence over Disable Dynamic VRAM. |
| `disable_dynamic_vram` — Disable Dynamic VRAM | `--disable-dynamic-vram` (switch) | Use estimate-based model loading instead of dynamic VRAM. May reduce stuttering but risks OOM on tight VRAM budgets. |
| `async_offload` — Async Offload Streams | `--async-offload {value}` (single) | Number of weight-offload streams (empty = ComfyUI default, usually 2). More streams speed up model swapping but use extra VRAM. |
| `disable_async_offload` — Disable Async Offload | `--disable-async-offload` (switch) | Turn off async weight offloading. Reduces GPU memory spikes at the cost of slower model swapping. This option takes precedence over any Async Offload Streams value. |
| `force_channels_last` — Force Channels Last | `--force-channels-last` (switch) | Use channels-last tensor layout for inference. Can speed up convolutions on modern GPUs, but some custom nodes may not be compatible. |
| `mmap_torch_files` — mmap Torch Files | `--mmap-torch-files` (switch) | Use mmap when loading .ckpt / .pt files. Speeds up model loading and reduces peak RAM usage. |
| `disable_mmap` — Disable mmap | `--disable-mmap` (switch) | Don't use mmap when loading safetensors. Fixes rare loading errors on network drives at the cost of higher RAM usage. |
| `disable_pinned_memory` — Disable Pinned Memory | `--disable-pinned-memory` (switch) | Don't use pinned host memory for transfers. Lowers RAM overhead but slows CPU-GPU data movement. |
| `fast` — Fast Optimizations | `--fast` (switch) | Enable experimental optimizations that may affect quality or stability. Empty Fast Features enables all; otherwise only the listed features are enabled. |
| `vram_headroom` — Extra VRAM Headroom | `--vram-headroom {value}` (single) | Extra free VRAM to maintain for DynamicVRAM, in GB, above its default allowance. |
| `disable_nvml_pressure` — Disable NVML Pressure | `--disable-nvml-pressure` (switch) | Use CUDA instead of NVML to measure DynamicVRAM memory pressure. |
| `fast_disk` — Fast Disk | `--fast-disk` (switch) | Prefer disk-backed dynamic loading and offload over unpinned RAM; intended for fast NVMe storage. |
| `disable_fast_disk` — Disable Fast Disk | `--disable-fast-disk` (switch) | Disable disk-backed dynamic loading and offload. Overrides Fast Disk. |
| `disable_cuda_graphs` — Disable CUDA Graphs | `--disable-cuda-graphs` (switch) | Disable CUDA graphs used by the Comfy model compiler. |
| `disable_comfy_compiler` — Disable Comfy Compiler | `--disable-comfy-compiler` (switch) | Disable the Comfy model compiler, including its CUDA graph feature. |
| `default_device` — Default Device | `--default-device {value}` (single) | Preferred device index without hiding other devices. Explicit CUDA device selection takes precedence; all leaves visibility unchanged. |
| `oneapi_device_selector` — oneAPI Device Selector | `--oneapi-device-selector {value}` (single) | Set ONEAPI_DEVICE_SELECTOR for this ComfyUI process. |
| `fast_features` — Fast Features | `--fast {value}` (list) | Space-separated selections: fp16_accumulation, fp8_matrix_mult, cublas_ops, autotune. Requires Fast; empty enables all. |

### Precision

| Key / setting | CLI / input | Description |
|---------------|-------------|-------------|
| `force_precision` — Force Precision | `--force-fp16, --force-fp32` (choice) | Override global model precision. Lower precision saves VRAM and speeds up inference but may reduce image quality. |
| `unet_precision` — UNet Precision | `--fp32-unet, --bf16-unet, --fp16-unet, --fp8_e4m3fn-unet, --fp8_e5m2-unet, --fp8_e8m0fnu-unet, --fp64-unet` (choice) | Diffusion model precision. FP8 choices control weight storage; they do not guarantee all computation runs in FP8. |
| `vae_precision` — VAE Precision | `--fp16-vae, --fp32-vae, --bf16-vae` (choice) | Precision used for VAE encode / decode. fp16 saves VRAM but can cause black or corrupted images on some models. |
| `cpu_vae` — VAE on CPU | `--cpu-vae` (switch) | Run the VAE on the CPU instead of the GPU. Frees significant VRAM for larger models, but encoding and decoding will take noticeably longer. |
| `text_encoder_precision` — Text Encoder Precision | `--fp16-text-enc, --fp32-text-enc, --bf16-text-enc, --fp8_e4m3fn-text-enc, --fp8_e5m2-text-enc` (choice) | Text encoder weight storage precision. Computation may use a different precision. |
| `fp16_intermediates` — FP16 Intermediates | `--fp16-intermediates` (switch) | Experimental: use fp16 for inter-node tensors. Saves VRAM between nodes but may cause precision loss in complex workflows. |
| `supports_fp8_compute` — Supports FP8 Compute | `--supports-fp8-compute` (switch) | Pretend the device supports fp8 compute (for testing). On unsupported hardware this may crash or produce corrupted images. |

### Attention

| Key / setting | CLI / input | Description |
|---------------|-------------|-------------|
| `cross_attention` — Cross-Attention Backend | `--use-pytorch-cross-attention, --use-split-cross-attention, --use-quad-cross-attention, --use-sage-attention, --use-flash-attention, --use-ck-attention` (choice) | Which attention kernel to use. Affects speed and VRAM usage; an incompatible backend can cause crashes. |
| `disable_xformers` — Disable xformers | `--disable-xformers` (switch) | Force-disable xformers if it causes crashes. Falls back to a slower but more compatible attention kernel. |
| `upcast_attention` — Upcast Attention | `--force-upcast-attention, --dont-upcast-attention` (choice) | Override attention upcasting policy. Upcasting can eliminate visual artifacts but uses more VRAM and compute time. |

### Cache

| Key / setting | CLI / input | Description |
|---------------|-------------|-------------|
| `cache_strategy` — Cache Strategy | `--cache-classic, --cache-none, --high-ram` (choice) | Default follows the selected ComfyUI version. Classic, None, High RAM, explicit LRU and RAM-pressure settings are mutually exclusive. |
| `cache_lru` — LRU Cache Size | `--cache-lru {value}` (single) | Maximum number of cached node results. Mutually exclusive with other explicit cache modes; does not override them. |
| `cache_ram` — RAM Cache Headroom (GB) | `--cache-ram {value}` (list) | One or two headroom values in GB: ACTIVE [INACTIVE]. Larger headroom leaves less RAM for cached results. Empty follows this ComfyUI version’s default; older versions may accept only one value. |
| `force_output_rerun` — Force Output Rerun | `--force-output-rerun` (switch) | Re-run cached output nodes to recreate files. Upstream nodes remain cached; paid API nodes are excluded. |

### Network

| Key / setting | CLI / input | Description |
|---------------|-------------|-------------|
| `listen` — Listen Address | `--listen {value}` (single) | Bind address (empty = 127.0.0.1, '0.0.0.0,::' = all interfaces) |
| `port` — Port | `--port {value}` (single) | Server port (empty = 8188) |
| `cors_origin` — CORS Origin | `--enable-cors-header {value}` (single) | Allow cross-origin from this URL (use '*' for any; empty = disabled) |
| `max_upload_size` — Max Upload (MB) | `--max-upload-size {value}` (single) | Maximum upload size in megabytes (empty = 100) |
| `tls_keyfile` — TLS Key File | `--tls-keyfile {value}` (single) | Path to TLS private key (enables https with TLS Cert File) |
| `tls_certfile` — TLS Cert File | `--tls-certfile {value}` (single) | Path to TLS certificate (enables https with TLS Key File) |
| `auto_launch` — Auto-Launch Browser | `--auto-launch` (switch) | Open ComfyUI in the default browser on startup. Convenient for quick access without typing the address; unwanted in headless or remote setups. |
| `disable_auto_launch` — Disable Auto-Launch | `--disable-auto-launch` (switch) | Prevent auto-launching the browser even on builds that do it by default. This option takes precedence over Auto-Launch Browser and the Windows standalone default. Useful for headless servers or SSH sessions. |
| `enable_compress_response_body` — Compress Responses | `--enable-compress-response-body` (switch) | Enable gzip compression for HTTP responses. Reduces bandwidth for remote access at a small CPU cost. |
| `multi_user` — Multi-User | `--multi-user` (switch) | Enable per-user storage. Keeps each user's settings and queues separate on shared servers. |

### Custom Nodes & UI

| Key / setting | CLI / input | Description |
|---------------|-------------|-------------|
| `disable_all_custom_nodes` — Disable All Custom Nodes | `--disable-all-custom-nodes` (switch) | Load only built-in nodes (useful for diagnosing extension issues). Speeds up startup and avoids crashes from broken extensions. |
| `whitelist_custom_nodes` — Whitelist Custom Nodes | `--whitelist-custom-nodes {value}` (list) | Space-separated folder names to load even when 'Disable All' is on. Lets you isolate which extension causes a problem. |
| `disable_api_nodes` — Offline Mode | `--offline` (switch) | Restrict frontend internet access and disable partner nodes. Uses --offline, or the equivalent legacy --disable-api-nodes when required. |
| `enable_manager` — Enable ComfyUI-Manager | `--enable-manager` (switch) | Turn on the bundled ComfyUI-Manager feature. Adds in-browser extension install and update capabilities. |
| `disable_manager_ui` — Disable Manager UI | `--disable-manager-ui` (switch) | When Enable ComfyUI-Manager is selected, this setting takes precedence only for its UI and endpoints; Manager background tasks continue. It cannot be combined with Manager Legacy UI. |
| `enable_manager_legacy_ui` — Manager Legacy UI | `--enable-manager-legacy-ui` (switch) | Use the legacy ComfyUI-Manager UI. This option also enables Manager and cannot be combined with Disable Manager UI. Helpful if the new Manager interface has compatibility issues with your browser. |
| `preview_method` — Latent Preview Method | `--preview-method {value}; none, auto, latent2rgb, taesd` (choice) | Sampler preview style. TAESD gives clearer previews but uses extra VRAM; Latent2RGB is nearly free. |
| `preview_size` — Preview Size | `--preview-size {value}` (single) | Max preview side length in pixels (empty = 512). Larger previews cost slightly more compute per sampling step. |
| `disable_metadata` — Disable Save Metadata | `--disable-metadata` (switch) | Don't write workflow metadata into saved files. Reduces file size but you lose the ability to drag-and-drop images back into ComfyUI. |
| `disabled_nodes_config` — Disabled Nodes Config | `--disabled-nodes-config {value}` (single) | Path to a YAML file listing node IDs to disable. Enter a single path without surrounding quotes. |
| `disable_partner_nodes` — Disable Partner Nodes | `--disable-partner-nodes` (switch) | Disable paid API nodes while preserving frontend internet access. Offline mode also disables these nodes. |
| `enable_agent` — Enable Agent | `--enable-agent` (switch) | Enable the ComfyUI agent feature. |

### Paths

| Key / setting | CLI / input | Description |
|---------------|-------------|-------------|
| `base_directory` — Base Directory | `--base-directory {value}` (single) | Override ComfyUI base dir (models, custom_nodes, input, output, temp, user) |
| `output_directory` — Output Directory | `--output-directory {value}` (single) | Absolute path for outputs (overrides Base Directory) |
| `input_directory` — Input Directory | `--input-directory {value}` (single) | Absolute path for inputs (overrides Base Directory) |
| `temp_directory` — Temp Directory | `--temp-directory {value}` (single) | Absolute path for temp files (overrides Base Directory) |
| `user_directory` — User Directory | `--user-directory {value}` (single) | Absolute path for per-user storage (overrides Base Directory) |
| `extra_model_paths_config` — Extra Model Paths YAML | `--extra-model-paths-config {value}` (list) | Path to an extra_model_paths.yaml file |
| `models_directory` — Models Directory | `--models-directory {value}` (single) | Existing models directory; overrides the models folder under Base Directory. A single path needs no surrounding quotes. |
| `previews_directory` — Asset Previews Directory | `--previews-directory {value}` (single) | Directory for generated asset previews; overrides Base Directory. A single path needs no surrounding quotes. |

### Logging & Advanced

| Key / setting | CLI / input | Description |
|---------------|-------------|-------------|
| `verbose` — Log Level | `--verbose {value}; INFO, DEBUG, DETAIL, WARNING, ERROR, CRITICAL` (choice) | Logging verbosity. DEBUG helps diagnose workflow errors but produces large logs that may slow the console. |
| `log_stdout` — Log to stdout | `--log-stdout` (switch) | Send normal process output to stdout instead of stderr. Useful for piping logs to external monitoring tools. |
| `dont_print_server` — Don't Print Server | `--dont-print-server` (switch) | Suppress server startup/address messages, not all application logs. |
| `deterministic` — Deterministic Mode | `--deterministic` (switch) | Use deterministic PyTorch algorithms where possible. This does not guarantee identical images in every case. |
| `cuda_malloc` — Enable CUDA Malloc | `--cuda-malloc` (switch) | Enable cudaMallocAsync. Reduces memory fragmentation and can improve throughput, but some older CUDA drivers are not compatible. The two CUDA Malloc switches are mutually exclusive; enabling both causes argument parsing to fail and prevents ComfyUI from starting. |
| `disable_cuda_malloc` — Disable CUDA Malloc | `--disable-cuda-malloc` (switch) | Disable cudaMallocAsync. Try this if you experience random CUDA out-of-memory errors or driver crashes. The two CUDA Malloc switches are mutually exclusive; enabling both causes argument parsing to fail and prevents ComfyUI from starting. |
| `default_hashing_function` — Hashing Function | `--default-hashing-function {value}; sha256, md5, sha1, sha512` (choice) | Algorithm used for file-content comparison. Faster hashes speed up model scanning but offer weaker collision resistance. |
| `front_end_version` — Frontend Version | `--front-end-version {value}` (single) | owner/repo@version (e.g. comfyanonymous/ComfyUI@latest) |
| `front_end_root` — Frontend Local Path | `--front-end-root {value}` (single) | Override Frontend Version with a local directory |
| `enable_triton_backend` — Enable Triton Backend | `--enable-triton-backend` (switch) | Use the Triton backend in comfy-kitchen. Can significantly accelerate certain operators; requires Linux + NVIDIA with a compatible Triton install. |
| `enable_assets` — Enable Assets System | `--enable-assets` (switch) | API routes + DB sync + background scanning for assets. Enables model browsing in the UI but adds startup and background CPU load. |
| `comfy_api_base` — ComfyUI API Base URL | `--comfy-api-base {value}` (single) | Override the ComfyUI API endpoint |
| `database_url` — Database URL | `--database-url {value}` (single) | SQLAlchemy URL (e.g. sqlite:///:memory:) |
| `force_non_blocking` — Force Non-Blocking Ops | `--force-non-blocking` (switch) | Non-blocking tensor ops (may help on non-Nvidia, can break some workflows). Can improve throughput on AMD/Intel GPUs. |
| `extra_args` — Extra Arguments | `{value}` (raw) | Additional arguments parsed with shell-style quoting; no shell expansion. Errors must be corrected and are never automatically omitted. |
| `disable_triton_backend` — Disable Triton Backend | `--disable-triton-backend` (switch) | Force-disable the comfy-kitchen Triton backend, overriding Enable Triton Backend. |
| `disable_assets` — Disable Assets | `--disable-assets` (switch) | Disable the assets system even when Enable Assets or the standalone build enables it. |
| `enable_asset_hashing` — Enable Asset Hashing | `--enable-asset-hashing` (switch) | Compute blake3 hashes during asset scanning. Requires the assets system and adds scanning cost; API uploads are always hashed. |
| `debug_hang` — Debug Hangs | `--debug-hang` (switch) | Dump stack traces on Ctrl+C to diagnose hangs. |
| `assert_graph_breaks` — Assert Graph Breaks | `--assert-graph-breaks` (switch) | Fail when the Comfy model compiler encounters a graph break; intended for debugging. |
| `disable_product_tips` — Disable Product Tips | `--disable-product-tips` (switch) | Hide console tips about new Comfy-Org products. |
| `feature_flags` — Feature Flags | `--feature-flag {value}` (repeat) | Space-separated KEY or KEY=VALUE entries; quote entries containing spaces. Emits one --feature-flag per entry. |
| `verbose_files` — Log File Outputs | `--verbose {value}` (pairs) | LEVEL PATH pairs, e.g. DEBUG "logs/debug output.log" INFO logs/info.log. Quote paths containing spaces. |
