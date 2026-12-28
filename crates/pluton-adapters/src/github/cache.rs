//! Caché en memoria de respuestas ya interpretadas, acotada en entradas y en memoria retenida.
//!
//! Cada fallo de caché cuesta una petición, pese lo que pese: al faltar bytes salen primero las respuestas más grandes.
//! Desalojar por antigüedad no sirve, porque cada pasada recorre los repositorios en el mismo orden y, si no caben
//! todas, se echaría siempre justo lo que se va a pedir. Al faltar entradas sí sale lo usado hace más tiempo.

use std::any::Any;
use std::cmp::Reverse;
use std::collections::HashMap;
use std::sync::Arc;

use pluton_application::ports::FetchError;
use pluton_domain::time::Timestamp;
use reqwest::Url;
use reqwest::header::HeaderValue;
use tokio::time::Instant;

/// Huella del token y dirección pedida: cada token ve datos distintos.
pub(super) type Key = (u64, String);

#[derive(Clone)]
pub(super) enum Entry {
    /// Respuesta con `ETag`, para repetirla con `If-None-Match`.
    Stored {
        etag: HeaderValue,
        value: Arc<dyn Any + Send + Sync>,
        next: Option<Url>,
        expires_at: Option<Timestamp>,
        /// Última vez que GitHub la dio o la confirmó; `None` si hay que volver a preguntar.
        checked: Option<Instant>,
    },
    /// Negativa reciente: no se vuelve a preguntar hasta `until`.
    Refused { error: FetchError, until: Instant },
}

pub(super) struct Cache {
    entries: HashMap<Key, Slot>,
    max_entries: usize,
    max_bytes: usize,
    bytes: usize,
    tick: u64,
}

struct Slot {
    entry: Entry,
    bytes: usize,
    used: u64,
}

impl Cache {
    pub(super) fn new(max_entries: usize, max_bytes: usize) -> Self {
        Self {
            entries: HashMap::new(),
            max_entries,
            max_bytes,
            bytes: 0,
            tick: 0,
        }
    }

    pub(super) fn get(&mut self, key: &Key) -> Option<Entry> {
        self.tick += 1;
        let slot = self.entries.get_mut(key)?;
        slot.used = self.tick;
        Some(slot.entry.clone())
    }

    /// GitHub acaba de confirmar la respuesta.
    pub(super) fn confirm(&mut self, key: &Key, now: Instant) {
        if let Some(Slot {
            entry: Entry::Stored { checked, .. },
            ..
        }) = self.entries.get_mut(key)
        {
            *checked = Some(now);
        }
    }

    /// Deja de darse por reciente: la próxima vez se pregunta.
    pub(super) fn expire(&mut self, key: &Key) {
        if let Some(Slot {
            entry: Entry::Stored { checked, .. },
            ..
        }) = self.entries.get_mut(key)
        {
            *checked = None;
        }
    }

    /// `bytes` es lo que la entrada retiene en memoria. Lo que no quepa sin desalojar algo más pequeño no se guarda.
    pub(super) fn insert(&mut self, key: Key, entry: Entry, bytes: usize) {
        self.remove(&key);
        if self.max_entries == 0 {
            return;
        }
        while self.bytes + bytes > self.max_bytes {
            // La más grande y, entre iguales, la usada hace más tiempo.
            match self.victim(|slot| (slot.bytes, Reverse(slot.used))) {
                Some((victim, size)) if size >= bytes => self.remove(&victim),
                _ => return,
            }
        }
        while self.entries.len() >= self.max_entries {
            let Some((oldest, _)) = self.victim(|slot| Reverse(slot.used)) else {
                break;
            };
            self.remove(&oldest);
        }
        self.tick += 1;
        self.bytes += bytes;
        let used = self.tick;
        self.entries.insert(key, Slot { entry, bytes, used });
    }

    /// Entradas y peso guardados.
    #[cfg(test)]
    pub(super) fn usage(&self) -> (usize, usize) {
        (self.entries.len(), self.bytes)
    }

    /// La entrada con la mayor `rank` y su tamaño.
    fn victim<R: Ord>(&self, rank: impl Fn(&Slot) -> R) -> Option<(Key, usize)> {
        self.entries
            .iter()
            .max_by_key(|(_, slot)| rank(slot))
            .map(|(key, slot)| (key.clone(), slot.bytes))
    }

    pub(super) fn remove(&mut self, key: &Key) {
        if let Some(slot) = self.entries.remove(key) {
            self.bytes -= slot.bytes;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{Cache, Entry, Key};
    use pluton_application::ports::FetchError;
    use tokio::time::Instant;

    fn refused() -> Entry {
        Entry::Refused {
            error: FetchError::Unavailable,
            until: Instant::now(),
        }
    }

    fn key(name: &str) -> Key {
        (1, name.to_owned())
    }

    fn holds(cache: &mut Cache, names: &[&str]) -> Vec<bool> {
        names.iter().map(|n| cache.get(&key(n)).is_some()).collect()
    }

    #[test]
    fn without_free_entries_the_least_recently_used_goes() {
        let mut cache = Cache::new(2, 100);
        cache.insert(key("a"), refused(), 1);
        cache.insert(key("b"), refused(), 1);
        assert!(cache.get(&key("a")).is_some());

        cache.insert(key("c"), refused(), 1);

        assert_eq!(holds(&mut cache, &["a", "b", "c"]), [true, false, true]);
    }

    #[test]
    fn without_free_bytes_the_largest_goes() {
        let mut cache = Cache::new(10, 10);
        // La grande es la más reciente: por antigüedad saldría la pequeña.
        cache.insert(key("small"), refused(), 3);
        cache.insert(key("big"), refused(), 6);

        cache.insert(key("medium"), refused(), 4);
        assert_eq!(
            holds(&mut cache, &["big", "small", "medium"]),
            [false, true, true]
        );

        // Más grande que todo lo guardado: no desaloja nada.
        cache.insert(key("huge"), refused(), 8);
        assert_eq!(
            holds(&mut cache, &["small", "medium", "huge"]),
            [true, true, false]
        );

        cache.insert(key("over"), refused(), 11);
        assert!(cache.get(&key("over")).is_none());
    }

    #[test]
    fn a_repeated_pass_keeps_hitting_what_fits() {
        let mut cache = Cache::new(100, 100);
        let mut hits = 0;
        for _ in 0..3 {
            for (name, bytes) in [("a", 30), ("b", 40), ("c", 50), ("d", 30)] {
                if cache.get(&key(name)).is_some() {
                    hits += 1;
                } else {
                    cache.insert(key(name), refused(), bytes);
                }
            }
        }

        assert!(hits >= 4, "{hits}");
    }

    #[test]
    fn an_empty_cache_stores_nothing() {
        let mut cache = Cache::new(0, 10);
        cache.insert(key("a"), refused(), 1);

        assert!(cache.get(&key("a")).is_none());
    }
}
