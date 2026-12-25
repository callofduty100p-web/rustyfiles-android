//! The main name index data structure.

use std::collections::HashMap;
use std::collections::hash_map::Entry;
use std::sync::Arc;

use crate::persist::{IndexHeader, IndexPersistence, PersistError};
use crate::types::{IndexFlags, NameId, NodeId, ROOT_NODE_ID};

/// The in-memory name index.
///
/// Struct-of-arrays layout:
/// - `nodes`: parallel arrays (parent, name_id, flags) — one per file/folder (~9 bytes/entry)
/// - `names`: deduplicated UTF-8 name table (each distinct name stored once)
/// - `name_to_id`: HashMap for fast name-to-ID lookup during builds/updates
#[derive(Clone, Debug, Default)]
pub struct NameIndex {
    /// Parent node ID for each node.
    pub parents: Vec<NodeId>,
    /// Name ID for each node.
    pub name_ids: Vec<NameId>,
    /// Flags for each node.
    pub flags: Vec<IndexFlags>,
    /// Deduplicated name table: index = NameId.0, value = name string.
    pub names: Vec<Arc<str>>,
    /// Reverse lookup: name string -> NameId (only used during builds/updates).
    pub name_to_id: HashMap<Arc<str>, NameId>,
    /// Number of valid (non-removed) entries.
    pub valid_count: u32,
}

impl NameIndex {
    /// Creates a new empty index with just the root node.
    pub fn new() -> Self {
        let mut idx = Self {
            parents: Vec::new(),
            name_ids: Vec::new(),
            flags: Vec::new(),
            names: Vec::new(),
            name_to_id: HashMap::new(),
            valid_count: 0,
        };
        // Root node at index 0
        idx.parents.push(ROOT_NODE_ID);
        idx.name_ids.push(NameId(u32::MAX)); // root has no name
        idx.flags.push(IndexFlags::IS_DIR);
        idx.names.push(Arc::from(""));
        idx.valid_count = 1; // root counts as valid
        idx
    }

    /// Returns the total number of nodes (including removed).
    pub fn len(&self) -> usize {
        self.parents.len()
    }

    /// Returns the number of valid (non-removed) entries.
    pub fn valid_len(&self) -> u32 {
        self.valid_count
    }

    /// Returns true if the index is empty (only root).
    pub fn is_empty(&self) -> bool {
        self.valid_count <= 1
    }

    /// Gets the parent of a node.
    pub fn parent(&self, node: NodeId) -> Option<NodeId> {
        self.parents.get(node.0 as usize).copied()
    }

    /// Gets the name ID of a node.
    pub fn name_id(&self, node: NodeId) -> Option<NameId> {
        self.name_ids.get(node.0 as usize).copied()
    }

    /// Gets the flags of a node.
    pub fn flags(&self, node: NodeId) -> Option<IndexFlags> {
        self.flags.get(node.0 as usize).copied()
    }

    /// Gets the name string for a name ID.
    pub fn name(&self, name_id: NameId) -> Option<&str> {
        self.names.get(name_id.0 as usize).map(|s| s.as_ref())
    }

    /// Gets the full path of a node by walking up to root.
    pub fn path(&self, node: NodeId) -> Option<String> {
        if node == ROOT_NODE_ID {
            return Some(String::new());
        }
        let mut parts = Vec::new();
        let mut current = node;
        while current != ROOT_NODE_ID {
            let name_id = self.name_ids.get(current.0 as usize)?;
            if name_id.0 == u32::MAX {
                return None;
            }
            parts.push(self.names.get(name_id.0 as usize)?.as_ref());
            current = *self.parents.get(current.0 as usize)?;
        }
        parts.reverse();
        Some(parts.join("/"))
    }

    /// Iterates over all valid (non-removed) node IDs.
    pub fn valid_nodes(&self) -> impl Iterator<Item = NodeId> + '_ {
        (0..self.parents.len() as u32)
            .map(NodeId)
            .filter(move |&n| !self.flags[n.0 as usize].is_removed())
    }

    /// Iterates over all node IDs (including removed).
    pub fn all_nodes(&self) -> impl Iterator<Item = NodeId> + '_ {
        (0..self.parents.len() as u32).map(NodeId)
    }

    /// Finds a child node by name under a parent.
    pub fn find_child(&self, parent: NodeId, name: &str) -> Option<NodeId> {
        let name_id = self.name_to_id.get(name)?;
        // Linear scan for now; could be optimized with child index
        for (i, (&pid, &nid)) in self.parents.iter().zip(self.name_ids.iter()).enumerate() {
            if pid == parent && nid == *name_id && !self.flags[i].is_removed() {
                return Some(NodeId(i as u32));
            }
        }
        None
    }

    /// Returns the number of distinct names in the table.
    pub fn name_count(&self) -> usize {
        self.names.len()
    }

    /// Returns the approximate heap size of the index in bytes.
    pub fn approx_heap_bytes(&self) -> usize {
        let nodes = self.parents.len();
        let names_bytes: usize = self.names.iter().map(|s| s.len()).sum();
        // parents: 4 bytes each, name_ids: 4 bytes each, flags: 1 byte each
        // names: string data + Arc overhead (2 pointers = 16 bytes on 64-bit)
        // name_to_id: only during build, not counted in persistent size
        nodes * 9 + names_bytes + self.names.len() * 16
    }

    // --- Mutation methods (used by builder/crawler) ---

    /// Adds a new name to the deduplicated table, returns its NameId.
    pub(super) fn intern_name(&mut self, name: &str) -> NameId {
        let arc: Arc<str> = Arc::from(name);
        match self.name_to_id.entry(arc.clone()) {
            Entry::Occupied(e) => *e.get(),
            Entry::Vacant(e) => {
                let id = NameId(self.names.len() as u32);
                self.names.push(arc.clone());
                e.insert(id);
                id
            }
        }
    }

    /// Adds a new node, returns its NodeId.
    pub(super) fn add_node(
        &mut self,
        parent: NodeId,
        name_id: NameId,
        flags: IndexFlags,
    ) -> NodeId {
        let id = NodeId(self.parents.len() as u32);
        self.parents.push(parent);
        self.name_ids.push(name_id);
        self.flags.push(flags);
        if !flags.is_removed() {
            self.valid_count += 1;
        }
        id
    }

    /// Marks a node as removed.
    pub(super) fn remove_node(&mut self, node: NodeId) -> bool {
        if let Some(flags) = self.flags.get_mut(node.0 as usize)
            && !flags.is_removed()
        {
            flags.set_removed(true);
            self.valid_count = self.valid_count.saturating_sub(1);
            true
        } else {
            false
        }
    }

    /// Updates flags for a node.
    pub(super) fn update_flags(&mut self, node: NodeId, flags: IndexFlags) -> bool {
        if let Some(f) = self.flags.get_mut(node.0 as usize) {
            *f = flags;
            true
        } else {
            false
        }
    }

    /// Sets the parent of a node (for moves).
    #[allow(dead_code)]
    pub(super) fn set_parent(&mut self, node: NodeId, parent: NodeId) -> bool {
        if let Some(p) = self.parents.get_mut(node.0 as usize) {
            *p = parent;
            true
        } else {
            false
        }
    }

    /// Compacts the index by removing tombstones and rebuilding the name table.
    /// Returns the number of nodes removed.
    pub fn compact(&mut self) -> u32 {
        if self.valid_count as usize == self.parents.len() {
            return 0;
        }

        let old_len = self.parents.len();
        let mut new_parents = Vec::with_capacity(self.valid_count as usize);
        let mut new_name_ids = Vec::with_capacity(self.valid_count as usize);
        let mut new_flags = Vec::with_capacity(self.valid_count as usize);
        let mut old_to_new = vec![u32::MAX; old_len];
        let mut new_names = Vec::with_capacity(self.names.len());
        let mut new_name_to_id = HashMap::new();

        // Root node always stays at index 0
        new_parents.push(self.parents[0]);
        new_name_ids.push(self.name_ids[0]);
        new_flags.push(self.flags[0]);
        old_to_new[0] = 0;
        new_names.push(self.names[0].clone());
        new_name_to_id.insert(self.names[0].clone(), NameId(0));

        for (old_idx, (&parent, &name_id, &flags)) in self
            .parents
            .iter()
            .zip(self.name_ids.iter())
            .zip(self.flags.iter())
            .map(|((p, n), f)| (p, n, f))
            .enumerate()
            .skip(1)
        {
            if flags.is_removed() {
                continue;
            }
            let new_idx = new_parents.len() as u32;
            old_to_new[old_idx] = new_idx;

            // Remap parent
            let new_parent = NodeId(old_to_new[parent.0 as usize]);
            new_parents.push(new_parent);

            // Remap name
            let name_str = &self.names[name_id.0 as usize];
            let new_name_id = match new_name_to_id.entry(name_str.clone()) {
                Entry::Occupied(e) => *e.get(),
                Entry::Vacant(e) => {
                    let id = NameId(new_names.len() as u32);
                    new_names.push(name_str.clone());
                    e.insert(id);
                    id
                }
            };
            new_name_ids.push(new_name_id);
            new_flags.push(flags);
        }

        self.parents = new_parents;
        self.name_ids = new_name_ids;
        self.flags = new_flags;
        self.names = new_names;
        self.name_to_id = new_name_to_id;

        (old_len - self.parents.len()) as u32
    }

    /// Saves the index to disk using the persistence format.
    pub fn save(&self, path: &std::path::Path) -> Result<(), PersistError> {
        IndexPersistence::save(self, path)
    }

    /// Loads an index from disk.
    pub fn load(path: &std::path::Path) -> Result<Self, PersistError> {
        IndexPersistence::load(path)
    }
}

/// A read-only, owned name index loaded from disk (safe, no mmap).
#[derive(Debug, Clone)]
pub struct OwnedNameIndex {
    header: IndexHeader,
    parents: Vec<NodeId>,
    name_ids: Vec<NameId>,
    flags: Vec<IndexFlags>,
    name_offsets: Vec<u32>,
    name_strings: Arc<str>,
}

impl OwnedNameIndex {
    /// Loads an index from disk into owned memory.
    pub fn load(path: &std::path::Path) -> Result<Self, PersistError> {
        use std::fs::File;
        use std::io::Read;

        let mut file = File::open(path)?;
        let mut data = Vec::new();
        file.read_to_end(&mut data)?;

        let header = IndexHeader::from_bytes(&data)?;
        header.validate(&data)?;

        let sections = header.sections();
        let nodes_section = sections[0];
        let names_section = sections[1];

        // Parse nodes - owned copies
        let entry_count = header.entry_count as usize;
        let mut parents = Vec::with_capacity(entry_count);
        let mut name_ids = Vec::with_capacity(entry_count);
        let mut flags = Vec::with_capacity(entry_count);

        for i in 0..entry_count {
            let base = nodes_section.offset + i * 9;
            let parent = u32::from_le_bytes(data[base..base + 4].try_into().unwrap());
            let name_id = u32::from_le_bytes(data[base + 4..base + 8].try_into().unwrap());
            let flag = data[base + 8];
            parents.push(NodeId(parent));
            name_ids.push(NameId(name_id));
            flags.push(IndexFlags(flag));
        }

        // Parse names - owned copies
        let names_ptr = names_section.offset;
        let name_count =
            u32::from_le_bytes(data[names_ptr..names_ptr + 4].try_into().unwrap()) as usize;
        let offsets_ptr = names_ptr + 4;
        let mut name_offsets = Vec::with_capacity(name_count);
        for i in 0..name_count {
            let off = u32::from_le_bytes(
                data[offsets_ptr + i * 4..offsets_ptr + i * 4 + 4]
                    .try_into()
                    .unwrap(),
            );
            name_offsets.push(off);
        }
        let strings_start = offsets_ptr + name_count * 4;
        let strings_end = strings_start + header.names_bytes as usize;
        let strings = &data[strings_start..strings_end];
        let name_strings: Arc<str> = Arc::from(std::str::from_utf8(strings)?);

        Ok(Self {
            header,
            parents,
            name_ids,
            flags,
            name_offsets,
            name_strings,
        })
    }

    pub fn len(&self) -> usize {
        self.header.entry_count as usize
    }

    pub fn is_empty(&self) -> bool {
        self.header.entry_count == 0
    }

    pub fn valid_len(&self) -> u32 {
        self.header.valid_count
    }

    pub fn parent(&self, node: NodeId) -> Option<NodeId> {
        if node.0 >= self.header.entry_count {
            return None;
        }
        Some(self.parents[node.0 as usize])
    }

    pub fn name_id(&self, node: NodeId) -> Option<NameId> {
        if node.0 >= self.header.entry_count {
            return None;
        }
        Some(self.name_ids[node.0 as usize])
    }

    pub fn flags(&self, node: NodeId) -> Option<IndexFlags> {
        if node.0 >= self.header.entry_count {
            return None;
        }
        Some(self.flags[node.0 as usize])
    }

    pub fn name(&self, name_id: NameId) -> Option<&str> {
        if name_id.0 >= self.name_offsets.len() as u32 {
            return None;
        }
        let start = self.name_offsets[name_id.0 as usize] as usize;
        let end = if ((name_id.0 + 1) as usize) < self.name_offsets.len() {
            self.name_offsets[name_id.0 as usize + 1] as usize
        } else {
            self.name_strings.len()
        };
        Some(&self.name_strings[start..end])
    }

    pub fn path(&self, node: NodeId) -> Option<String> {
        if node == ROOT_NODE_ID {
            return Some(String::new());
        }
        let mut parts = Vec::new();
        let mut current = node;
        while current != ROOT_NODE_ID {
            let name_id = self.name_id(current)?;
            if name_id.0 == u32::MAX {
                return None;
            }
            parts.push(self.name(name_id)?);
            current = self.parent(current)?;
        }
        parts.reverse();
        Some(parts.join("/"))
    }

    pub fn valid_nodes(&self) -> impl Iterator<Item = NodeId> + '_ {
        (0..self.header.entry_count)
            .map(NodeId)
            .filter(move |&n| !self.flags(n).map(|f| f.is_removed()).unwrap_or(true))
    }

    pub fn all_nodes(&self) -> impl Iterator<Item = NodeId> + '_ {
        (0..self.header.entry_count).map(NodeId)
    }

    pub fn approx_heap_bytes(&self) -> usize {
        self.parents.capacity() * 4
            + self.name_ids.capacity() * 4
            + self.flags.capacity()
            + self.name_offsets.capacity() * 4
            + self.name_strings.len()
            + 24
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::types::IndexFlags;

    #[test]
    fn new_index_has_root() {
        let idx = NameIndex::new();
        assert_eq!(idx.len(), 1);
        assert_eq!(idx.valid_len(), 1);
        assert_eq!(idx.parent(ROOT_NODE_ID), Some(ROOT_NODE_ID));
        assert!(idx.flags(ROOT_NODE_ID).unwrap().is_dir());
    }

    #[test]
    fn add_and_find_nodes() {
        let mut idx = NameIndex::new();
        let foo_id = idx.intern_name("foo");
        let bar_id = idx.intern_name("bar");
        let foo_node = idx.add_node(ROOT_NODE_ID, foo_id, IndexFlags::IS_DIR);
        let bar_node = idx.add_node(foo_node, bar_id, IndexFlags::default());

        assert_eq!(idx.len(), 3);
        assert_eq!(idx.valid_len(), 3);
        assert_eq!(idx.name(foo_id), Some("foo"));
        assert_eq!(idx.name(bar_id), Some("bar"));
        assert_eq!(idx.parent(foo_node), Some(ROOT_NODE_ID));
        assert_eq!(idx.parent(bar_node), Some(foo_node));
        assert_eq!(idx.find_child(ROOT_NODE_ID, "foo"), Some(foo_node));
        assert_eq!(idx.find_child(foo_node, "bar"), Some(bar_node));
    }

    #[test]
    fn deduplicates_names() {
        let mut idx = NameIndex::new();
        let id1 = idx.intern_name("foo");
        let id2 = idx.intern_name("foo");
        let id3 = idx.intern_name("bar");
        assert_eq!(id1, id2);
        assert_ne!(id1, id3);
        assert_eq!(idx.name_count(), 3); // "" (root) + "foo" + "bar"
    }

    #[test]
    fn remove_and_compact() {
        let mut idx = NameIndex::new();
        let foo_id = idx.intern_name("foo");
        let foo_node = idx.add_node(ROOT_NODE_ID, foo_id, IndexFlags::IS_DIR);
        assert_eq!(idx.valid_len(), 2);

        idx.remove_node(foo_node);
        assert_eq!(idx.valid_len(), 1);
        assert_eq!(idx.len(), 2); // tombstone still there

        let removed = idx.compact();
        assert_eq!(removed, 1);
        assert_eq!(idx.len(), 1);
        assert_eq!(idx.valid_len(), 1);
    }

    #[test]
    fn path_reconstruction() {
        let mut idx = NameIndex::new();
        let a_id = idx.intern_name("a");
        let b_id = idx.intern_name("b");
        let c_id = idx.intern_name("c");
        let a = idx.add_node(ROOT_NODE_ID, a_id, IndexFlags::IS_DIR);
        let b = idx.add_node(a, b_id, IndexFlags::IS_DIR);
        let c = idx.add_node(b, c_id, IndexFlags::default());

        assert_eq!(idx.path(ROOT_NODE_ID), Some("".to_string()));
        assert_eq!(idx.path(a), Some("a".to_string()));
        assert_eq!(idx.path(b), Some("a/b".to_string()));
        assert_eq!(idx.path(c), Some("a/b/c".to_string()));
    }

    #[test]
    fn approx_heap_bytes_reasonable() {
        let mut idx = NameIndex::new();
        for i in 0..1000 {
            let name = format!("file{i}");
            let name_id = idx.intern_name(&name);
            idx.add_node(ROOT_NODE_ID, name_id, IndexFlags::default());
        }
        let bytes = idx.approx_heap_bytes();
        // ~9 bytes per node + name data
        assert!(bytes > 9000);
        assert!(bytes < 50000); // well under budget
    }
}
