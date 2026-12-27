# twinvq documentation

The main crate README has moved to the repository root:
[README.md](../README.md).

It covers the VQF container format, supported modes, Cargo features, public
API, decoding and encoding algorithms, performance, the C API and Windows DLL,
build and test instructions, quality notes and licensing.

Additional documentation in this directory:

* [Usage guide](usage.md) — high-level and packet-level decoding, output
  formats, metadata, encoding, progress callbacks and errors.
* [VQF format notes](vqf-format.md) — container layout and packet framing.
* [Development notes](development.md) — building, testing, validation and
  regenerating the codebook tables.
* [Encoder state and roadmap](encoder-improvements.txt) — historical encoder
  design notes, measurements and remaining work.
* [Comparison with the NTT `tvqenc.dll`](dll-comparison.md) — function mapping
  and encoder differences.
* [Changelog](../CHANGELOG.md) — release history.
