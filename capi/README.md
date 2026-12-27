# twinvq C API (Windows DLL)

This directory contains the C ABI for the `twinvq` crate. It is a separate
workspace member and is **not built by default**. The core crate keeps
`#![forbid(unsafe_code)]`; all pointer handling lives here.

## Build

From the repository root:

```console
cargo build -p twinvq-capi --release --target x86_64-pc-windows-gnu
```

Outputs:

```text
target/x86_64-pc-windows-gnu/release/twinvq.dll
target/x86_64-pc-windows-gnu/release/libtwinvq.dll.a
```

The normal `cargo build --release --target x86_64-pc-windows-gnu` still builds
only the Rust library because the workspace uses `default-members = ["."]`.

### Build + package script

`capi/build-dll.sh` builds the DLL, compiles the C demo when a MinGW compiler
is available, stages a ready-to-use tree, creates a source tarball, and writes
a zip archive:

```console
./capi/build-dll.sh
```

Useful options:

```console
./capi/build-dll.sh --debug
./capi/build-dll.sh --target i686-pc-windows-gnu
./capi/build-dll.sh --no-zip --out-dir /tmp/twinvq-dist
./capi/build-dll.sh --no-source --skip-demo
```

The package is written to:

```text
dist/twinvq-<version>-<target>/
dist/twinvq-<version>-<target>.zip
dist/twinvq-<version>-<target>.zip.sha256
```

Package layout:

```text
twinvq-<version>-<target>/
├── bin/
│   ├── twinvq.dll
│   └── twinvq_demo.exe          (when a MinGW compiler is available)
├── lib/
│   ├── libtwinvq.dll.a          (or the target's import library)
│   └── pkgconfig/twinvq.pc
├── include/
│   └── twinvq.h
├── examples/
│   └── twinvq_demo.c
├── source/                         (unless built with --no-source)
│   └── twinvq-<version>-src.tar.gz
├── LICENSE
├── README.md
└── VERSION.txt
```

## Test

```console
cargo test -p twinvq-capi
cargo clippy -p twinvq-capi --all-targets -- -D warnings
```

The Rust tests exercise the FFI under the host platform (including buffer
ownership, errors, progress, metadata, planar input, the low-level decoder and
the streaming reader). The C demo is compiled and linked by the packaging
script for the Windows target.

## Link from C or C++

```console
gcc app.c -Iinclude -Llib -ltwinvq -o app.exe
```

Place `twinvq.dll` next to `app.exe` or on `PATH`. The import library is
`libtwinvq.dll.a` for MinGW. Consumers use the header directly; C++ gets the
`extern "C"` guards automatically.

A minimal encode/decode example is in `examples/twinvq_demo.c`. The packaged
`bin/twinvq_demo.exe` is already linked against the DLL.

## API overview

The header is the source of truth; these are the main entry points:

- Version/errors: `twinvq_api_version`, `twinvq_version_string`,
  `twinvq_last_error_code`, `twinvq_last_error_message`.
- Threads: `twinvq_set_threads` (call before the first encode).
- Encoder handle: `twinvq_encoder_new/free`, metadata and option setters,
  `twinvq_encoder_encode_interleaved`, `twinvq_encoder_encode_planar`,
  `twinvq_encoder_encode_interleaved_to_file`.
- One-shot encoder: `twinvq_encode_interleaved`, `twinvq_encode_planar`.
- Low-level decoder: `twinvq_decoder_new/free`,
  `twinvq_decoder_decode_packet`.
- Streaming reader: `twinvq_reader_new_file`, `twinvq_reader_new_memory`,
  `twinvq_reader_read_packet`, `twinvq_reader_decode_frames`,
  `twinvq_reader_decode_all`.
- Whole-file decode: `twinvq_decode_file`, `twinvq_decode_memory`.
- Decoded audio: plane access, interleaved copy, info and metadata.
- Buffers: `TwinVqBuffer` / `twinvq_buffer_free`, `TwinVqAudio` /
  `twinvq_audio_free`.

The experimental Rust options (`set_perceptual_weights`,
`set_forced_wtypes`, `set_legacy_long_lpc`) are intentionally not exposed.

## Rules and conventions

- Strings and paths are UTF-8.
- `TwinVqBuffer` and `TwinVqAudio` are allocated by the DLL and must be freed
  by the DLL. Never call the C runtime `free()` on them.
- A handle must not be used concurrently by multiple threads. Distinct handles
  may be used in parallel.
- Progress callbacks run on the calling thread, never on Rayon workers.
- The encoder cannot be cancelled from the progress callback in this version.
- `frames` always means samples per channel, not the total interleaved count.
- A panic inside Rust is caught at the C boundary and reported as
  `TWINVQ_ERR_PANIC`.
- The default Rayon worker count is `max(1, logical_cores - 2)`. Use
  `twinvq_set_threads()` before the first encode to override it.

## License

`twinvq` is a derived work of FFmpeg and is distributed under the
**GNU Lesser General Public License, version 2.1 or later**. See `LICENSE`.
The source tarball in the package is included for LGPL compliance.
