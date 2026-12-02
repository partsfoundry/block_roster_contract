# block_roster_contract

> This crate moved to the module `moho_abi::block_roster` in [nifeos/moho_abi](https://github.com/nifeos/moho_abi).
> This repository is archived, and no change lands here.

[![check](https://github.com/partsfoundry/block_roster_contract/actions/workflows/ci.yml/badge.svg?branch=main)](https://github.com/partsfoundry/block_roster_contract/actions/workflows/ci.yml?query=branch%3Amain)
[![proofs](https://github.com/partsfoundry/block_roster_contract/actions/workflows/proofs.yml/badge.svg?branch=main)](https://github.com/partsfoundry/block_roster_contract/actions/workflows/proofs.yml?query=branch%3Amain)
[![license](https://img.shields.io/badge/license-MIT%20OR%20Apache--2.0-blue.svg)](https://github.com/partsfoundry/block_roster_contract#license)
[![minimum Rust version](https://img.shields.io/badge/rust-1.88%2B-blue.svg)](https://github.com/partsfoundry/block_roster_contract/blob/main/Cargo.toml)

The page that answers "what block devices are attached": a small, fixed-width, pointer-free layout
that one party writes once, at wiring time, and that other programs then map read-only and read.
`no_std`, no dependencies. The writer and the readers share this one definition, so they cannot
drift.

This is a shared page, not a message protocol. There is no request, no reply and no server. Holding
a roster tells a program that a device exists; it does not let the program touch it. Something else decides which program
gets which device's endpoint, so a program without the page has nowhere to
look.

How a program comes to hold the page, and to whom it declares `INTERFACE_ID`, are the business of
the system around this crate; the crate fixes the bytes and nothing else.

## The contract

The page is little-endian:

| bytes | field |
|---|---|
| `0..8` | `MAGIC`, the bytes `blkrosv1` |
| `8..12` | count: how many entries follow |
| `12..16` | capacity: how many entries this page has room for; the reader refuses a count past it |
| `16..` | entries, `ENTRY_BYTES` (8) each |

An entry is a `u32` ordinal (which device of this transport, counting from 0) and a `u32` transport
number. The type `Transport` wraps that number, and its kinds are
`Transport::VIRTUAL_IO_MEMORY_MAPPED_IO` (0), `Transport::VIRTUAL_IO_PCI` (1) and
`Transport::NON_VOLATILE_MEMORY_EXPRESS` (2).

- The roster carries no capacity in bytes. Ask the device for its size.
- `write` refuses with a `WriteError`, and leaves the page untouched, when the page cannot hold
  the header and the devices. It is `PageShorterThanHeader` for a page that holds no roster at
  all, and `TooManyDevices` for more devices than the page has room for, with both numbers.
- `Roster::read` refuses a page with a `ReadError` that names the refusal. It is `TooShort` when
  the page is shorter than the header, and `NotARoster` when the magic is wrong (a zeroed frame is
  not an empty roster). It is `OtherVersion` when the magic differs only in its version digit, a
  roster of another layout. It is `CountBeyondPage` when the count runs past what the page holds,
  `CapacityBeyondPage` when the capacity word does, and `CountBeyondCapacity` when the count is
  larger than the capacity word. A page longer than its capacity word reads, since a reader may map
  more than the writer laid out. A reader never indexes past its own mapping.
- `Device::new(transport, ordinal)` builds a `Device`, and `transport()` and `ordinal()` read
  it back; its fields are private.
- `Device` sorts by transport and then by ordinal, so a sorted listing groups the devices by bus.
  `Roster::devices` returns a `Devices` iterator that borrows the page, runs from both ends and
  knows its length; a `for` loop over a roster walks the same devices. `Roster::capacity` is the
  capacity word.
- `write`, `Roster::read` and `Roster::get` are `const fn`, so a build can lay out and check a page
  it embeds.
- A number the reader does not know as a transport is still a `Transport`, with no name
  (`Transport::name` returns `None`, and `Display` prints the number); the reader decides what to
  do with it.
- `read` checks the header and nothing else. The ordinal and the transport of each entry are the
  writer's numbers: a reader that indexes a table of its own by ordinal bounds the index itself.
  The page is a snapshot of the moment the writer laid it out, and it says nothing of a device
  attached later.
- The identity is `INTERFACE_ID` 5, `VERSION` 1.0 (`1 << 16`) and the magic `blkrosv1`.
  `INTERFACE_ID` names this interface when a program declares which interfaces it links, and it
  stays 5 for good. The version changes only with the layout, and its breaking part is also the
  last digit of the magic. A layout break raises both in one change, never the id, and an old
  reader then refuses the page as `OtherVersion`.

## EXAMPLES

```rust
use block_roster_contract::{Device, Roster, Transport};

fn main() -> Result<(), Box<dyn core::error::Error>> {
    // The writer lays the roster into a page it owns.
    let mut page = [0u8; 4096];
    let devices = [Device::new(Transport::VIRTUAL_IO_PCI, 0)];
    block_roster_contract::write(&mut page, &devices)?;

    // A reader holds the mapped page and borrows from it.
    let roster = Roster::read(&page)?;
    assert_eq!(roster.len(), 1);
    for device in &roster {
        assert_eq!(device.transport().name(), Some("virtio-pci"));
    }
    assert_eq!(roster.count_by_transport(Transport::VIRTUAL_IO_PCI), 1);
    Ok(())
}
```

## What is proven

Five Kani harnesses in `src/lib.rs` prove five things. `Roster::read` is total on any bytes, up to
three entries (40 bytes). `read` is also total on a whole 4096-byte page with any header, and every
entry it counts there can be fetched. `entry_capacity` never claims more room than a page of any length
has. `write` is total on any page length up to 40 bytes and refuses a page too short for its header.
`write` then `read` returns the same devices in order. Install Kani and run them as "Building and testing" below describes.

## Building and testing

```sh
cargo build
cargo test
rustup target add x86_64-unknown-none aarch64-unknown-none-softfloat riscv64imac-unknown-none-elf
cargo build --lib --target x86_64-unknown-none   # also aarch64-unknown-none-softfloat, riscv64imac-unknown-none-elf
```

Run `rustup target add` once, before the first bare-metal build. Without it, that build stops with
`can't find crate for core`. `cargo test` runs on the host and covers the unit tests and the
documentation tests, one of which is the example above.

### Running the proofs

The proofs need Kani, which `rustup` does not install. Run `cargo install --locked
kani-verifier --version 0.68.0`, then `cargo kani setup`. The setup step downloads a model
checker, so it needs network access. CI uses version 0.68.0, and another version may verify
differently.

Then `cargo kani`, from the crate's directory, runs all five harnesses. On an x86_64 Linux desktop
that takes one to two minutes and peaks near 2.5 gigabytes of memory. CI runs plain `cargo kani`,
with no extra flags. To run one harness, give its full path and `--exact`:

```sh
cargo kani --harness verification::write_is_total_on_any_page_length --exact
```

A passing run prints several lines that look alarming. All of them are expected:

- `warning: use of an unstable feature`, about `#![feature(register_tool)]`, which Kani sets.
- `warning: Found the following unsupported constructs: caller_location (1), foreign function (1)`,
  followed by "Verification will fail if one or more of these constructs is reachable". A harness
  that ends in `VERIFICATION:- SUCCESSFUL` never reached them.
- Many `aborting path on assume(false)` lines. They mark paths that a harness's assumptions
  rule out.
- Checks described as `internal error: entered unreachable code` or unreachable code, some of them
  under `Status: SUCCESS`. They report code that cannot run, and they are no failure.
- Source paths under `/home/runner/.rustup`, a directory that does not exist on your machine. They
  come from the toolchain Kani ships.

Trust the last line of the run: `Complete - 5 successfully verified harnesses, 0 failures, 5 total.`

### Running one falsification patch

```sh
patch -p1 --no-backup-if-mismatch < falsifications/verification.write_is_total_on_any_page_length.patch
cargo kani --harness verification::write_is_total_on_any_page_length --exact   # ends VERIFICATION:- FAILED
git checkout -- src
```

The harness name is the part of the patch's file name after `verification.`. Every patch turns its
harness red: the run ends with `VERIFICATION:- FAILED` and
`Complete - 0 successfully verified harnesses, 1 failures, 1 total.`, and `git checkout -- src`
reverts the patch. What the failed check says differs by patch, because Kani reports a failed
`assert_eq!`, or a split past the end of a slice, as a placeholder message from inside the standard
library:

- `verification.entry_capacity_fits_the_page_for_every_length.patch` fails on a check in this crate,
  `assertion failed: HEADER_BYTES + capacity * ENTRY_BYTES <= len`, which names `src/lib.rs`. Kani
  also lists `attempt to add with overflow` for the same harness.
- The other four patches fail on a message that begins `This is a placeholder message`, and the
  `File:` line below it names the standard library, not this crate. The
  `read_is_total_on_a_whole_page_with_any_header` patch fails in `split_at`, and the
  `write_is_total_on_any_page_length` patch in `split_at_mut`: each splits a slice past its end. The
  `write_then_read_returns_the_same_devices_in_order` patch fails in
  `core::panicking::assert_failed_inner`, the `assert_eq!` in the harness. The
  `read_is_total_and_every_counted_entry_is_gettable` patch lists both of those.

Each patch's header says which assertion or index it breaks. A reader compares the kind of
failure (a split past the end of a slice, or a failed `assert_eq!`) with that header, since the standard
library's file and line say nothing about this crate.

## BUGS

- `write` is machine-checked on pages of up to three entries (40 bytes) only. Its indexing on a
  longer page rests on `entry_capacity`, which the proofs cover at every length, and on host tests.
- The 4096-byte `read` harness holds the entries at zero, since no entry's contents decide an index.
  The 40-byte harness covers arbitrary entry contents.
- The minimum Rust version is 1.88 and not 1.85. The maintainers declined a change to 1.85: the
  reader slices entries with `slice::as_chunks`, stable since 1.88, and 1.85 would mean going back
  to `chunks_exact` and the conversion paths an earlier change removed on purpose.

## Minimum Rust version

Rust 1.88, the first release with `slice::as_chunks`, which the reader uses. To check it, install
that toolchain and a bare-metal target, then test and build with it:

```sh
rustup toolchain install 1.88 --profile minimal --target x86_64-unknown-none
cargo +1.88 test
cargo +1.88 build --lib --target x86_64-unknown-none
```

## License

Licensed under either of MIT (LICENSE-MIT) or Apache-2.0 (LICENSE-APACHE), at your option.
