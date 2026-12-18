use crate::{CancelToken, FsError, Kind, ListingSink, Meta};

/// A mounted storage volume reported by Android.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Volume {
    pub id: String,
    pub label: String,
    pub kind: VolumeKind,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum VolumeKind {
    Internal,
    SdCard,
    Usb,
    Other,
}

/// Owns a raw file descriptor returned by the Android bridge.
///
/// Closing a descriptor requires `unsafe`, which is only allowed in `rfa-fs` and
/// `rfa-android`; therefore this type intentionally has no `Drop` implementation.
/// The receiving crate must close it (or transfer it into a close-on-drop wrapper
/// there) on every path.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(transparent)]
pub struct OwnedFd(pub i32);

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Mode {
    Read,
    WriteTruncate,
    WriteAppend,
    ReadWrite,
}

/// Upper bound for one [`Bitmap`]'s payload bytes (16 MiB). Constructors reject
/// anything larger so caches stay bounded; consumers may impose lower limits.
pub const MAX_BITMAP_BYTES: usize = 16 * 1024 * 1024;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum BitmapData {
    /// Tightly packed RGBA8 pixels (`width * height * 4` bytes).
    Rgba8(Vec<u8>),
    /// Encoded image bytes (e.g. PNG/JPEG/WebP); dimensions are of the decoded
    /// image when known, otherwise 1x1 placeholder dimensions are used.
    Encoded(Vec<u8>),
}

/// Decoded thumbnail/preview bitmap with bounded payload size.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Bitmap {
    width: u32,
    height: u32,
    data: BitmapData,
}

impl Bitmap {
    /// Builds an RGBA8 bitmap. Returns `None` for zero dimensions, a length that
    /// does not equal `width * height * 4`, or a payload over [`MAX_BITMAP_BYTES`].
    pub fn new_rgba8(width: u32, height: u32, pixels: Vec<u8>) -> Option<Self> {
        if width == 0 || height == 0 || pixels.len() > MAX_BITMAP_BYTES {
            return None;
        }
        let expected = (width as usize)
            .checked_mul(height as usize)?
            .checked_mul(4)?;
        if pixels.len() != expected {
            return None;
        }
        Some(Self {
            width,
            height,
            data: BitmapData::Rgba8(pixels),
        })
    }

    /// Builds an encoded-bitmap handle. Returns `None` for zero dimensions, empty
    /// bytes, or a payload over [`MAX_BITMAP_BYTES`].
    pub fn new_encoded(width: u32, height: u32, bytes: Vec<u8>) -> Option<Self> {
        if width == 0 || height == 0 || bytes.is_empty() || bytes.len() > MAX_BITMAP_BYTES {
            return None;
        }
        Some(Self {
            width,
            height,
            data: BitmapData::Encoded(bytes),
        })
    }

    pub const fn width(&self) -> u32 {
        self.width
    }

    pub const fn height(&self) -> u32 {
        self.height
    }

    pub fn data(&self) -> &BitmapData {
        &self.data
    }

    pub fn into_data(self) -> BitmapData {
        self.data
    }

    pub fn byte_len(&self) -> usize {
        match &self.data {
            BitmapData::Rgba8(bytes) | BitmapData::Encoded(bytes) => bytes.len(),
        }
    }
}

/// Stable job identifier shared between the engine, protocol events and `JobHost`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct JobId(pub u64);

pub trait VolumeProvider: Send + Sync {
    fn volumes(&self) -> Vec<Volume>;
}

/// SAF bridge implemented in Kotlin over JNI by WP-8 and faked on host tests.
///
/// `tree`, `document` and `uri` are opaque SAF identifiers/URI strings. The
/// bridge must not touch the UI thread; `list_children` emits batches
/// progressively and honours `cancel` between batches.
pub trait SafBridge: Send + Sync {
    fn list_children(
        &self,
        tree: &str,
        document: &str,
        sink: &mut dyn ListingSink,
        cancel: &CancelToken,
    ) -> Result<(), FsError>;

    fn stat(&self, tree: &str, document: &str) -> Result<Meta, FsError>;

    fn open_fd(&self, uri: &str, mode: Mode) -> Result<OwnedFd, FsError>;

    /// Creates a file or directory under `parent`; returns the new document URI.
    fn create(&self, tree: &str, parent: &str, name: &str, kind: Kind) -> Result<String, FsError>;

    /// Renames/moves a document within its tree; returns the resulting document URI.
    fn rename(&self, tree: &str, document: &str, new_name: &str) -> Result<String, FsError>;

    /// Hard-deletes a document (trash is handled by `rfa-ops`).
    fn remove(&self, tree: &str, document: &str) -> Result<(), FsError>;
}

pub trait MediaBridge: Send + Sync {
    fn thumbnail(&self, uri: &str, max_px: u32) -> Option<Bitmap>;
}

/// Android notification/foreground-service callbacks for long-running jobs.
pub trait JobHost: Send + Sync {
    fn job_started(&self, id: JobId, title: &str);
    fn job_progress(&self, id: JobId, done: u64, total: u64);
    fn job_finished(&self, id: JobId);
}

/// Host platform capabilities.
///
/// Implementations of [`on_low_memory`](Self::on_low_memory) must retain **every**
/// registered callback (multiple caches register independently) and invoke all of
/// them when Android signals a low-memory condition.
pub trait Platform: Send + Sync {
    fn on_low_memory(&self, f: Box<dyn Fn() + Send + Sync>);
    fn multicast_lock(&self, held: bool);
}
