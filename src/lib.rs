//! **What drives are attached**: the roster page, and the authority it is not. `lsblk` reads an
//! ambient `/sys/block`; here the writer lays this page out once at wiring time and it is mapped
//! read-only into exactly the programs granted it, so a program without it has nowhere to look.
//!
//! The roster says a device exists, its bus and its ordinal, and carries no capacity: size is
//! learned by asking the device, which takes the endpoint. Listing the drives and holding one are
//! different authorities, so the roster is a read-only mapping and not a verb: it has no server and
//! needs no seqlock.

//! The page, little-endian, fixed width and without pointers:
//! ```text
//!   0..8     MAGIC
//!   8..12    count: how many entries follow
//!   12..16   capacity: how many entries this page has room for
//!   16..     entries, ENTRY_BYTES each
//!   an entry:
//!   0..4     ordinal: which device of this transport, 0-based
//!   4..8     transport: a Transport number, one of its kinds below
//! ```
//!
//! [`Roster::read`] checks the header before it lends out an entry: the page holds the header, it
//! starts with [`MAGIC`] (a roster of another version is its own refusal), and the count fits both
//! the page and the capacity word, which in turn fits the page. Each refusal is its own
//! [`ReadError`].
//!
//! # Examples
//!
//! ```
//! use block_roster_contract::{Device, Roster, Transport};
//!
//! # fn main() -> Result<(), Box<dyn core::error::Error>> {
//! // The writer lays out the page once.
//! let mut page = [0u8; 4096];
//! let devices = [Device::new(Transport::NON_VOLATILE_MEMORY_EXPRESS, 0)];
//! block_roster_contract::write(&mut page, &devices)?;
//!
//! // A reader checks the header, then walks the devices.
//! let roster = Roster::read(&page)?;
//! for device in &roster {
//!     assert_eq!(device.transport().name(), Some("nvme"));
//! }
//! # Ok(())
//! # }
//! ```

//! # What a reader may trust
//!
//! The header checks are all `read` does. The ordinal and the transport of each entry are numbers
//! the writer chose, and nothing here bounds them: a reader that indexes a table of its own by
//! [`Device::ordinal`] bounds the index itself, and a transport it does not know has no name
//! ([`Transport::name`] returns `None`). The page is a snapshot of the moment the writer laid it
//! out. It does not change while a program holds it, and it says nothing of a device attached
//! later.

//! # Identity
//!
//! The page's identity is frozen: [`INTERFACE_ID`] is 5, [`VERSION`] is 1.0 (`1 << 16`) and
//! [`MAGIC`] is the bytes `blkrosv1`, whose last digit is the version's breaking part. The id stays
//! 5 for good. A layout break is a new version, which re-mints the magic in the same change; it is
//! never a new id, and a retired value is never reused.

#![no_std]
#![forbid(unsafe_code)]

#[cfg(doctest)]
#[doc = include_str!("../README.md")]
struct ReadmeExample;

/// The bytes `blkrosv1`, at offset 0. A page that does not start with this is not a roster, and in
/// particular a zeroed frame is not an empty one. The last byte is the digit of the version's
/// breaking part ([`VERSION`]); a bump re-mints both in one change.
pub const MAGIC: [u8; 8] = *b"blkrosv1";

/// The page layout's version: the breaking part in the high 16 bits, the additions part in the low
/// 16, so 1.0 here. It covers the header (the magic, the count word and the capacity word), the
/// width and order of an entry's two words, and the meaning of each [`Transport`] number. A break
/// raises the breaking part and re-mints the magic's last digit in the same change, and
/// `CHANGELOG.md` says what the new layout is. The digit has room up to 9, so a tenth layout
/// re-mints the magic's name as well.
pub const VERSION: u32 = 1 << 16;

const _: () = assert!(VERSION >> 16 <= 9 && MAGIC[7] == b'0' + (VERSION >> 16) as u8);

/// This interface's identity: 5, naming the block roster page. The number is the crate's to keep
/// across a rename and no other interface ever reuses it; the ids of the interfaces a program links
/// must all differ. A program that links this interface declares the pair of this id and
/// [`VERSION`].
pub const INTERFACE_ID: u64 = 5;

/// Bytes per entry. Two `u32`s, and the fixed width is what lets a reader index without parsing.
pub const ENTRY_BYTES: usize = 8;

/// Where the first entry starts: magic, count, capacity.
pub const HEADER_BYTES: usize = 16;

/// The bus a block device came off, as the page's transport word carries it.
///
/// The kinds are associated constants. A number this build does not name is still a `Transport`,
/// since a page from a newer writer may carry one: [`Transport::name`] answers `None` for it, and
/// its `Display` form prints the number.
///
/// # Examples
///
/// ```
/// use block_roster_contract::Transport;
///
/// assert_eq!(Transport::VIRTUAL_IO_PCI.get(), 1);
/// assert_eq!(Transport::new(2), Transport::NON_VOLATILE_MEMORY_EXPRESS);
/// assert_eq!(Transport::new(2).name(), Some("nvme"));
/// assert_eq!(Transport::new(99).name(), None);
/// ```
#[doc(alias = "virtio")]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
#[repr(transparent)]
pub struct Transport(u32);

impl Transport {
    /// A virtio-mmio device: the ordinal is its position among block devices on the mmio bus,
    /// counted the way the writer's own scan counts them.
    #[doc(alias = "virtio-mmio")]
    #[doc(alias = "TRANSPORT_VIRTIO_MEMORY_MAPPED_IO")]
    pub const VIRTUAL_IO_MEMORY_MAPPED_IO: Transport = Transport(0);

    /// A virtio-blk function on the `PCIe` bus (the virtio specification's Peripheral Component
    /// Interconnect (PCI) transport).
    #[doc(alias = "virtio-pci")]
    #[doc(alias = "TRANSPORT_VIRTIO_PCI")]
    pub const VIRTUAL_IO_PCI: Transport = Transport(1);

    /// An `NVMe` controller on the `PCIe` bus, found by its class code: the ordinal is its position
    /// among `NVMe` controllers in the writer's bus walk, so ordinal 0 is the first controller the
    /// writer finds.
    #[doc(alias = "nvme")]
    #[doc(alias = "TRANSPORT_NON_VOLATILE_MEMORY_EXPRESS")]
    pub const NON_VOLATILE_MEMORY_EXPRESS: Transport = Transport(2);

    /// The transport the page's word `number` names, whether or not this build knows it.
    #[must_use]
    pub const fn new(number: u32) -> Transport {
        Transport(number)
    }

    /// The number the page's transport word carries.
    #[must_use]
    pub const fn get(self) -> u32 {
        self.0
    }

    /// The transport's name, for a listing a person reads. `None` for a number this build does not
    /// know, which is what a reader of a page written by a newer writer would see.
    ///
    /// The printed names are the ones the outside world already uses rather than the identifiers:
    /// the virtio specification's two transports, and `nvme`, which is QEMU's device model, Linux's
    /// driver and device prefix, and what diagnostics for that hardware print.
    #[must_use]
    pub const fn name(self) -> Option<&'static str> {
        match self {
            Transport::VIRTUAL_IO_MEMORY_MAPPED_IO => Some("virtio-mmio"),
            Transport::VIRTUAL_IO_PCI => Some("virtio-pci"),
            Transport::NON_VOLATILE_MEMORY_EXPRESS => Some("nvme"),
            _ => None,
        }
    }
}

impl From<u32> for Transport {
    fn from(number: u32) -> Transport {
        Transport(number)
    }
}

impl From<Transport> for u32 {
    fn from(transport: Transport) -> u32 {
        transport.0
    }
}

/// The transport's [name](Transport::name), or `transport ` and the number for one this build does
/// not know.
impl core::fmt::Display for Transport {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self.name() {
            Some(name) => f.write_str(name),
            None => write!(f, "transport {}", self.0),
        }
    }
}

/// One attached block device: which bus, and which one of them.
///
/// Deliberately not a handle. Holding this tells you a device exists; it does not let you touch it,
/// and there is no method here that turns one into the other. The system that wires the machine
/// decides which program gets which device's endpoint, at wiring time, and nothing a program
/// computes from a roster can change that.
///
/// Both are the writer's numbers, unchecked: see "What a reader may trust" in the crate
/// documentation. The fields are private, behind [`Device::new`] and the two getters.
///
/// The derived order sorts by transport and then by ordinal, so a sorted listing groups the
/// devices by bus. The order of the fields is that sort order, and it is published behavior:
/// moving a field changes how every caller's sorted listing reads. The page layout does not follow
/// the field order, since [`write()`] and [`Roster::get`] name each field.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Device {
    /// The bus the device came off.
    transport: Transport,
    /// Which block device of this transport, 0-based, in the order the writer's scan finds them.
    ordinal: u32,
}

impl Device {
    /// The device `ordinal` of `transport`, 0-based.
    #[must_use]
    pub const fn new(transport: Transport, ordinal: u32) -> Device {
        Device { transport, ordinal }
    }

    /// The bus the device came off.
    #[must_use]
    pub const fn transport(&self) -> Transport {
        self.transport
    }

    /// Which block device of its transport this is, 0-based, in the order the writer's scan finds
    /// them.
    #[must_use]
    pub const fn ordinal(&self) -> u32 {
        self.ordinal
    }

    /// The transport's name, for a listing a person reads: [`Transport::name`] of
    /// [`Device::transport`]. `None` for a number this build does not know.
    #[must_use]
    pub const fn transport_name(&self) -> Option<&'static str> {
        self.transport.name()
    }

    /// The device one entry of a page holds: the ordinal in its first four bytes, the transport
    /// in the next four.
    const fn from_entry(entry: &[u8; ENTRY_BYTES]) -> Device {
        Device {
            transport: Transport(u32::from_le_bytes([entry[4], entry[5], entry[6], entry[7]])),
            ordinal: u32::from_le_bytes([entry[0], entry[1], entry[2], entry[3]]),
        }
    }
}

/// How many entries a page of `page_bytes` bytes can hold.
pub const fn entry_capacity(page_bytes: usize) -> usize {
    if page_bytes < HEADER_BYTES {
        0
    } else {
        (page_bytes - HEADER_BYTES) / ENTRY_BYTES
    }
}

/// Lay a roster into `page`, never panicking. Every byte past the last entry, to the end of
/// `page`, is set to zero, so a reused buffer that held a longer list keeps none of its entries.
///
/// A page with room for more than `u32::MAX` entries records a capacity of `u32::MAX`.
///
/// One writer calls this, once, before any program can see the page (see the crate header).
///
/// # Errors
///
/// [`WriteError::PageShorterThanHeader`] when `page` is shorter than [`HEADER_BYTES`], and
/// [`WriteError::TooManyDevices`] when `devices` holds more entries than the capacity word the page
/// would carry: [`entry_capacity`] for the page's length, or `u32::MAX` past that. Either refusal
/// leaves `page` untouched.
///
/// # Examples
///
/// ```
/// # use block_roster_contract::*;
/// # fn main() -> Result<(), Box<dyn core::error::Error>> {
/// let mut page = [0u8; 4096];
/// let devices = [
///     Device::new(Transport::VIRTUAL_IO_MEMORY_MAPPED_IO, 0),
///     Device::new(Transport::VIRTUAL_IO_PCI, 0),
///     Device::new(Transport::NON_VOLATILE_MEMORY_EXPRESS, 0),
/// ];
/// block_roster_contract::write(&mut page, &devices)?;
///
/// let roster = Roster::read(&page)?;
/// assert_eq!(roster.len(), 3);
/// assert_eq!(roster.get(2).and_then(|device| device.transport().name()), Some("nvme"));
///
/// // A page with room for one device refuses three, and keeps what it held.
/// let mut small = [0u8; 24];
/// let refusal = block_roster_contract::write(&mut small, &devices);
/// assert!(matches!(refusal, Err(WriteError::TooManyDevices { count: 3, capacity: 1, .. })));
/// assert_eq!(small, [0u8; 24]);
/// # Ok(())
/// # }
/// ```
pub const fn write(page: &mut [u8], devices: &[Device]) -> Result<(), WriteError> {
    if page.len() < HEADER_BYTES {
        return Err(WriteError::PageShorterThanHeader);
    }
    let room = entry_capacity(page.len());
    let capacity = if fits(u32::MAX, room) {
        u32::MAX
    } else {
        // `room` is below `u32::MAX` here, so the conversion keeps every bit.
        room as u32
    };
    if !fits_count(devices.len(), capacity) {
        return Err(WriteError::TooManyDevices {
            count: devices.len(),
            capacity,
        });
    }
    // `devices.len()` is at most `capacity`, a `u32`, so the conversion keeps every bit.
    let count = devices.len() as u32;
    store(page, 0, &MAGIC);
    store(page, 8, &count.to_le_bytes());
    store(page, 12, &capacity.to_le_bytes());
    let mut index = 0;
    while index < devices.len() {
        let at = HEADER_BYTES + index * ENTRY_BYTES;
        store(page, at, &devices[index].ordinal.to_le_bytes());
        store(page, at + 4, &devices[index].transport.0.to_le_bytes());
        index += 1;
    }
    let mut at = HEADER_BYTES + devices.len() * ENTRY_BYTES;
    while at < page.len() {
        page[at] = 0;
        at += 1;
    }
    Ok(())
}

/// Copies `bytes` into `page` from offset `at`. The callers have checked that it fits.
const fn store(page: &mut [u8], at: usize, bytes: &[u8]) {
    let (_, tail) = page.split_at_mut(at);
    let (place, _) = tail.split_at_mut(bytes.len());
    place.copy_from_slice(bytes);
}

/// Whether a header word of `word` entries fits in `room` entries. The comparison widens both to
/// `u64`, so no `usize` narrower than 32 bits truncates the word.
const fn fits(word: u32, room: usize) -> bool {
    (word as u64) <= (room as u64)
}

/// Whether `count` devices fit in a capacity word of `capacity`, compared without truncating either.
const fn fits_count(count: usize, capacity: u32) -> bool {
    (count as u64) <= (capacity as u64)
}

/// The little-endian `u32` at `at` in `page`. The caller has checked that the page holds it.
const fn word(page: &[u8], at: usize) -> u32 {
    u32::from_le_bytes([page[at], page[at + 1], page[at + 2], page[at + 3]])
}

/// Why [`write()`] refused a page. Each variant is its own cause. The writer treats either as a
/// wiring bug rather than a runtime condition: a machine with more disks than a page can name is a
/// machine this design has to be told about.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum WriteError {
    /// The page is shorter than [`HEADER_BYTES`], so it holds no roster at all, not even one with
    /// a count of zero.
    PageShorterThanHeader,
    /// The page holds the header but not `count` entries: the capacity word it would carry is
    /// `capacity`, the room [`entry_capacity`] gives for its length, or `u32::MAX` past that.
    #[non_exhaustive]
    TooManyDevices {
        /// How many devices the caller passed.
        count: usize,
        /// How many entries the page has room for.
        capacity: u32,
    },
}

impl core::fmt::Display for WriteError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            WriteError::PageShorterThanHeader => {
                f.write_str("the page is shorter than the roster header")
            }
            WriteError::TooManyDevices { count, capacity } => {
                write!(f, "the page has room for {capacity} of the {count} devices")
            }
        }
    }
}

impl core::error::Error for WriteError {}

/// Why [`Roster::read`] refused a page. Each refusal points at a different fault, so a reader can
/// report which one it met without parsing the page itself.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum ReadError {
    /// The page is shorter than [`HEADER_BYTES`], so it cannot hold even an empty roster: the
    /// mapping is shorter than the page it stands for.
    TooShort,
    /// The page does not start with [`MAGIC`] or with a roster magic of another version: a frame
    /// nobody wrote, or a page of another kind.
    NotARoster,
    /// The page starts with a roster magic whose version digit is `digit`, not the digit of this
    /// build's [`VERSION`]: a roster from a writer of another layout, which this build cannot read.
    #[non_exhaustive]
    OtherVersion {
        /// The digit the page's magic ends with.
        digit: u8,
    },
    /// The count word names more entries than the page has room for: the writer is broken, or
    /// the mapping is shorter than the page.
    CountBeyondPage,
    /// The capacity word names more entries than the page has room for: the mapping is shorter
    /// than the page the writer laid out.
    CapacityBeyondPage,
    /// The count word names more entries than the page's own capacity word: the writer is broken.
    CountBeyondCapacity,
}

impl core::fmt::Display for ReadError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.write_str(match self {
            ReadError::TooShort => "the page is shorter than the roster header",
            ReadError::NotARoster => "the page does not start with the roster magic",
            ReadError::OtherVersion { digit } => {
                return write!(
                    f,
                    "the page is a roster of version digit {}, not {}",
                    *digit as char, MAGIC[7] as char
                );
            }
            ReadError::CountBeyondPage => "the roster's count runs past the end of the page",
            ReadError::CapacityBeyondPage => {
                "the roster's capacity word claims more room than the page has"
            }
            ReadError::CountBeyondCapacity => {
                "the roster's count is larger than its own capacity word"
            }
        })
    }
}

impl core::error::Error for ReadError {}

/// A roster page a program holds, borrowed rather than copied.
///
/// Two rosters are equal when they hold the same devices in the same order and the same capacity
/// word. Its `Debug` form lists the devices, not the bytes they came from.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub struct Roster<'a> {
    /// The counted entries and nothing past them.
    entries: &'a [[u8; ENTRY_BYTES]],
    /// The capacity word, which `read` checked against the page.
    capacity: usize,
}

impl core::fmt::Debug for Roster<'_> {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("Roster")
            .field("capacity", &self.capacity)
            .field("devices", &self.devices())
            .finish()
    }
}

impl<'a> Roster<'a> {
    /// Read a mapped page, or say why it is not a roster.
    ///
    /// `read` checks the header against the page in this order: the page holds the header
    /// ([`ReadError::TooShort`]), it starts with [`MAGIC`] ([`ReadError::NotARoster`], or
    /// [`ReadError::OtherVersion`] for a roster magic with another version digit), the count
    /// fits the page ([`ReadError::CountBeyondPage`]), the capacity word fits the page
    /// ([`ReadError::CapacityBeyondPage`]), and the count fits the capacity word
    /// ([`ReadError::CountBeyondCapacity`]). A page longer than the capacity word says is
    /// accepted: a reader may map more than the writer laid out.
    ///
    /// Every refusal matters for the same reason: this page arrives from outside the program, and a
    /// reader that trusted a header it did not check would index past its own mapping.
    ///
    /// `read` is a `const fn`, so a build can check a page it embeds.
    ///
    /// # Errors
    ///
    /// The first check the page fails, in the order above: [`ReadError::TooShort`],
    /// [`ReadError::NotARoster`], [`ReadError::OtherVersion`], [`ReadError::CountBeyondPage`],
    /// [`ReadError::CapacityBeyondPage`] or [`ReadError::CountBeyondCapacity`].
    ///
    /// # Examples
    ///
    /// ```
    /// use block_roster_contract::{Device, ReadError, Roster, Transport};
    ///
    /// # fn main() -> Result<(), Box<dyn core::error::Error>> {
    /// let mut page = [0u8; 64];
    /// block_roster_contract::write(&mut page, &[Device::new(Transport::VIRTUAL_IO_PCI, 0)])?;
    /// let roster = Roster::read(&page)?;
    /// assert_eq!(roster.len(), 1);
    /// assert_eq!(roster.capacity(), 6);
    ///
    /// // A frame nobody wrote is not an empty roster.
    /// assert_eq!(Roster::read(&[0u8; 64]), Err(ReadError::NotARoster));
    /// # Ok(())
    /// # }
    /// ```
    pub const fn read(page: &'a [u8]) -> Result<Roster<'a>, ReadError> {
        if page.len() < HEADER_BYTES {
            return Err(ReadError::TooShort);
        }
        let mut at = 0;
        while at < MAGIC.len() - 1 {
            if page[at] != MAGIC[at] {
                return Err(ReadError::NotARoster);
            }
            at += 1;
        }
        let digit = page[MAGIC.len() - 1];
        if digit != MAGIC[MAGIC.len() - 1] {
            return Err(if digit.is_ascii_digit() {
                ReadError::OtherVersion { digit }
            } else {
                ReadError::NotARoster
            });
        }
        let room = entry_capacity(page.len());
        let count = word(page, 8);
        let capacity = word(page, 12);
        if !fits(count, room) {
            return Err(ReadError::CountBeyondPage);
        }
        if !fits(capacity, room) {
            return Err(ReadError::CapacityBeyondPage);
        }
        if count > capacity {
            return Err(ReadError::CountBeyondCapacity);
        }
        let (_, body) = page.split_at(HEADER_BYTES);
        let (entries, _) = body.as_chunks::<ENTRY_BYTES>();
        // Both words fit `room`, a `usize`, so the conversions keep every bit.
        let (entries, _) = entries.split_at(count as usize);
        Ok(Roster {
            entries,
            capacity: capacity as usize,
        })
    }

    /// How many devices are attached.
    pub const fn len(&self) -> usize {
        self.entries.len()
    }

    /// Whether the machine has no block devices at all. A real answer, not an error: a diskless
    /// boot is a thing a machine can do.
    pub const fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// How many entries the writer laid out room for: the page's capacity word, which
    /// [`Roster::read`] checked against the page. It is at least [`Roster::len`].
    pub const fn capacity(&self) -> usize {
        self.capacity
    }

    /// The device at `index`, counting from 0, or `None` past the end.
    pub const fn get(&self, index: usize) -> Option<Device> {
        if index < self.entries.len() {
            Some(Device::from_entry(&self.entries[index]))
        } else {
            None
        }
    }

    /// Every device, in the order the writer found them. The iterator borrows the page, not the
    /// `Roster`, and it knows its length, which is [`Roster::len`].
    pub fn devices(&self) -> Devices<'a> {
        Devices {
            entries: self.entries.iter(),
        }
    }

    /// How many of the devices came off `transport`.
    #[must_use]
    pub fn count_by_transport(&self, transport: Transport) -> usize {
        self.devices()
            .filter(|device| device.transport() == transport)
            .count()
    }
}

impl<'a> IntoIterator for Roster<'a> {
    type Item = Device;
    type IntoIter = Devices<'a>;

    fn into_iter(self) -> Devices<'a> {
        self.devices()
    }
}

impl<'a> IntoIterator for &Roster<'a> {
    type Item = Device;
    type IntoIter = Devices<'a>;

    fn into_iter(self) -> Devices<'a> {
        self.devices()
    }
}

/// The devices of a [`Roster`], in page order, from [`Roster::devices`] or a `for` loop over a
/// roster. It borrows the page, so it may outlive the `Roster` it came from. Its `Debug` form lists
/// the devices it has left.
#[derive(Clone)]
pub struct Devices<'a> {
    /// The entries not yet yielded.
    entries: core::slice::Iter<'a, [u8; ENTRY_BYTES]>,
}

impl core::fmt::Debug for Devices<'_> {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_list().entries(self.clone()).finish()
    }
}

impl Iterator for Devices<'_> {
    type Item = Device;

    fn next(&mut self) -> Option<Device> {
        self.entries.next().map(Device::from_entry)
    }

    fn size_hint(&self) -> (usize, Option<usize>) {
        self.entries.size_hint()
    }
}

impl DoubleEndedIterator for Devices<'_> {
    fn next_back(&mut self) -> Option<Device> {
        self.entries.next_back().map(Device::from_entry)
    }
}

impl ExactSizeIterator for Devices<'_> {}

impl core::iter::FusedIterator for Devices<'_> {}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> [Device; 4] {
        [
            Device::new(Transport::VIRTUAL_IO_MEMORY_MAPPED_IO, 0),
            Device::new(Transport::VIRTUAL_IO_MEMORY_MAPPED_IO, 1),
            Device::new(Transport::VIRTUAL_IO_MEMORY_MAPPED_IO, 2),
            Device::new(Transport::VIRTUAL_IO_PCI, 0),
        ]
    }

    #[test]
    fn a_roster_survives_the_round_trip() {
        let mut page = [0u8; 4096];
        write(&mut page, &sample()).unwrap();
        let roster = Roster::read(&page).unwrap();
        assert_eq!(roster.len(), 4);
        assert!(!roster.is_empty());
        for (index, want) in sample().iter().enumerate() {
            assert_eq!(roster.get(index).unwrap(), *want);
        }
        assert_eq!(
            roster.get(4),
            None,
            "past the end is None, not the next entry"
        );
        assert_eq!(
            roster.count_by_transport(Transport::VIRTUAL_IO_MEMORY_MAPPED_IO),
            3
        );
        assert_eq!(roster.count_by_transport(Transport::VIRTUAL_IO_PCI), 1);
        assert_eq!(
            roster.count_by_transport(Transport::NON_VOLATILE_MEMORY_EXPRESS),
            0
        );
        assert_eq!(roster.devices().len(), 4);
        assert!(roster.devices().eq(sample()));
    }

    /// The refusal that costs nothing and buys the most: a frame nobody wrote is not a machine
    /// with no disks. Reading it as "zero devices" would be a lie that looks like a fact, and it
    /// is exactly what a wrongly wired mapping produces.
    #[test]
    fn a_zeroed_page_is_not_an_empty_roster() {
        let page = [0u8; 4096];
        assert_eq!(Roster::read(&page).err(), Some(ReadError::NotARoster));

        // Whereas a roster the writer deliberately wrote empty reads as empty.
        let mut page = [0u8; 4096];
        write(&mut page, &[]).unwrap();
        let roster = Roster::read(&page).unwrap();
        assert!(roster.is_empty());
        assert_eq!(roster.get(0), None);
    }

    /// A count larger than the page can hold is refused rather than trusted. The reader is a
    /// `no_std` program indexing a mapping; believing this number is how it walks off the end.
    #[test]
    fn a_lying_count_is_refused() {
        let mut page = [0u8; 64]; // room for six entries
        write(&mut page, &sample()).unwrap();
        assert!(Roster::read(&page).is_ok());
        page[8..12].copy_from_slice(&7u32.to_le_bytes());
        assert_eq!(Roster::read(&page).err(), Some(ReadError::CountBeyondPage));
        // And exactly at capacity is fine, because the boundary is the interesting one.
        page[8..12].copy_from_slice(&6u32.to_le_bytes());
        assert!(Roster::read(&page).is_ok());
    }

    /// A capacity word larger than the page has room for means the reader holds less of the page
    /// than the writer laid out, even when the count still fits.
    #[test]
    fn a_capacity_word_past_the_page_is_refused() {
        let mut page = [0u8; 64]; // room for six entries
        write(&mut page, &sample()).unwrap();
        page[12..16].copy_from_slice(&7u32.to_le_bytes());
        assert_eq!(
            Roster::read(&page).err(),
            Some(ReadError::CapacityBeyondPage)
        );
        // The writer's own page, read through a mapping one entry short of it.
        write(&mut page, &sample()).unwrap();
        assert_eq!(
            Roster::read(&page[..56]).err(),
            Some(ReadError::CapacityBeyondPage)
        );
        page[12..16].copy_from_slice(&6u32.to_le_bytes());
        assert!(Roster::read(&page).is_ok());
    }

    /// A count larger than the page's own capacity word came from a broken writer, even when the
    /// page has room for the entries.
    #[test]
    fn a_count_past_the_capacity_word_is_refused() {
        let mut page = [0u8; 64]; // room for six entries
        write(&mut page, &sample()).unwrap();
        page[12..16].copy_from_slice(&3u32.to_le_bytes());
        assert_eq!(
            Roster::read(&page).err(),
            Some(ReadError::CountBeyondCapacity)
        );
        page[12..16].copy_from_slice(&4u32.to_le_bytes());
        assert_eq!(Roster::read(&page).map(|roster| roster.len()), Ok(4));
    }

    /// A reader may map more than the writer laid out: a capacity word smaller than the room the
    /// page has is accepted, and the entries past the count are not read.
    #[test]
    fn a_page_longer_than_its_capacity_word_reads() {
        let mut page = [0xA5u8; 64];
        write(&mut page[..HEADER_BYTES + 4 * ENTRY_BYTES], &sample()).unwrap();
        let roster = Roster::read(&page).unwrap();
        assert_eq!(roster.len(), 4);
        assert_eq!(roster.get(4), None);
        assert!(roster.devices().eq(sample()));
    }

    /// Each refusal says something different, so a log line names the fault.
    #[test]
    fn every_refusal_has_its_own_message() {
        let errors = [
            ReadError::TooShort,
            ReadError::NotARoster,
            ReadError::OtherVersion { digit: b'2' },
            ReadError::CountBeyondPage,
            ReadError::CapacityBeyondPage,
            ReadError::CountBeyondCapacity,
        ];
        let mut messages = [[0u8; 128]; 6];
        let mut lengths = [0usize; 6];
        for (index, error) in errors.iter().enumerate() {
            lengths[index] = render(error, &mut messages[index]);
            assert!(lengths[index] > 0);
        }
        for first in 0..errors.len() {
            for second in first + 1..errors.len() {
                assert_ne!(
                    messages[first][..lengths[first]],
                    messages[second][..lengths[second]]
                );
            }
        }
        let mut message = [0u8; 128];
        let length = render(&WriteError::PageShorterThanHeader, &mut message);
        assert_eq!(
            &message[..length],
            b"the page is shorter than the roster header"
        );
        let too_many = WriteError::TooManyDevices {
            count: 4,
            capacity: 1,
        };
        let length = render(&too_many, &mut message);
        assert_eq!(
            &message[..length],
            b"the page has room for 1 of the 4 devices"
        );
        fn is_error<E: core::error::Error>(_: &E) {}
        is_error(&too_many);
        is_error(&ReadError::TooShort);
    }

    /// Writes `value`'s `Display` text into `buffer` and returns its length, with no allocator.
    fn render(value: &dyn core::fmt::Display, buffer: &mut [u8]) -> usize {
        struct Cursor<'b> {
            buffer: &'b mut [u8],
            used_bytes: usize,
        }
        impl core::fmt::Write for Cursor<'_> {
            fn write_str(&mut self, text: &str) -> core::fmt::Result {
                let end = self.used_bytes + text.len();
                self.buffer
                    .get_mut(self.used_bytes..end)
                    .ok_or(core::fmt::Error)?
                    .copy_from_slice(text.as_bytes());
                self.used_bytes = end;
                Ok(())
            }
        }
        let mut cursor = Cursor {
            buffer,
            used_bytes: 0,
        };
        core::fmt::write(&mut cursor, format_args!("{value}")).unwrap();
        cursor.used_bytes
    }

    /// The derived order is published behavior: by transport first, then by ordinal, so a sorted
    /// listing groups the devices by bus. Moving a field of `Device` fails this test.
    #[test]
    fn devices_sort_by_transport_then_ordinal() {
        let mut devices = [
            Device::new(Transport::VIRTUAL_IO_PCI, 0),
            Device::new(Transport::VIRTUAL_IO_MEMORY_MAPPED_IO, 1),
            Device::new(Transport::NON_VOLATILE_MEMORY_EXPRESS, 0),
            Device::new(Transport::VIRTUAL_IO_MEMORY_MAPPED_IO, 0),
        ];
        devices.sort();
        let order = devices.map(|device| (device.transport().get(), device.ordinal()));
        assert_eq!(order, [(0, 0), (0, 1), (1, 0), (2, 0)]);
    }

    /// Each half of an entry lands in its own field, read from the bytes the layout names.
    #[test]
    fn an_entry_reads_its_ordinal_then_its_transport() {
        let mut page = [0u8; HEADER_BYTES + ENTRY_BYTES];
        write(&mut page, &[Device::new(Transport::new(0), 0)]).unwrap();
        page[HEADER_BYTES..].copy_from_slice(&[1, 2, 3, 4, 5, 6, 7, 8]);
        let device = Roster::read(&page).unwrap().get(0).unwrap();
        assert_eq!(device.ordinal(), 0x0403_0201);
        assert_eq!(device.transport(), Transport::new(0x0807_0605));
        assert_eq!(
            device,
            Device::new(Transport::new(0x0807_0605), 0x0403_0201)
        );
    }

    #[test]
    fn a_page_too_small_for_its_devices_is_refused_at_write() {
        let mut page = [0u8; HEADER_BYTES + ENTRY_BYTES]; // room for one
        assert_eq!(
            write(&mut page, &sample()),
            Err(WriteError::TooManyDevices {
                count: 4,
                capacity: 1
            })
        );
        assert_eq!(write(&mut page, &sample()[..1]), Ok(()));
        assert_eq!(entry_capacity(0), 0, "a page with no header holds nothing");
        assert_eq!(entry_capacity(HEADER_BYTES), 0);
    }

    /// A page shorter than the header holds no roster, not even an empty one, so `write` refuses it
    /// rather than slicing past its end. Every length from zero to two entries past the header,
    /// with zero to two devices, either fits or is refused, and a refused page is left as it was.
    #[test]
    fn write_refuses_a_page_too_short_for_its_header_and_never_panics() {
        let devices = sample();
        for len in 0..=HEADER_BYTES + 2 * ENTRY_BYTES {
            for count in 0..=2 {
                let mut page = [0xA5u8; HEADER_BYTES + 2 * ENTRY_BYTES];
                let fits = len >= HEADER_BYTES && count <= entry_capacity(len);
                let result = write(&mut page[..len], &devices[..count]);
                assert_eq!(result.is_ok(), fits, "length {len}, {count} devices");
                if fits {
                    assert_eq!(
                        Roster::read(&page[..len]).map(|roster| roster.len()),
                        Ok(count)
                    );
                } else {
                    assert!(
                        page.iter().all(|&byte| byte == 0xA5),
                        "a refused page is untouched"
                    );
                }
            }
        }
        assert_eq!(write(&mut [], &[]), Err(WriteError::PageShorterThanHeader));
        assert_eq!(
            write(&mut [0u8; HEADER_BYTES - 1], &[]),
            Err(WriteError::PageShorterThanHeader)
        );
        assert_eq!(
            write(&mut [0u8; HEADER_BYTES], &devices[..1]),
            Err(WriteError::TooManyDevices {
                count: 1,
                capacity: 0
            })
        );
    }

    /// A frame reused for a shorter list keeps none of the longer one: `write` clears every byte
    /// past its last entry, so the old entries are gone from the page and not merely uncounted.
    #[test]
    fn a_shorter_list_written_over_a_longer_one_leaves_only_zeros_after_it() {
        let mut page = [0xA5u8; HEADER_BYTES + 6 * ENTRY_BYTES];
        assert_eq!(write(&mut page, &sample()), Ok(()));
        assert_eq!(write(&mut page, &sample()[..1]), Ok(()));
        let end = HEADER_BYTES + ENTRY_BYTES;
        assert!(
            page[end..].iter().all(|&byte| byte == 0),
            "every byte past the last entry is zero"
        );
        let roster = Roster::read(&page).unwrap();
        assert_eq!(roster.len(), 1);
        assert_eq!(roster.get(0), Some(sample()[0]));
    }

    #[test]
    fn transports_are_named_and_an_unknown_one_is_not_guessed() {
        assert_eq!(
            Device::new(Transport::VIRTUAL_IO_MEMORY_MAPPED_IO, 0).transport_name(),
            Some("virtio-mmio"),
        );
        assert_eq!(
            Device::new(Transport::VIRTUAL_IO_PCI, 0).transport_name(),
            Some("virtio-pci"),
        );
        assert_eq!(
            Device::new(Transport::NON_VOLATILE_MEMORY_EXPRESS, 0).transport_name(),
            Some("nvme"),
        );
        assert_eq!(Device::new(Transport::new(99), 0).transport_name(), None,);
    }

    /// The kinds are wire values a `no_std` reader built from another commit compares against, so
    /// an identifier may move and its number may not. Pinned as literals because a test written
    /// against the constants would follow a renumbering instead of catching it.
    #[test]
    fn the_transport_kinds_keep_their_wire_values() {
        assert_eq!(Transport::VIRTUAL_IO_MEMORY_MAPPED_IO.get(), 0);
        assert_eq!(Transport::VIRTUAL_IO_PCI.get(), 1);
        assert_eq!(Transport::NON_VOLATILE_MEMORY_EXPRESS.get(), 2);
        assert_eq!(u32::from(Transport::NON_VOLATILE_MEMORY_EXPRESS), 2);
        assert_eq!(Transport::from(1), Transport::VIRTUAL_IO_PCI);
        assert_eq!(Transport::new(7).get(), 7);
    }

    /// A transport prints its name, and one this build does not know prints its number.
    #[test]
    fn a_transport_prints_its_name_or_its_number() {
        let mut message = [0u8; 32];
        let length = render(&Transport::VIRTUAL_IO_MEMORY_MAPPED_IO, &mut message);
        assert_eq!(&message[..length], b"virtio-mmio");
        let length = render(&Transport::NON_VOLATILE_MEMORY_EXPRESS, &mut message);
        assert_eq!(&message[..length], b"nvme");
        let length = render(&Transport::new(99), &mut message);
        assert_eq!(&message[..length], b"transport 99");
    }

    /// The magic is a fixed byte string on disk, not whatever `u64::from_le_bytes` happens to
    /// produce today. Spelling it out is what makes a page written by one build readable by
    /// another built on a different endianness.
    #[test]
    fn the_identity_keeps_its_frozen_values() {
        assert_eq!(INTERFACE_ID, 5);
        assert_eq!(VERSION, 0x0001_0000);
        assert_eq!(MAGIC, *b"blkrosv1");
    }

    /// A roster magic that differs only in its version digit is a roster of another layout, told
    /// apart from a page that is no roster at all.
    #[test]
    fn a_roster_of_another_version_is_its_own_refusal() {
        let mut page = [0u8; 64];
        write(&mut page, &sample()[..1]).unwrap();
        page[7] = b'2';
        assert_eq!(
            Roster::read(&page),
            Err(ReadError::OtherVersion { digit: b'2' })
        );
        let mut message = [0u8; 64];
        let length = render(&ReadError::OtherVersion { digit: b'2' }, &mut message);
        assert_eq!(
            &message[..length],
            b"the page is a roster of version digit 2, not 1"
        );
        page[7] = b'x';
        assert_eq!(Roster::read(&page), Err(ReadError::NotARoster));
        page[7] = b'1';
        page[6] = b'w';
        assert_eq!(Roster::read(&page), Err(ReadError::NotARoster));
        page[6] = b'v';
        page[0] = b'c';
        assert_eq!(Roster::read(&page), Err(ReadError::NotARoster));
        page[0] = b'b';
        assert!(Roster::read(&page).is_ok());
    }

    #[test]
    fn the_magic_is_the_bytes_it_says_it_is() {
        let mut page = [0u8; 4096];
        write(&mut page, &[]).unwrap();
        assert_eq!(&page[..8], b"blkrosv1");
    }

    /// The iterator has a name, runs from both ends, knows its length and stays done once done.
    /// It borrows the page, so it outlives the `Roster` it came from, and a `for` loop takes a
    /// roster or a reference to one.
    #[test]
    fn devices_is_a_named_iterator_over_the_page() {
        let mut page = [0u8; 64];
        write(&mut page, &sample()).unwrap();
        let mut devices: Devices<'_> = Roster::read(&page).unwrap().devices();
        assert_eq!(devices.len(), 4);
        assert_eq!(devices.size_hint(), (4, Some(4)));
        assert_eq!(devices.next_back(), Some(sample()[3]));
        assert_eq!(devices.next(), Some(sample()[0]));
        assert_eq!(devices.len(), 2);
        let rest = devices.clone();
        assert!(rest.eq(sample()[1..3].iter().copied()));
        assert_eq!(devices.by_ref().count(), 2);
        assert_eq!(devices.next(), None);
        assert_eq!(devices.next_back(), None);

        let roster = Roster::read(&page).unwrap();
        let mut seen = 0;
        for device in &roster {
            assert_eq!(device, sample()[seen]);
            seen += 1;
        }
        for (index, device) in roster.into_iter().rev().enumerate() {
            assert_eq!(device, sample()[3 - index]);
        }
        assert_eq!(seen, 4);
    }

    /// `Debug` prints the capacity and the devices, not the page's bytes.
    #[test]
    fn a_roster_prints_its_devices() {
        let mut page = [0u8; HEADER_BYTES + 2 * ENTRY_BYTES];
        write(&mut page, &[Device::new(Transport::VIRTUAL_IO_PCI, 3)]).unwrap();
        let roster = Roster::read(&page).unwrap();
        let mut text = [0u8; 128];
        let length = render(&Shown(&roster), &mut text);
        assert_eq!(
            core::str::from_utf8(&text[..length]).unwrap(),
            "Roster { capacity: 2, devices: [Device { transport: Transport(1), ordinal: 3 }] }"
        );
        let length = render(&Shown(&roster.devices()), &mut text);
        assert_eq!(
            core::str::from_utf8(&text[..length]).unwrap(),
            "[Device { transport: Transport(1), ordinal: 3 }]"
        );
    }

    /// Shows a value's `Debug` form through `Display`, for `render`.
    struct Shown<'v, T: core::fmt::Debug>(&'v T);

    impl<T: core::fmt::Debug> core::fmt::Display for Shown<'_, T> {
        fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
            write!(f, "{:?}", self.0)
        }
    }

    /// Two rosters are equal when their devices and capacity words are, wherever the bytes live.
    #[test]
    fn rosters_compare_by_devices_and_capacity() {
        let mut first = [0u8; 64];
        let mut second = [0xA5u8; 64];
        write(&mut first, &sample()).unwrap();
        write(&mut second, &sample()).unwrap();
        assert_eq!(Roster::read(&first), Roster::read(&second));
        write(&mut second, &sample()[..3]).unwrap();
        assert_ne!(Roster::read(&first), Roster::read(&second));
        let mut shorter = [0u8; 56];
        write(&mut shorter, &sample()).unwrap();
        assert_ne!(Roster::read(&first), Roster::read(&shorter));
        assert_eq!(Roster::read(&shorter).unwrap().capacity(), 5);
    }

    /// The capacity word reads back as the writer laid it, and a page with room for exactly the
    /// count is accepted at both checks.
    #[test]
    fn the_capacity_word_reads_back() {
        let mut page = [0u8; HEADER_BYTES + 4 * ENTRY_BYTES];
        write(&mut page, &sample()).unwrap();
        let roster = Roster::read(&page).unwrap();
        assert_eq!(roster.capacity(), 4);
        assert_eq!(roster.len(), roster.capacity());
        assert_eq!(&page[12..16], &4u32.to_le_bytes());
        assert!(fits(4, 4));
        assert!(!fits(5, 4));
        assert!(fits_count(4, 4));
        assert!(!fits_count(5, 4));
        assert!(fits(u32::MAX, usize::MAX));
    }

    /// `read`, `get` and `write` run at compile time, so a build can lay out and check a page it
    /// embeds.
    #[test]
    fn a_page_is_laid_out_and_checked_at_compile_time() {
        const PAGE: [u8; HEADER_BYTES + 2 * ENTRY_BYTES] = {
            let mut page = [0xA5u8; HEADER_BYTES + 2 * ENTRY_BYTES];
            let devices = [Device::new(Transport::NON_VOLATILE_MEMORY_EXPRESS, 7)];
            assert!(write(&mut page, &devices).is_ok());
            page
        };
        const FIRST: Option<Device> = match Roster::read(&PAGE) {
            Ok(roster) => roster.get(0),
            Err(_) => None,
        };
        assert_eq!(
            FIRST,
            Some(Device::new(Transport::NON_VOLATILE_MEMORY_EXPRESS, 7))
        );
        assert!(
            PAGE[HEADER_BYTES + ENTRY_BYTES..]
                .iter()
                .all(|&byte| byte == 0)
        );
    }

    /// A page of exactly `HEADER_BYTES` is the smallest roster there is: room for the header,
    /// zero devices, and it must read back as that rather than being refused as short. A mutation run
    /// showed `read`'s length guard could rot from `<` to `<=` unnoticed because every test used a
    /// whole 4096-byte page.
    #[test]
    fn a_header_only_page_is_an_empty_roster_not_a_short_one() {
        let mut page = [0u8; HEADER_BYTES];
        write(&mut page, &[]).unwrap();
        let roster = Roster::read(&page).expect("header-only is a valid roster");
        assert_eq!(roster.devices().count(), 0);
        assert_eq!(entry_capacity(HEADER_BYTES), 0);
        // One byte shorter really is short.
        assert_eq!(
            Roster::read(&page[..HEADER_BYTES - 1]).err(),
            Some(ReadError::TooShort)
        );
    }
}

/// Machine-checked proofs, run with `cargo kani`. The bounds are small on purpose: a page of up to
/// three entries exercises every branch of the header checks and the entry indexing.
#[cfg(kani)]
mod verification {
    use super::*;

    /// The page the harnesses build: the header and room for three entries.
    /// A literal, not `HEADER_BYTES + 3 * ENTRY_BYTES`: arithmetic in a constant has no function
    /// name, so the mutation census cannot attribute it to this module. The first harness checks it.
    const PAGE: usize = 40;

    /// Falsification: replayable `falsifications/verification.read_is_total_and_every_counted_entry_is_gettable.patch`
    /// **`Roster::read` is total on any bytes**: for any page of up to `PAGE` bytes, whatever its
    /// contents and length, `read` neither panics nor indexes out of bounds, and when it accepts the
    /// page its `len()` is the count the header names, every one of those entries can be fetched,
    /// `devices()` yields exactly that many, and the entry after the last cannot be fetched.
    #[kani::proof]
    #[kani::unwind(9)]
    fn read_is_total_and_every_counted_entry_is_gettable() {
        assert_eq!(PAGE, HEADER_BYTES + 3 * ENTRY_BYTES);
        let bytes: [u8; PAGE] = kani::any();
        let len: usize = kani::any();
        kani::assume(len <= PAGE);

        if let Ok(roster) = Roster::read(&bytes[..len]) {
            let count = u32::from_le_bytes([bytes[8], bytes[9], bytes[10], bytes[11]]);
            assert_eq!(
                roster.len(),
                count as usize,
                "the roster is the count the header names"
            );
            assert_eq!(roster.devices().len(), roster.len());
            let mut index = 0;
            while index < roster.len() {
                assert!(roster.get(index).is_some(), "a counted entry is missing");
                index += 1;
            }
            assert!(roster.get(roster.len()).is_none());
        }
    }

    /// Falsification: replayable `falsifications/verification.write_then_read_returns_the_same_devices_in_order.patch`
    /// **A written roster reads back as written**: for any list of up to three devices, `write`
    /// into a page that fits, whatever bytes it held before, and then `read` returns the same
    /// devices in the same order, and no more. Every byte past the last entry is zero.
    #[kani::proof]
    #[kani::unwind(41)]
    fn write_then_read_returns_the_same_devices_in_order() {
        let devices: [Device; 3] = [
            Device::new(Transport::new(kani::any()), kani::any()),
            Device::new(Transport::new(kani::any()), kani::any()),
            Device::new(Transport::new(kani::any()), kani::any()),
        ];
        let count: usize = kani::any();
        kani::assume(count <= devices.len());

        let mut page: [u8; PAGE] = kani::any();
        assert_eq!(write(&mut page, &devices[..count]), Ok(()));

        let roster = Roster::read(&page).expect("a written page reads");
        assert_eq!(roster.len(), count);
        let mut index = 0;
        while index < count {
            assert_eq!(roster.get(index), Some(devices[index]));
            index += 1;
        }
        assert!(roster.get(count).is_none());
        let mut at = HEADER_BYTES + count * ENTRY_BYTES;
        while at < PAGE {
            assert_eq!(page[at], 0, "a byte past the last entry is not zero");
            at += 1;
        }
    }

    /// Falsification: replayable `falsifications/verification.write_is_total_on_any_page_length.patch`
    /// **`write` is total on any page length**: for any page of up to `PAGE` bytes and any list of
    /// up to three devices, `write` neither panics nor indexes out of bounds. It succeeds exactly
    /// when the page holds the header and the devices, and a page it accepted reads back with that
    /// many devices.
    #[kani::proof]
    #[kani::unwind(41)]
    fn write_is_total_on_any_page_length() {
        let devices: [Device; 3] = [
            Device::new(Transport::new(kani::any()), kani::any()),
            Device::new(Transport::new(kani::any()), kani::any()),
            Device::new(Transport::new(kani::any()), kani::any()),
        ];
        let count: usize = kani::any();
        kani::assume(count <= devices.len());
        let len: usize = kani::any();
        kani::assume(len <= PAGE);

        let mut page = [0u8; PAGE];
        let fits = len >= HEADER_BYTES && count <= entry_capacity(len);
        let result = write(&mut page[..len], &devices[..count]);
        assert_eq!(result.is_ok(), fits);
        if len < HEADER_BYTES {
            assert_eq!(result, Err(WriteError::PageShorterThanHeader));
        } else if !fits {
            assert_eq!(
                result,
                Err(WriteError::TooManyDevices {
                    count,
                    capacity: entry_capacity(len) as u32,
                })
            );
        }
        if fits {
            let roster = Roster::read(&page[..len]).expect("a written page reads");
            assert_eq!(roster.len(), count);
        }
    }

    /// Falsification: replayable `falsifications/verification.entry_capacity_fits_the_page_for_every_length.patch`
    /// **`entry_capacity` never claims more room than the page has**: for every page length that holds
    /// the header, the header and `entry_capacity(len)` entries fit in `len` bytes, and what is left
    /// over is too short for one entry more. This is the arithmetic both `write` and `read` bound their indexing by, checked at
    /// every length rather than up to `PAGE`.
    #[kani::proof]
    fn entry_capacity_fits_the_page_for_every_length() {
        let len: usize = kani::any();
        kani::assume(len >= HEADER_BYTES);
        let capacity = entry_capacity(len);
        assert!(HEADER_BYTES + capacity * ENTRY_BYTES <= len);
        assert!(len - HEADER_BYTES - capacity * ENTRY_BYTES < ENTRY_BYTES);
    }

    /// Falsification: replayable `falsifications/verification.read_tells_another_version_from_a_foreign_page.patch`
    /// **`read` tells a roster of another version from a page that is no roster**: for any eight
    /// bytes at the start of a page, `read` answers [`ReadError::OtherVersion`] exactly when the
    /// first seven are `blkrosv` and the eighth is a digit other than `1`, carrying that digit, and
    /// [`ReadError::NotARoster`] exactly when the bytes are neither that nor [`MAGIC`].
    #[kani::proof]
    #[kani::unwind(9)]
    fn read_tells_another_version_from_a_foreign_page() {
        let mut page = [0u8; HEADER_BYTES];
        let magic: [u8; 8] = kani::any();
        page[..8].copy_from_slice(&magic);
        let result = Roster::read(&page);
        let roster_name = magic[..7] == MAGIC[..7];
        let other_digit = magic[7].is_ascii_digit() && magic[7] != MAGIC[7];
        assert_eq!(
            result == Err(ReadError::OtherVersion { digit: magic[7] }),
            roster_name && other_digit
        );
        assert_eq!(
            result == Err(ReadError::NotARoster),
            magic != MAGIC && !(roster_name && other_digit)
        );
        assert_eq!(result.is_ok(), magic == MAGIC);
    }

    /// Falsification: replayable `falsifications/verification.read_is_total_on_a_whole_page_with_any_header.patch`
    /// **`read` is total on a whole page, whatever its header says**: on a page of 4096 bytes with
    /// any header bytes, `read` neither panics nor indexes out of bounds, and when it accepts the
    /// page, any counted entry can be fetched, the one after the last cannot, and `devices()`
    /// yields `len()` devices. The entries are zeros, since their contents decide no index.
    #[kani::proof]
    #[kani::unwind(9)]
    fn read_is_total_on_a_whole_page_with_any_header() {
        let mut page = [0u8; 4096];
        let header: [u8; HEADER_BYTES] = kani::any();
        page[..HEADER_BYTES].copy_from_slice(&header);

        if let Ok(roster) = Roster::read(&page) {
            assert!(roster.len() <= entry_capacity(page.len()));
            assert_eq!(roster.devices().len(), roster.len());
            let index: usize = kani::any();
            kani::assume(index < roster.len());
            assert!(roster.get(index).is_some(), "a counted entry is missing");
            assert!(roster.get(roster.len()).is_none());
        }
    }
}
