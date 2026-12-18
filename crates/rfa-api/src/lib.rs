#![forbid(unsafe_code)]
//! Frozen shared contracts for RustyFiles for Android (`rfa-api`).
//!
//! This crate is the platform-neutral boundary shared by `rfa-core`, `rfa-fs`,
//! `rfa-ops`, `rfa-archive`, `rfa-thumb`, `rfa-index`, `rfa-ui`, the Android bridge
//! and the mock backend. It was frozen by WP-0 from `docs/CONTRACTS.md`; deviations
//! are recorded in `docs/wp/WP-0.md`.
//!
//! After freeze, only change requests approved under `docs/AGENT_GUIDANCE.md` §8 may
//! change these types or traits. The crate intentionally has **no external
//! dependencies** and forbids `unsafe`.

mod backend;
mod bridge;
mod cancel;
mod error;
mod io;
mod protocol;
mod types;

pub use backend::{FsBackend, ListingSink, RawEntry};
pub use bridge::{
    Bitmap, BitmapData, JobHost, JobId, MAX_BITMAP_BYTES, MediaBridge, Mode, OwnedFd, Platform,
    SafBridge, Volume, VolumeKind, VolumeProvider,
};
pub use cancel::CancelToken;
pub use error::FsError;
pub use io::{ReadAt, WriteAt};
pub use protocol::{
    Command, CommandReceiver, CommandSender, DEFAULT_COMMAND_CHANNEL_CAPACITY,
    DEFAULT_EVENT_CHANNEL_CAPACITY, EntryId, Event, EventReceiver, EventSender, GenerationId,
    IndexStatus, JobKind, NoticeLevel, SortDir, SortKey, SortSpec, TabId, ViewMode,
    command_channel, event_channel,
};
pub use types::{BackendId, Kind, Location, Meta, SMALL_TEXT_CAPACITY, SmallText, attrs};

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;
    use std::ffi::OsString;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::mpsc::TrySendError;
    use std::sync::{Arc, Mutex};

    #[test]
    fn cancel_token_is_shared_across_clones() {
        let token = CancelToken::new();
        let clone = token.clone();
        assert!(!token.is_cancelled());
        assert!(!clone.is_cancelled());
        clone.cancel();
        assert!(token.is_cancelled());
        assert!(clone.is_cancelled());
        token.cancel();
        assert!(clone.is_cancelled());
    }

    #[test]
    fn location_equality_and_hashing_use_backend_and_os_path() {
        let a = Location::new(BackendId(7), OsString::from("/storage/emulated/0/DCIM"));
        let b = Location {
            backend: BackendId(7),
            path: OsString::from("/storage/emulated/0/DCIM"),
        };
        assert_eq!(a, b);
        let mut map = HashMap::new();
        map.insert(a.clone(), 1);
        assert_eq!(map.get(&b), Some(&1));
        assert_ne!(a, Location::new(BackendId(8), b.path.clone()));
    }

    #[test]
    fn small_text_stores_short_utf8_inline_and_rejects_overflow() {
        assert_eq!(SmallText::new("image/jpeg").unwrap().as_str(), "image/jpeg");
        let exact = "a".repeat(SMALL_TEXT_CAPACITY);
        let text = SmallText::new(&exact).unwrap();
        assert_eq!(text.as_str(), exact);
        assert_eq!(text.len(), SMALL_TEXT_CAPACITY);
        assert!(SmallText::new(&"a".repeat(SMALL_TEXT_CAPACITY + 1)).is_none());
        assert_eq!(SmallText::default().as_str(), "");
        assert_eq!(
            SmallText::new("text/plain").unwrap().to_string(),
            "text/plain"
        );
        let unicode = SmallText::new("text/plain; 😀").unwrap();
        assert_eq!(unicode.as_str(), "text/plain; 😀");
    }

    #[test]
    fn meta_is_copy_and_attribute_bits_are_distinct() {
        let meta = Meta {
            kind: Kind::File,
            size: 42,
            modified_ms: 1_700_000_000_000,
            created_ms: 1_600_000_000_000,
            attributes: attrs::HIDDEN | attrs::READ_ONLY,
            mime: SmallText::new("text/plain"),
        };
        let copy = meta;
        assert_eq!(meta, copy);
        let bits = [
            attrs::HIDDEN,
            attrs::READ_ONLY,
            attrs::SYSTEM,
            attrs::SYMLINK,
            attrs::EXECUTABLE,
            attrs::ARCHIVE,
        ];
        for (i, a) in bits.iter().enumerate() {
            assert_eq!(a.count_ones(), 1);
            for b in &bits[i + 1..] {
                assert_eq!(a & b, 0);
            }
        }
    }

    #[test]
    fn fs_error_maps_io_kinds_and_displays() {
        let not_found: FsError = std::io::Error::new(std::io::ErrorKind::NotFound, "gone").into();
        assert_eq!(not_found, FsError::NotFound);
        let denied: FsError =
            std::io::Error::new(std::io::ErrorKind::PermissionDenied, "no").into();
        assert_eq!(denied, FsError::PermissionDenied);
        let exists: FsError = std::io::Error::new(std::io::ErrorKind::AlreadyExists, "dup").into();
        assert_eq!(exists, FsError::AlreadyExists);
        assert_eq!(FsError::Io(28).to_string(), "I/O error 28");
        let other: FsError = FsError::Other("boom".into());
        assert_eq!(other.to_string(), "boom");
        let _: &dyn std::error::Error = &other;
    }

    #[test]
    fn bitmap_constructors_enforce_dimensions_and_byte_bound() {
        let rgba = Bitmap::new_rgba8(2, 2, vec![255; 16]).unwrap();
        assert_eq!((rgba.width(), rgba.height()), (2, 2));
        assert_eq!(rgba.byte_len(), 16);
        assert!(matches!(rgba.data(), BitmapData::Rgba8(_)));
        assert!(Bitmap::new_rgba8(2, 2, vec![0; 15]).is_none());
        assert!(Bitmap::new_rgba8(0, 2, vec![]).is_none());
        assert!(Bitmap::new_rgba8(10_000, 10_000, vec![]).is_none());

        let encoded = Bitmap::new_encoded(64, 64, vec![1, 2, 3]).unwrap();
        assert_eq!(encoded.byte_len(), 3);
        assert!(matches!(encoded.data(), BitmapData::Encoded(_)));
        assert!(Bitmap::new_encoded(1, 1, vec![]).is_none());
        assert!(Bitmap::new_encoded(1, 1, vec![0; MAX_BITMAP_BYTES + 1]).is_none());
    }

    #[test]
    fn engine_channels_are_bounded() {
        let (tx, rx) = command_channel(1);
        let navigate = Command::Navigate {
            tab: TabId(1),
            location: Location::new(BackendId(0), OsString::from("/")),
            generation: GenerationId(1),
        };
        tx.try_send(navigate.clone()).unwrap();
        match tx.try_send(navigate.clone()) {
            Err(TrySendError::Full(_)) => {}
            other => panic!("expected bounded channel to reject a second command: {other:?}"),
        }
        assert_eq!(rx.try_recv().unwrap(), navigate);
        assert!(rx.try_recv().is_err());

        let (tx, rx) = event_channel(1);
        tx.try_send(Event::Notice {
            level: NoticeLevel::Info,
            message: "hello".into(),
        })
        .unwrap();
        match tx.try_send(Event::IndexStatus(IndexStatus::Idle)) {
            Err(TrySendError::Full(_)) => {}
            other => panic!("expected bounded event channel to be full: {other:?}"),
        }
        assert!(matches!(rx.try_recv().unwrap(), Event::Notice { .. }));
    }

    #[test]
    fn dyn_traits_are_object_safe() {
        fn accepts_sink(_: &mut dyn ListingSink) {}
        fn accepts_backend(_: &dyn FsBackend) {}
        fn accepts_saf(_: &dyn SafBridge) {}
        fn accepts_media(_: &dyn MediaBridge) {}
        fn accepts_host(_: &dyn JobHost) {}
        fn accepts_platform(_: &dyn Platform) {}
        fn accepts_volumes(_: &dyn VolumeProvider) {}
        fn accepts_read(_: Box<dyn ReadAt>) {}
        fn accepts_write(_: Box<dyn WriteAt>) {}
        let _ = (
            accepts_sink,
            accepts_backend,
            accepts_saf,
            accepts_media,
            accepts_host,
            accepts_platform,
            accepts_volumes,
            accepts_read,
            accepts_write,
        );
    }

    struct VecReader {
        data: Vec<u8>,
        cancel_after: Option<CancelToken>,
    }

    impl ReadAt for VecReader {
        fn read_at(&mut self, offset: u64, buf: &mut [u8]) -> Result<usize, FsError> {
            if let Some(token) = &self.cancel_after {
                token.cancel();
            }
            let start = usize::try_from(offset).map_err(|_| FsError::Unsupported)?;
            if start >= self.data.len() {
                return Ok(0);
            }
            let n = buf.len().min(self.data.len() - start);
            buf[..n].copy_from_slice(&self.data[start..start + n]);
            Ok(n)
        }
    }

    struct SharedWriter {
        out: Arc<Mutex<Vec<u8>>>,
        finished: Arc<AtomicBool>,
        fail_flush: bool,
    }

    impl WriteAt for SharedWriter {
        fn write_at(&mut self, offset: u64, buf: &[u8]) -> Result<usize, FsError> {
            let start = usize::try_from(offset).map_err(|_| FsError::Unsupported)?;
            let mut out = self.out.lock().unwrap();
            if out.len() < start + buf.len() {
                out.resize(start + buf.len(), 0);
            }
            out[start..start + buf.len()].copy_from_slice(buf);
            Ok(buf.len())
        }

        fn flush(&mut self) -> Result<(), FsError> {
            if self.fail_flush {
                Err(FsError::Io(5))
            } else {
                Ok(())
            }
        }

        fn finish(self: Box<Self>) -> Result<(), FsError> {
            self.finished.store(true, Ordering::Release);
            Ok(())
        }
    }

    struct CopyBackend {
        source: Vec<u8>,
        written: Arc<Mutex<Vec<u8>>>,
        finished: Arc<AtomicBool>,
        fail_flush: bool,
        cancel_on_read: Option<CancelToken>,
    }

    impl FsBackend for CopyBackend {
        fn list(
            &self,
            _at: &Location,
            _sink: &mut dyn ListingSink,
            _cancel: &CancelToken,
        ) -> Result<(), FsError> {
            Err(FsError::Unsupported)
        }

        fn stat(&self, _at: &Location) -> Result<Meta, FsError> {
            Err(FsError::Unsupported)
        }

        fn open_read(&self, _at: &Location) -> Result<Box<dyn ReadAt>, FsError> {
            Ok(Box::new(VecReader {
                data: self.source.clone(),
                cancel_after: self.cancel_on_read.clone(),
            }))
        }

        fn create(&self, _at: &Location, kind: Kind) -> Result<Box<dyn WriteAt>, FsError> {
            assert_eq!(kind, Kind::File);
            Ok(Box::new(SharedWriter {
                out: Arc::clone(&self.written),
                finished: Arc::clone(&self.finished),
                fail_flush: self.fail_flush,
            }))
        }

        fn rename(&self, _from: &Location, _to: &Location) -> Result<(), FsError> {
            Err(FsError::Unsupported)
        }

        fn remove(&self, _at: &Location) -> Result<(), FsError> {
            Err(FsError::Unsupported)
        }
    }

    #[test]
    fn default_copy_streams_positional_chunks_and_finishes() {
        let data: Vec<u8> = (0..70_000u32).map(|i| (i % 251) as u8).collect();
        let written = Arc::new(Mutex::new(Vec::new()));
        let finished = Arc::new(AtomicBool::new(false));
        let backend = CopyBackend {
            source: data.clone(),
            written: Arc::clone(&written),
            finished: Arc::clone(&finished),
            fail_flush: false,
            cancel_on_read: None,
        };
        let from = Location::new(BackendId(1), "from.bin");
        let to = Location::new(BackendId(1), "to.bin");
        let n = backend.copy(&from, &to, &CancelToken::new()).unwrap();
        assert_eq!(n, data.len() as u64);
        assert_eq!(*written.lock().unwrap(), data);
        assert!(finished.load(Ordering::Acquire));
    }

    #[test]
    fn default_copy_checks_cancellation_before_and_during_copy() {
        let backend = CopyBackend {
            source: vec![1, 2, 3, 4],
            written: Arc::new(Mutex::new(Vec::new())),
            finished: Arc::new(AtomicBool::new(false)),
            fail_flush: false,
            cancel_on_read: None,
        };
        let from = Location::new(BackendId(1), "from.bin");
        let to = Location::new(BackendId(1), "to.bin");
        let cancelled = CancelToken::new();
        cancelled.cancel();
        assert_eq!(
            backend.copy(&from, &to, &cancelled),
            Err(FsError::Cancelled)
        );

        let token = CancelToken::new();
        let backend = CopyBackend {
            source: vec![1, 2, 3, 4],
            written: Arc::new(Mutex::new(Vec::new())),
            finished: Arc::new(AtomicBool::new(false)),
            fail_flush: false,
            cancel_on_read: Some(token.clone()),
        };
        assert_eq!(backend.copy(&from, &to, &token), Err(FsError::Cancelled));
    }

    #[test]
    fn sort_spec_default_sorts_name_ascending_with_dirs_first() {
        let spec = SortSpec::default();
        assert_eq!(spec.key, SortKey::Name);
        assert_eq!(spec.dir, SortDir::Ascending);
        assert!(spec.dirs_first);
    }
}
