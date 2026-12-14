//! Which meshes must be uploaded or freed, kept apart from the GL calls so it
//! can be tested. `H` is whatever handle the renderer keeps per mesh.

use crate::scene::MeshId;
use std::collections::HashMap;

/// What to do this frame.
#[derive(Debug, PartialEq)]
pub struct SyncPlan<H> {
    /// Ids to upload (new, or a different version), sorted. After uploading,
    /// call [`MeshCache::insert`] for each.
    pub upload: Vec<(MeshId, u64)>,
    /// Handles no longer wanted (id gone, or replaced by a new version).
    /// They are already out of the cache; free them.
    pub free: Vec<H>,
}

/// Uploaded meshes by id, each with its version.
#[derive(Debug)]
pub struct MeshCache<H> {
    entries: HashMap<MeshId, (u64, H)>,
}

impl<H> Default for MeshCache<H> {
    fn default() -> Self {
        MeshCache { entries: HashMap::new() }
    }
}

impl<H> MeshCache<H> {
    /// Compares the cache with the meshes this frame refers to. When an id
    /// appears more than once, the first version wins.
    pub fn plan(&mut self, wanted: &[(MeshId, u64)]) -> SyncPlan<H> {
        let mut want: HashMap<MeshId, u64> = HashMap::with_capacity(wanted.len());
        for &(id, v) in wanted {
            want.entry(id).or_insert(v);
        }
        let mut stale: Vec<MeshId> = self
            .entries
            .iter()
            .filter(|(id, (v, _))| want.get(id) != Some(v))
            .map(|(id, _)| *id)
            .collect();
        stale.sort_unstable();
        let free = stale.into_iter().filter_map(|id| self.entries.remove(&id).map(|(_, h)| h)).collect();
        let mut upload: Vec<(MeshId, u64)> = want.into_iter().filter(|(id, _)| !self.entries.contains_key(id)).collect();
        upload.sort_unstable();
        SyncPlan { upload, free }
    }

    /// Records an uploaded mesh. Returns the handle it replaced, if any.
    pub fn insert(&mut self, id: MeshId, version: u64, handle: H) -> Option<H> {
        self.entries.insert(id, (version, handle)).map(|(_, h)| h)
    }

    pub fn get(&self, id: MeshId) -> Option<&H> {
        self.entries.get(&id).map(|(_, h)| h)
    }

    pub fn version(&self, id: MeshId) -> Option<u64> {
        self.entries.get(&id).map(|(v, _)| *v)
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// Takes every handle out (for shutting down).
    pub fn drain(&mut self) -> Vec<H> {
        self.entries.drain().map(|(_, (_, h))| h).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Plays the renderer: "uploads" by inserting a handle named after the id and version.
    fn frame(cache: &mut MeshCache<String>, wanted: &[(MeshId, u64)]) -> (Vec<(MeshId, u64)>, Vec<String>) {
        let plan = cache.plan(wanted);
        for &(id, v) in &plan.upload {
            assert!(cache.insert(id, v, format!("{id}v{v}")).is_none());
        }
        (plan.upload, plan.free)
    }

    #[test]
    fn upload_once_then_reuse() {
        let mut c = MeshCache::default();
        let (up, free) = frame(&mut c, &[(2, 1), (1, 1)]);
        assert_eq!(up, vec![(1, 1), (2, 1)]);
        assert!(free.is_empty());
        let (up, free) = frame(&mut c, &[(1, 1), (2, 1)]);
        assert!(up.is_empty() && free.is_empty());
        assert_eq!(c.len(), 2);
        assert_eq!(c.get(1).map(String::as_str), Some("1v1"));
    }

    #[test]
    fn new_version_replaces_and_frees_the_old() {
        let mut c = MeshCache::default();
        frame(&mut c, &[(1, 1), (2, 1)]);
        let (up, free) = frame(&mut c, &[(1, 2), (2, 1)]);
        assert_eq!(up, vec![(1, 2)]);
        assert_eq!(free, vec!["1v1".to_owned()]);
        assert_eq!(c.version(1), Some(2));
    }

    #[test]
    fn unreferenced_meshes_are_freed() {
        let mut c = MeshCache::default();
        frame(&mut c, &[(1, 1), (2, 1), (3, 1)]);
        let (up, free) = frame(&mut c, &[(2, 1)]);
        assert!(up.is_empty());
        assert_eq!(free, vec!["1v1".to_owned(), "3v1".to_owned()]);
        let (_, free) = frame(&mut c, &[]);
        assert_eq!(free, vec!["2v1".to_owned()]);
        assert!(c.is_empty());
    }

    #[test]
    fn duplicates_keep_the_first_version() {
        let mut c = MeshCache::default();
        let (up, _) = frame(&mut c, &[(5, 3), (5, 4), (5, 3)]);
        assert_eq!(up, vec![(5, 3)]);
        let (up, free) = frame(&mut c, &[(5, 3), (5, 9)]);
        assert!(up.is_empty() && free.is_empty());
    }

    #[test]
    fn drain_returns_everything() {
        let mut c = MeshCache::default();
        frame(&mut c, &[(1, 1), (2, 1)]);
        let mut all = c.drain();
        all.sort();
        assert_eq!(all, vec!["1v1".to_owned(), "2v1".to_owned()]);
        assert!(c.is_empty());
        // After a drain everything is uploaded again.
        let (up, _) = frame(&mut c, &[(1, 1)]);
        assert_eq!(up, vec![(1, 1)]);
    }
}
