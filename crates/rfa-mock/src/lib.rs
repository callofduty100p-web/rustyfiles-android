#![forbid(unsafe_code)]
//! Mock backend, synthetic folders and host-test bridge fakes for RustyFiles for Android.
//!
//! [`MockFs`] implements [`rfa_api::FsBackend`] with virtual folders `/1k`, `/10k`,
//! `/100k` and `/1m` under a root `/`. Entry names and metadata are generated on
//! demand in bounded scratch buffers: no 100k-entry vector is built just to list
//! or construct the backend. [`fakes`] provides host-test implementations of the
//! Android bridge traits (`VolumeProvider`, `SafBridge`, `MediaBridge`, `JobHost`,
//! `Platform`).

mod backend;
pub mod fakes;
mod synthetic;

pub use backend::{
    DEFAULT_BATCH_SIZE, FOLDER_1K, FOLDER_1M, FOLDER_10K, FOLDER_100K, MOCK_BACKEND_ID, MockFs,
    STANDARD_FOLDERS,
};
pub use fakes::{
    FakeJobHost, FakeMediaBridge, FakePlatform, FakeSafBridge, FakeVolumeProvider, JobHostEvent,
    SafCall,
};

#[cfg(test)]
mod tests {
    use super::*;
    use rfa_api::{
        BackendId, CancelToken, FsBackend, FsError, Kind, ListingSink, Location, Meta, RawEntry,
        SafBridge,
    };
    use std::collections::HashSet;
    use std::sync::mpsc;
    use std::time::Duration;

    #[derive(Default)]
    struct CountingSink {
        entries: usize,
        metas: usize,
        batches: usize,
        max_batch: usize,
        expected_meta: u32,
        batch_base: u32,
        batch_kinds: Vec<Kind>,
        mismatches: usize,
        has_non_ascii: bool,
        has_long: bool,
        has_hidden: bool,
        saw_dir: bool,
        saw_file: bool,
        cancel_on_first: Option<CancelToken>,
        signal_first_batch: Option<mpsc::Sender<()>>,
        names: Option<HashSet<String>>,
        duplicate_names: usize,
    }

    impl CountingSink {
        fn new() -> Self {
            Self::default()
        }

        fn cancel_on_first(mut self, token: CancelToken) -> Self {
            self.cancel_on_first = Some(token);
            self
        }

        fn signal_first_batch(mut self, tx: mpsc::Sender<()>) -> Self {
            self.signal_first_batch = Some(tx);
            self
        }

        fn capture_names(mut self) -> Self {
            self.names = Some(HashSet::new());
            self
        }
    }

    impl ListingSink for CountingSink {
        fn batch(&mut self, raw: &[RawEntry<'_>]) {
            self.batches += 1;
            self.batch_base = self.expected_meta;
            self.batch_kinds.clear();
            self.max_batch = self.max_batch.max(raw.len());
            self.entries += raw.len();
            for entry in raw {
                let name = entry.name.to_str().unwrap_or("");
                if !name.is_ascii() {
                    self.has_non_ascii = true;
                }
                if name.len() > 120 {
                    self.has_long = true;
                }
                if name.starts_with('.') {
                    self.has_hidden = true;
                }
                match entry.kind {
                    Kind::Dir => self.saw_dir = true,
                    Kind::File => self.saw_file = true,
                    _ => {}
                }
                if let Some(names) = &mut self.names
                    && !names.insert(name.to_owned())
                {
                    self.duplicate_names += 1;
                }
                self.batch_kinds.push(entry.kind);
            }
            if self.batches == 1 {
                if let Some(tx) = &self.signal_first_batch {
                    let _ = tx.send(());
                }
                if let Some(token) = &self.cancel_on_first {
                    token.cancel();
                }
            }
        }

        fn metadata(&mut self, index: u32, meta: &Meta) {
            if index != self.expected_meta {
                self.mismatches += 1;
            }
            let pos = index.wrapping_sub(self.batch_base) as usize;
            if self.batch_kinds.get(pos).copied() != Some(meta.kind) {
                self.mismatches += 1;
            }
            self.expected_meta = self.expected_meta.saturating_add(1);
            self.metas += 1;
        }
    }

    #[derive(Default)]
    struct RecordSink {
        names: Vec<String>,
        metas: Vec<Option<Meta>>,
    }

    impl ListingSink for RecordSink {
        fn batch(&mut self, raw: &[RawEntry<'_>]) {
            for entry in raw {
                self.names.push(entry.name.to_string_lossy().into_owned());
                self.metas.push(None);
            }
        }

        fn metadata(&mut self, index: u32, meta: &Meta) {
            let index = index as usize;
            if self.metas.len() <= index {
                self.metas.resize(index + 1, None);
            }
            self.metas[index] = Some(*meta);
        }
    }

    #[test]
    fn lists_standard_root_folders() {
        let fs = MockFs::new();
        let mut sink = RecordSink::default();
        fs.list(&fs.root(), &mut sink, &CancelToken::new()).unwrap();
        let names: Vec<&str> = sink.names.iter().map(String::as_str).collect();
        assert_eq!(names, ["1k", "10k", "100k", "1m"]);
        let metas: Vec<Meta> = sink.metas.iter().map(|m| m.unwrap()).collect();
        assert!(metas.iter().all(|m| m.kind == Kind::Dir));
        for (name, _) in STANDARD_FOLDERS {
            let location = MockFs::standard_folder_location(name).unwrap();
            assert_eq!(fs.stat(&location).unwrap().kind, Kind::Dir);
            assert_eq!(
                fs.folder(name),
                Location::new(MOCK_BACKEND_ID, format!("/{name}"))
            );
        }
        assert!(MockFs::standard_folder_location("nope").is_none());
    }

    #[test]
    fn lists_1k_and_10k_entries() {
        for (folder, expected) in [(FOLDER_1K, 1_000usize), (FOLDER_10K, 10_000usize)] {
            let fs = MockFs::new();
            let mut sink = CountingSink::new();
            fs.list(&fs.folder(folder), &mut sink, &CancelToken::new())
                .unwrap();
            assert_eq!(sink.entries, expected, "{folder}");
            assert_eq!(sink.metas, expected, "{folder}");
            assert_eq!(sink.mismatches, 0, "{folder}");
            assert!(sink.max_batch <= DEFAULT_BATCH_SIZE);
        }
    }

    #[test]
    fn lists_100k_entries_with_consistent_metadata() {
        let fs = MockFs::new();
        let mut sink = CountingSink::new();
        fs.list(&fs.folder(FOLDER_100K), &mut sink, &CancelToken::new())
            .unwrap();
        assert_eq!(sink.entries, 100_000);
        assert_eq!(sink.metas, 100_000);
        assert_eq!(sink.mismatches, 0);
        assert_eq!(sink.batches, 100_000usize.div_ceil(DEFAULT_BATCH_SIZE));
        assert_eq!(sink.max_batch, DEFAULT_BATCH_SIZE);
        assert!(sink.saw_dir && sink.saw_file);
        assert!(sink.has_non_ascii && sink.has_long && sink.has_hidden);
    }

    #[test]
    #[ignore = "1M smoke; run with cargo test -p rfa-mock -- --ignored"]
    fn lists_1m_entries_smoke() {
        let fs = MockFs::new().with_batch_size(4096);
        let mut sink = CountingSink::new();
        fs.list(&fs.folder(FOLDER_1M), &mut sink, &CancelToken::new())
            .unwrap();
        assert_eq!(sink.entries, 1_000_000);
        assert_eq!(sink.metas, 1_000_000);
        assert_eq!(sink.mismatches, 0);
    }

    #[test]
    fn cancellation_on_first_batch_stops_100k_listing() {
        let fs = MockFs::new().with_batch_size(256);
        let token = CancelToken::new();
        let mut sink = CountingSink::new().cancel_on_first(token.clone());
        let result = fs.list(&fs.folder(FOLDER_100K), &mut sink, &token);
        assert_eq!(result, Err(FsError::Cancelled));
        assert_eq!(sink.batches, 1);
        assert_eq!(sink.entries, 256);
        assert_eq!(sink.metas, 256);
        assert_eq!(sink.mismatches, 0);
        assert!(sink.entries < 100_000);
    }

    #[test]
    fn pre_cancelled_token_emits_nothing() {
        let fs = MockFs::new();
        let token = CancelToken::new();
        token.cancel();
        let mut sink = CountingSink::new();
        let result = fs.list(&fs.folder(FOLDER_100K), &mut sink, &token);
        assert_eq!(result, Err(FsError::Cancelled));
        assert_eq!(sink.batches, 0);
        assert_eq!(sink.entries, 0);
        assert_eq!(sink.metas, 0);
    }

    #[test]
    fn cancellation_from_another_thread_with_batch_delay() {
        let fs = MockFs::new()
            .with_batch_size(100)
            .with_batch_delay(Duration::from_millis(1));
        let token = CancelToken::new();
        let (tx, rx) = mpsc::channel();
        let thread_token = token.clone();
        let thread_fs = fs.clone();
        let handle = std::thread::spawn(move || {
            let mut sink = CountingSink::new().signal_first_batch(tx);
            let result = thread_fs.list(&thread_fs.folder(FOLDER_100K), &mut sink, &thread_token);
            (result, sink)
        });
        rx.recv_timeout(Duration::from_secs(5))
            .expect("first batch signal timed out");
        token.cancel();
        let (result, sink) = handle.join().expect("listing thread panicked");
        assert_eq!(result, Err(FsError::Cancelled));
        assert!(sink.batches >= 1);
        assert!(sink.batches < 100);
        assert_eq!(sink.entries, sink.batches * 100);
        assert_eq!(sink.metas, sink.entries);
        assert_eq!(sink.mismatches, 0);
    }

    #[test]
    fn names_are_realistic_unique_and_bounded() {
        let fs = MockFs::new();
        let mut sink = CountingSink::new().capture_names();
        fs.list(&fs.folder(FOLDER_10K), &mut sink, &CancelToken::new())
            .unwrap();
        let names = sink.names.as_ref().unwrap();
        assert_eq!(names.len(), 10_000);
        assert_eq!(sink.duplicate_names, 0);
        assert!(sink.saw_dir && sink.saw_file);
        assert!(sink.has_non_ascii && sink.has_long && sink.has_hidden);
        for name in names {
            assert!(!name.is_empty());
            assert!(name.len() <= 255, "name too long: {} bytes", name.len());
            assert!(!name.contains('/'));
            assert!(!name.contains('\\'));
            assert!(!name.contains('\0'));
        }
    }

    #[test]
    fn stat_listing_metadata_and_reads_agree() {
        let fs = MockFs::new();
        let folder = fs.folder(FOLDER_1K);
        let mut sink = RecordSink::default();
        fs.list(&folder, &mut sink, &CancelToken::new()).unwrap();
        assert_eq!(sink.names.len(), 1_000);
        let mut sample_file: Option<(String, Meta)> = None;
        for (name, meta) in sink.names.iter().zip(&sink.metas) {
            let meta = meta.unwrap();
            let location = Location::new(MOCK_BACKEND_ID, format!("/{FOLDER_1K}/{name}"));
            assert_eq!(fs.stat(&location).unwrap(), meta, "{name}");
            if meta.kind == Kind::File && meta.size > 0 && sample_file.is_none() {
                sample_file = Some((name.clone(), meta));
            }
        }
        let (name, meta) = sample_file.expect("expected at least one non-empty file");
        let location = Location::new(MOCK_BACKEND_ID, format!("/{FOLDER_1K}/{name}"));
        let mut reader = fs.open_read(&location).unwrap();
        let mut first = [0u8; 64];
        let n = reader.read_at(0, &mut first).unwrap();
        assert_eq!(n, 64);
        let mut second = [0u8; 64];
        assert_eq!(reader.read_at(0, &mut second).unwrap(), 64);
        assert_eq!(first, second);
        let expected_pattern = crate::synthetic::pattern_for_name(&name);
        assert_eq!(&first[..], &expected_pattern);
        let mut last = [0u8; 1];
        assert_eq!(reader.read_at(meta.size - 1, &mut last).unwrap(), 1);
        assert_eq!(reader.read_at(meta.size, &mut last).unwrap(), 0);
        assert_eq!(reader.read_at(meta.size + 1000, &mut last).unwrap(), 0);

        let dir_location = Location::new(MOCK_BACKEND_ID, format!("/{FOLDER_1K}/Documents 000000"));
        let dir_meta = fs.stat(&dir_location).unwrap();
        assert_eq!(dir_meta.kind, Kind::Dir);
        assert_eq!(
            fs.open_read(&dir_location).err(),
            Some(FsError::IsADirectory)
        );
        assert_eq!(
            fs.list(
                &dir_location,
                &mut RecordSink::default(),
                &CancelToken::new()
            ),
            Err(FsError::NotADirectory)
        );
        assert_eq!(
            fs.stat(&Location::new(MOCK_BACKEND_ID, "/unknown")),
            Err(FsError::NotFound)
        );
        assert_eq!(
            fs.stat(&Location::new(BackendId(1), "/1k")),
            Err(FsError::NotFound)
        );
        assert_eq!(
            fs.list(
                &Location::new(MOCK_BACKEND_ID, "/unknown"),
                &mut RecordSink::default(),
                &CancelToken::new()
            ),
            Err(FsError::NotFound)
        );
    }

    #[test]
    fn write_operations_and_default_copy_are_unsupported() {
        let fs = MockFs::new();
        let file = Location::new(MOCK_BACKEND_ID, format!("/{FOLDER_1K}/anything.txt"));
        let other = Location::new(MOCK_BACKEND_ID, format!("/{FOLDER_1K}/other.txt"));
        assert_eq!(
            fs.create(&file, Kind::File).err(),
            Some(FsError::Unsupported)
        );
        assert_eq!(fs.rename(&file, &other), Err(FsError::Unsupported));
        assert_eq!(fs.remove(&file), Err(FsError::Unsupported));
        assert_eq!(
            fs.copy(&file, &other, &CancelToken::new()),
            Err(FsError::Unsupported)
        );
    }

    #[test]
    fn saf_fake_lists_100k_and_honours_cancellation() {
        let saf = FakeSafBridge::standard();
        let mut sink = CountingSink::new();
        saf.list_children("tree-1", "100k", &mut sink, &CancelToken::new())
            .unwrap();
        assert_eq!(sink.entries, 100_000);
        assert_eq!(sink.metas, 100_000);
        assert_eq!(sink.mismatches, 0);
        assert!(sink.saw_dir && sink.saw_file);

        let saf = FakeSafBridge::standard().with_batch_size(256);
        let token = CancelToken::new();
        let mut sink = CountingSink::new().cancel_on_first(token.clone());
        let result = saf.list_children("tree-1", "100k", &mut sink, &token);
        assert_eq!(result, Err(FsError::Cancelled));
        assert_eq!(sink.batches, 1);
        assert_eq!(sink.entries, 256);
        assert_eq!(
            saf.list_children(
                "tree-1",
                "missing",
                &mut CountingSink::new(),
                &CancelToken::new()
            ),
            Err(FsError::NotFound)
        );
        let calls = saf.calls();
        assert!(matches!(
            calls.last(),
            Some(SafCall::ListChildren { document, .. }) if document == "missing"
        ));
    }
}
