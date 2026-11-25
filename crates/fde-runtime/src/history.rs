//! Append-only event storage: immutable archived chunks and a bounded tail.
//! Its wire representation is exactly a flat array. The contiguous read cache
//! is diagnostic/read-side storage, excluded from equality and serialization.
use serde::{Deserialize, Deserializer, Serialize, Serializer, ser::SerializeSeq};
use std::sync::{Arc, OnceLock};

const CHUNK: usize = 128;

#[derive(Debug)]
pub(crate) struct History<T: Clone> {
    chunks: Vec<Arc<Vec<T>>>,
    tail: Vec<T>,
    length: usize,
    flat: OnceLock<Vec<T>>,
}

impl<T: Clone> Default for History<T> {
    fn default() -> Self {
        Self {
            chunks: vec![],
            tail: vec![],
            length: 0,
            flat: OnceLock::new(),
        }
    }
}

impl<T: Clone> Clone for History<T> {
    fn clone(&self) -> Self {
        Self {
            chunks: self.chunks.clone(),
            tail: self.tail.clone(),
            length: self.length,
            flat: OnceLock::new(),
        }
    }
}

impl<T: Clone + PartialEq> PartialEq for History<T> {
    fn eq(&self, other: &Self) -> bool {
        self.length == other.length && self.iter().eq(other.iter())
    }
}
impl<T: Clone + Eq> Eq for History<T> {}

impl<T: Clone> History<T> {
    pub(crate) fn len(&self) -> usize {
        self.length
    }
    pub(crate) fn iter(&self) -> impl DoubleEndedIterator<Item = &T> {
        self.chunks
            .iter()
            .flat_map(|chunk| chunk.iter())
            .chain(self.tail.iter())
    }
    pub(crate) fn as_slice(&self) -> &[T] {
        self.flat.get_or_init(|| {
            crate::cost::record_history_copy(self.length);
            self.iter().cloned().collect()
        })
    }
    pub(crate) fn get(&self, index: usize) -> Option<&T> {
        if index >= self.length {
            return None;
        }
        let archived = self.chunks.len().checked_mul(CHUNK)?;
        if index < archived {
            self.chunks.get(index / CHUNK)?.get(index % CHUNK)
        } else {
            self.tail.get(index - archived)
        }
    }
    pub(crate) fn suffix(&self, start: usize) -> Option<Vec<T>> {
        if start > self.length {
            return None;
        }
        (start..self.length)
            .map(|index| self.get(index).cloned())
            .collect()
    }
    /// Remove and return the first `count` values (all of them when fewer).
    pub(crate) fn drain_front(&mut self, count: usize) -> Vec<T> {
        let mut front: Vec<T> = self.iter().cloned().collect();
        let rest = front.split_off(count.min(front.len()));
        *self = Self::from(rest);
        front
    }
    pub(crate) fn push(&mut self, value: T) -> Result<(), ()> {
        let next = self.length.checked_add(1).ok_or(())?;
        self.flat.take();
        self.tail.push(value);
        if self.tail.len() == CHUNK {
            self.chunks.push(Arc::new(std::mem::take(&mut self.tail)));
        }
        self.length = next;
        Ok(())
    }
}

impl<T: Clone> From<Vec<T>> for History<T> {
    fn from(values: Vec<T>) -> Self {
        let mut history = Self {
            length: values.len(),
            ..Self::default()
        };
        for value in values {
            history.tail.push(value);
            if history.tail.len() == CHUNK {
                history
                    .chunks
                    .push(Arc::new(std::mem::take(&mut history.tail)));
            }
        }
        history
    }
}

impl<T: Clone + Serialize> Serialize for History<T> {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let mut sequence = serializer.serialize_seq(Some(self.length))?;
        for value in self.iter() {
            sequence.serialize_element(value)?;
        }
        sequence.end()
    }
}
impl<'de, T: Clone + Deserialize<'de>> Deserialize<'de> for History<T> {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        Vec::<T>::deserialize(deserializer).map(Self::from)
    }
}

#[cfg(test)]
mod tests {
    use super::History;
    use std::sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
    };

    struct Counted {
        value: usize,
        clones: Arc<AtomicUsize>,
    }
    impl Clone for Counted {
        fn clone(&self) -> Self {
            self.clones.fetch_add(1, Ordering::Relaxed);
            Self {
                value: self.value,
                clones: self.clones.clone(),
            }
        }
    }

    #[test]
    fn cloning_and_appending_share_archived_events_even_after_a_slice_read() {
        let counter = Arc::new(AtomicUsize::new(0));
        let history = History::from(
            (0..1_000)
                .map(|value| Counted {
                    value,
                    clones: counter.clone(),
                })
                .collect::<Vec<_>>(),
        );
        assert_eq!(history.as_slice().len(), 1_000);
        counter.store(0, Ordering::Relaxed);
        let mut fork = history.clone();
        fork.push(Counted {
            value: 1_000,
            clones: counter.clone(),
        })
        .unwrap();
        assert!(
            counter.load(Ordering::Relaxed) < 128,
            "archived history was cloned"
        );
        assert_eq!(history.len(), 1_000);
        assert_eq!(fork.len(), 1_001);
        assert_eq!(history.get(999).unwrap().value, 999);
        assert!(history.get(1_000).is_none());
        assert_eq!(fork.get(1_000).unwrap().value, 1_000);
    }

    #[test]
    fn segmented_wire_and_equality_are_identical_to_a_flat_event_array() {
        let values: Vec<u32> = (0..513).collect();
        let history = History::from(values.clone());
        assert_eq!(
            serde_json::to_string(&history).unwrap(),
            serde_json::to_string(&values).unwrap()
        );
        let decoded: History<u32> =
            serde_json::from_str(&serde_json::to_string(&history).unwrap()).unwrap();
        assert_eq!(decoded, history);
        assert_eq!(history.suffix(510), Some(vec![510, 511, 512]));
        assert_eq!(history.suffix(513), Some(vec![]));
        assert_eq!(history.suffix(514), None);
    }
}
