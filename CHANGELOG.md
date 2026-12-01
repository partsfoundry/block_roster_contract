# Changelog

Dates are UTC. One line per release, what changed and why, so a reader of the diff has the
sentence beside it.

## Unreleased

- `write` returns `Result<(), WriteError>`. `WriteError` is a `#[non_exhaustive]` enum with one
  variant per cause: `PageShorterThanHeader`, and `TooManyDevices { count, capacity }`, which
  carries how many devices the caller passed and how many the page has room for. The unit struct
  `TooManyDevices` is gone.
- `Roster::devices` returns `Devices<'a>`, a named iterator that borrows the page and not the
  `Roster`. It is `Clone`, double-ended, exact-size and fused, and `for` loops over a `Roster` and
  over `&Roster` walk it.
- `Roster` derives `PartialEq`, `Eq` and `Hash`, and its `Debug` form lists the capacity word and
  the devices instead of the page's bytes. `ReadError` derives `Hash`.
- `Roster::capacity` returns the capacity word that `read` checked.
- `write`, `Roster::read` and `Roster::get` are `const fn`, so a build can lay out and check a page
  it embeds.
- `read` compares the count and capacity words with the page's room without converting them to
  `usize` first, so no target with a 16-bit `usize` truncates them.
- `write` and `Roster::read` document their refusals under `# Errors`; the crate page and `read`
  carry examples, and every example uses `?`.
- The documentation says "the writer" where it said "the kernel".
- Each release heading carries its date.
- `MAGIC` is the byte array `*b"blkrosv1"` (`[u8; 8]`), not those bytes read as a `u64`, so the
  constant reads as the page does on any endianness. `VERSION` is the pair 1.0 (`1 << 16`): the
  breaking part in the high half, the additions part in the low half. Its documentation lists what
  the version covers.
- `Roster::read` refuses a roster magic that differs only in its version digit with
  `ReadError::OtherVersion { digit }`, apart from `NotARoster`, so a reader can say that the page is
  a roster of another layout.
- A transport is the type `Transport`, a `#[repr(transparent)]` wrapper of the page's `u32`, with
  `new`, `get`, `name`, `Display`, `From<u32>` and `From<Transport> for u32`. Its kinds are the
  associated constants `VIRTUAL_IO_MEMORY_MAPPED_IO`, `VIRTUAL_IO_PCI` and
  `NON_VOLATILE_MEMORY_EXPRESS`, which replace the free `TRANSPORT_` constants and keep their
  numbers; the doc aliases `virtio`, `virtio-mmio`, `virtio-pci` and `nvme` find them. A
  number this build does not name is still a `Transport`.
- `Device`'s fields are private. `Device::new(transport, ordinal)` builds one, and
  `Device::transport` and `Device::ordinal` read it. `Roster::count_by_transport` takes a
  `Transport`.

## 0.1.0-pre.4 (2026-11-28)

- The writer now clears bytes past the last entry, so a reused buffer holds no stale entries:
  `write` sets every byte from the end of its last entry to the end of the page to zero. The proof
  that a written roster reads back as written starts from a page of any bytes and checks the
  cleared tail.

## 0.1.0-pre.3 (2026-11-25)

- `capacity_of(len)` is `entry_capacity(page_bytes)`, so the parameter carries its unit. The
  proof and its falsification patch take the new name.

## 0.1.0-pre.2 (2026-11-16)

- `Roster::read` returns `Result<Roster, ReadError>` instead of an `Option`, so a reader can tell a
  short mapping, a page of another kind and a broken writer apart.
- `Roster::read` checks the capacity word: it refuses a count past it, and a capacity word past the
  page.
- `ReadError` and `TooManyDevices` implement `Display` and `core::error::Error`.
- `Device` derives `Hash`, `PartialOrd` and `Ord`, sorting by transport and then by ordinal; the
  struct declares its fields in that order. The page layout stays as it was.
- `Roster::devices` returns an `ExactSizeIterator`. The parameter of `Roster::get` is `index`.
- The three transport constants carry search aliases: `virtio-mmio`, `virtio-pci` and `nvme`.
- The crate forbids `unsafe` code.
- The documentation says what a reader may trust: the header checks, and nothing about the
  ordinal or the transport of an entry.
- Two more proofs: `capacity_of` at every page length, and `read` on a whole 4096-byte page with
  any header.
- The package carries the crate, its falsification patches, the README, this file and the
  licenses, and none of the repository's workflows or settings.

## 0.1.0-pre.1 (2026-11-11)

- First version. The page's identity is `INTERFACE_ID` 5, `VERSION` 1 and the magic `blkrosv1`,
  whose digits are the version.

## BUGS

- The template's lag check guards the CI pin, not this file; a change that matters to a user of
  the crate belongs in a release line here.
