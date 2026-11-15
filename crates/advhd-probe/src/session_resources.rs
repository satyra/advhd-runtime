//! Immutable assets retained only for one running scene session.
//! Active scene references are separate from these bounded cache allocations.
use std::{
    collections::{BTreeMap, VecDeque},
    fs::File,
    io::{Read, Seek, SeekFrom},
    path::{Path, PathBuf},
    rc::Rc,
};

const DECODED_BUDGET: usize = 128 * 1024 * 1024;
const SOURCE_BUDGET: usize = 64 * 1024 * 1024;

struct ByteLru<K, V: ?Sized> {
    entries: VecDeque<(K, Rc<V>, usize)>,
    bytes: usize,
    budget: usize,
}
impl<K: PartialEq, V: ?Sized> ByteLru<K, V> {
    fn new(budget: usize) -> Self {
        Self {
            entries: VecDeque::new(),
            bytes: 0,
            budget,
        }
    }
    fn get(&mut self, key: &K) -> Option<Rc<V>> {
        let index = self.entries.iter().position(|entry| &entry.0 == key)?;
        let entry = self.entries.remove(index).unwrap();
        let value = entry.1.clone();
        self.entries.push_back(entry);
        Some(value)
    }
    fn insert(&mut self, key: K, value: Rc<V>, bytes: usize) {
        if bytes > self.budget {
            return;
        }
        while self.bytes + bytes > self.budget {
            self.bytes -= self.entries.pop_front().unwrap().2;
        }
        self.bytes += bytes;
        self.entries.push_back((key, value, bytes));
    }
}

#[derive(PartialEq, Eq, PartialOrd, Ord)]
struct ResourceKey(PathBuf, String);
impl ResourceKey {
    fn new(archive: &Path, name: &str) -> Self {
        Self(archive.to_owned(), name.to_ascii_lowercase())
    }
}
#[derive(PartialEq, Eq)]
enum ImageKey {
    Png(ResourceKey),
    Character(ResourceKey, Vec<i16>),
    CharacterPart(ResourceKey, i16, [usize; 3]),
}
struct Entry {
    offset: u64,
    size: usize,
}
struct Archive {
    file: File,
    entries: BTreeMap<String, Vec<Entry>>,
}

#[derive(Debug, Default, Clone, Copy)]
pub(crate) struct ResourceStats {
    pub index_reads: u64,
    pub payload_reads: u64,
    pub png_decodes: u64,
    pub character_composites: u64,
    pub character_part_decodes: u64,
    pub character_part_hits: u64,
    pub character_us: u64,
    pub character_part_decode_us: u64,
    pub png_decode_us: u64,
    pub image_hits: u64,
    pub source_hits: u64,
    pub audio_hits: u64,
    pub decoded_bytes: usize,
    pub source_bytes: usize,
}

#[derive(Clone, Copy)]
pub(crate) struct AudioMetadata {
    pub offset: u64,
    pub length: u64,
    pub channels: u8,
}

pub(crate) struct SessionResources {
    archives: BTreeMap<PathBuf, Archive>,
    audio: BTreeMap<ResourceKey, AudioMetadata>,
    images: ByteLru<ImageKey, advhd_image::DecodedImage>,
    sources: ByteLru<ResourceKey, [u8]>,
    stats: ResourceStats,
    enabled: bool,
    diagnostics: bool,
}
struct CharacterParts<'a> {
    images: &'a mut ByteLru<ImageKey, advhd_image::DecodedImage>,
    stats: &'a mut ResourceStats,
    path: &'a Path,
    name: &'a str,
    pending: Option<std::time::Instant>,
}
impl CharacterParts<'_> {
    fn key(&self, index: i16, limits: advhd_image::PngDecodeLimits) -> ImageKey {
        ImageKey::CharacterPart(
            ResourceKey::new(self.path, self.name),
            index,
            [
                limits.max_input_bytes,
                limits.max_output_bytes,
                limits.max_decoder_bytes,
            ],
        )
    }
}
impl advhd_image::CharacterPartCache for CharacterParts<'_> {
    fn lookup(
        &mut self,
        index: i16,
        limits: advhd_image::PngDecodeLimits,
    ) -> Option<Rc<advhd_image::DecodedImage>> {
        let image = self.images.get(&self.key(index, limits));
        if image.is_some() {
            self.stats.character_part_hits += 1;
        } else {
            self.pending = Some(std::time::Instant::now());
        }
        image
    }
    fn store(
        &mut self,
        index: i16,
        limits: advhd_image::PngDecodeLimits,
        image: Rc<advhd_image::DecodedImage>,
    ) {
        self.stats.character_part_decodes += 1;
        self.stats.character_part_decode_us +=
            self.pending.take().unwrap().elapsed().as_micros() as u64;
        let bytes = image.rgba().len();
        self.images.insert(self.key(index, limits), image, bytes);
    }
}

impl Default for SessionResources {
    fn default() -> Self {
        Self::with_budgets(DECODED_BUDGET, SOURCE_BUDGET)
    }
}
impl SessionResources {
    fn with_budgets(decoded: usize, sources: usize) -> Self {
        Self {
            archives: BTreeMap::new(),
            audio: BTreeMap::new(),
            images: ByteLru::new(decoded),
            sources: ByteLru::new(sources),
            stats: ResourceStats::default(),
            enabled: true,
            diagnostics: false,
        }
    }
    pub fn new(enabled: bool, diagnostics: bool) -> Self {
        let mut resources = if enabled {
            Self::default()
        } else {
            Self::with_budgets(0, 0)
        };
        resources.enabled = enabled;
        resources.diagnostics = diagnostics;
        resources
    }
    fn archive(&mut self, path: &Path) -> Result<&mut Archive, String> {
        if !self.enabled {
            self.archives.clear();
        }
        if !self.archives.contains_key(path) {
            let mut file = File::open(path).map_err(|error| error.to_string())?;
            let (prefix, length) =
                crate::read_index_prefix(&mut file).map_err(|error| error.to_string())?;
            let index = advhd_archive::WillV2Index::parse(&prefix, length)
                .map_err(|error| error.to_string())?;
            let mut entries: BTreeMap<String, Vec<Entry>> = BTreeMap::new();
            for entry in index.entries() {
                entries
                    .entry(entry.name().to_ascii_lowercase())
                    .or_default()
                    .push(Entry {
                        offset: entry.payload_offset() as u64,
                        size: entry.payload_size(),
                    });
            }
            self.archives
                .insert(path.to_owned(), Archive { file, entries });
            self.stats.index_reads += 1;
        }
        Ok(self.archives.get_mut(path).unwrap())
    }
    fn payload(&mut self, path: &Path, name: &str) -> Result<Vec<u8>, String> {
        self.payload_with_offset(path, name).map(|(bytes, _)| bytes)
    }
    fn payload_with_offset(&mut self, path: &Path, name: &str) -> Result<(Vec<u8>, u64), String> {
        let archive = self.archive(path)?;
        let entries = archive
            .entries
            .get(&name.to_ascii_lowercase())
            .ok_or("expected one resource entry")?;
        let [entry] = entries.as_slice() else {
            return Err("expected one resource entry".into());
        };
        if entry.size > 64 * 1024 * 1024 {
            return Err("test resource payload limit exceeded".into());
        }
        archive
            .file
            .seek(SeekFrom::Start(entry.offset))
            .map_err(|error| error.to_string())?;
        let mut payload = vec![0; entry.size];
        archive
            .file
            .read_exact(&mut payload)
            .map_err(|error| error.to_string())?;
        let offset = entry.offset;
        self.stats.payload_reads += 1;
        Ok((payload, offset))
    }
    pub fn audio(
        &mut self,
        path: &Path,
        name: &str,
        decode_pcm: bool,
    ) -> Result<(Option<Vec<u8>>, AudioMetadata), String> {
        let key = ResourceKey::new(path, name);
        if !decode_pcm {
            if let Some(metadata) = self.audio.get(&key) {
                self.stats.audio_hits += 1;
                return Ok((None, *metadata));
            }
        }
        let (bytes, offset) = self.payload_with_offset(path, name)?;
        let metadata = AudioMetadata {
            offset,
            length: bytes.len() as u64,
            channels: advhd_audio::vorbis_channels(&bytes).map_err(|error| format!("{error:?}"))?,
        };
        if self.enabled && !decode_pcm {
            self.audio.insert(key, metadata);
        }
        Ok((decode_pcm.then_some(bytes), metadata))
    }
    pub fn has_resource(&mut self, path: &Path, name: &str) -> Result<bool, String> {
        Ok(self
            .archive(path)?
            .entries
            .contains_key(&name.to_ascii_lowercase()))
    }
    pub fn png(
        &mut self,
        path: &Path,
        name: &str,
    ) -> Result<Rc<advhd_image::DecodedImage>, String> {
        let key = ImageKey::Png(ResourceKey::new(path, name));
        if let Some(image) = self.image(&key) {
            return Ok(image);
        }
        let bytes = self.payload(path, name)?;
        self.decode_png(key, &bytes)
    }
    pub fn png_lazy(
        &mut self,
        path: &Path,
        name: &str,
        payload: impl FnOnce() -> Result<Vec<u8>, String>,
    ) -> Result<Rc<advhd_image::DecodedImage>, String> {
        let key = ImageKey::Png(ResourceKey::new(path, name));
        if let Some(image) = self.image(&key) {
            return Ok(image);
        }
        let bytes = payload()?;
        self.decode_png(key, &bytes)
    }
    fn image(&mut self, key: &ImageKey) -> Option<Rc<advhd_image::DecodedImage>> {
        let image = self.images.get(key)?;
        self.stats.image_hits += 1;
        Some(image)
    }
    fn decode_png(
        &mut self,
        key: ImageKey,
        bytes: &[u8],
    ) -> Result<Rc<advhd_image::DecodedImage>, String> {
        let started = std::time::Instant::now();
        let image = Rc::new(crate::decode_sample_png(bytes)?);
        self.stats.png_decode_us += started.elapsed().as_micros() as u64;
        self.stats.png_decodes += 1;
        self.images.insert(key, image.clone(), image.rgba().len());
        Ok(image)
    }
    pub fn pna_source(&mut self, path: &Path, name: &str) -> Result<Rc<[u8]>, String> {
        let key = ResourceKey::new(path, name);
        if let Some(source) = self.sources.get(&key) {
            self.stats.source_hits += 1;
            return Ok(source);
        }
        let source: Rc<[u8]> = self.payload(path, name)?.into();
        advhd_image::Pna::parse(&source).map_err(|error| error.to_string())?;
        self.sources.insert(key, source.clone(), source.len());
        Ok(source)
    }
    pub fn character(
        &mut self,
        path: &Path,
        name: &str,
        source: &[u8],
        indices: &[i16],
    ) -> Result<Rc<advhd_image::DecodedImage>, String> {
        let key = ImageKey::Character(ResourceKey::new(path, name), indices.to_vec());
        if let Some(image) = self.image(&key) {
            return Ok(image);
        }
        let started = std::time::Instant::now();
        let pna = advhd_image::Pna::parse(source).map_err(|error| error.to_string())?;
        let mut parts = CharacterParts {
            images: &mut self.images,
            stats: &mut self.stats,
            path,
            name,
            pending: None,
        };
        let image = Rc::new(
            pna.composite_character_with_cache(indices, Default::default(), &mut parts)
                .map_err(|error| format!("{error:?}"))?,
        );
        self.stats.character_us += started.elapsed().as_micros() as u64;
        self.stats.character_composites += 1;
        self.images.insert(key, image.clone(), image.rgba().len());
        Ok(image)
    }
    pub fn stats(&self) -> ResourceStats {
        ResourceStats {
            decoded_bytes: self.images.bytes,
            source_bytes: self.sources.bytes,
            ..self.stats
        }
    }
}

impl Drop for SessionResources {
    fn drop(&mut self) {
        if self.diagnostics {
            let stats = self.stats();
            eprintln!("SESSION_RESOURCES enabled={} index_reads={} payload_reads={} png_decodes={} character_composites={} character_part_decodes={} character_part_hits={} character_us={} character_part_decode_us={} png_decode_us={} image_hits={} source_hits={} audio_hits={} decoded_bytes={} source_bytes={} decoded_budget={} source_budget={}", self.enabled, stats.index_reads, stats.payload_reads, stats.png_decodes, stats.character_composites, stats.character_part_decodes, stats.character_part_hits, stats.character_us, stats.character_part_decode_us, stats.png_decode_us, stats.image_hits, stats.source_hits, stats.audio_hits, stats.decoded_bytes, stats.source_bytes, self.images.budget, self.sources.budget);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicU64, Ordering};
    static NEXT: AtomicU64 = AtomicU64::new(0);
    const PNG: &[u8] = &[
        137, 80, 78, 71, 13, 10, 26, 10, 0, 0, 0, 13, 73, 72, 68, 82, 0, 0, 0, 2, 0, 0, 0, 1, 8, 6,
        0, 0, 0, 244, 34, 127, 138, 0, 0, 0, 17, 73, 68, 65, 84, 120, 156, 99, 96, 96, 248, 255,
        255, 255, 127, 6, 6, 0, 17, 247, 3, 253, 191, 193, 40, 184, 0, 0, 0, 0, 73, 69, 78, 68,
        174, 66, 96, 130,
    ];
    #[test]
    fn lazy_png_reads_only_on_cache_miss_and_propagates_payload_errors() {
        let mut resources = SessionResources::new(true, false);
        let path = Path::new("default.arc");
        let first = resources
            .png_lazy(path, "same.png", || Ok(PNG.to_vec()))
            .unwrap();
        let second = resources
            .png_lazy(path, "SAME.PNG", || {
                panic!("cached image must not reread payload")
            })
            .unwrap();
        assert!(Rc::ptr_eq(&first, &second));
        assert_eq!(resources.stats().png_decodes, 1);
        assert_eq!(resources.stats().image_hits, 1);
        let error = resources
            .png_lazy(path, "missing.png", || Err("read failed".into()))
            .unwrap_err();
        assert_eq!(error, "read failed");
        let mut uncached = SessionResources::new(false, false);
        uncached
            .png_lazy(path, "same.png", || Ok(PNG.to_vec()))
            .unwrap();
        assert_eq!(
            uncached
                .png_lazy(path, "same.png", || Err("not cached".into()))
                .unwrap_err(),
            "not cached"
        );
    }
    fn archive(items: &[(&str, &[u8])]) -> PathBuf {
        let path = std::env::temp_dir().join(format!(
            "advhd-session-assets-{}-{}.arc",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        let mut index = Vec::new();
        let mut payload: Vec<u8> = Vec::new();
        for (name, bytes) in items {
            index.extend((bytes.len() as u32).to_le_bytes());
            index.extend((payload.len() as u32).to_le_bytes());
            for unit in name.encode_utf16().chain([0]) {
                index.extend(unit.to_le_bytes());
            }
            payload.extend(*bytes);
        }
        let mut bytes = (items.len() as u32).to_le_bytes().to_vec();
        bytes.extend((index.len() as u32).to_le_bytes());
        bytes.extend(index);
        bytes.extend(payload);
        std::fs::write(&path, bytes).unwrap();
        path
    }
    fn pna() -> Vec<u8> {
        let mut bytes = vec![0; 60];
        bytes[..4].copy_from_slice(b"PNAP");
        bytes[8..12].copy_from_slice(&2u32.to_le_bytes());
        bytes[12..16].copy_from_slice(&1u32.to_le_bytes());
        bytes[16..20].copy_from_slice(&1u32.to_le_bytes());
        bytes[36..40].copy_from_slice(&2u32.to_le_bytes());
        bytes[40..44].copy_from_slice(&1u32.to_le_bytes());
        bytes[48..56].copy_from_slice(&1.0f64.to_le_bytes());
        bytes[56..60].copy_from_slice(&(PNG.len() as u32).to_le_bytes());
        bytes.extend(PNG);
        bytes
    }
    #[test]
    fn png_reuse_avoids_index_and_decode_and_lru_keeps_active_references_valid() {
        let path = archive(&[("a.png", PNG), ("b.png", PNG)]);
        let mut cache = SessionResources::with_budgets(8, 0);
        let first = cache.png(&path, "A.PNG").unwrap();
        assert!(Rc::ptr_eq(&first, &cache.png(&path, "a.png").unwrap()));
        assert!(cache.has_resource(&path, "B.PNG").unwrap());
        let expected = first.rgba().to_vec();
        cache.png(&path, "b.png").unwrap();
        assert_eq!(cache.stats().decoded_bytes, 8);
        let reloaded = cache.png(&path, "a.png").unwrap();
        assert!(!Rc::ptr_eq(&first, &reloaded));
        assert_eq!(first.rgba(), expected);
        assert_eq!(reloaded.rgba(), expected);
        assert_eq!(
            (
                cache.stats().index_reads,
                cache.stats().payload_reads,
                cache.stats().png_decodes,
                cache.stats().image_hits
            ),
            (1, 3, 3, 1)
        );
        drop(cache);
        std::fs::remove_file(path).unwrap();
    }
    #[test]
    fn character_sources_and_composites_are_bounded_and_failed_draws_are_not_cached() {
        let source = pna();
        let path = archive(&[("actor.pna", &source)]);
        let mut cache = SessionResources::with_budgets(8, source.len());
        let loaded = cache.pna_source(&path, "actor.pna").unwrap();
        assert!(Rc::ptr_eq(
            &loaded,
            &cache.pna_source(&path, "ACTOR.PNA").unwrap()
        ));
        let first = cache.character(&path, "actor.pna", &loaded, &[0]).unwrap();
        assert!(Rc::ptr_eq(
            &first,
            &cache.character(&path, "actor.pna", &loaded, &[0]).unwrap()
        ));
        assert_eq!(
            first.rgba(),
            advhd_image::Pna::parse(&source)
                .unwrap()
                .composite_character(&[0], Default::default())
                .unwrap()
                .rgba()
        );
        for _ in 0..2 {
            assert!(cache.character(&path, "actor.pna", &loaded, &[1]).is_err());
        }
        let stats = cache.stats();
        assert_eq!(
            (
                stats.index_reads,
                stats.payload_reads,
                stats.character_composites,
                stats.image_hits,
                stats.source_hits
            ),
            (1, 1, 1, 1, 1)
        );
        assert!(stats.decoded_bytes <= 8 && stats.source_bytes <= source.len());
        let mut small = SessionResources::with_budgets(1, 1);
        small.pna_source(&path, "actor.pna").unwrap();
        small.character(&path, "actor.pna", &loaded, &[0]).unwrap();
        assert_eq!(
            (small.stats().decoded_bytes, small.stats().source_bytes),
            (0, 0)
        );
        drop(cache);
        drop(small);
        std::fs::remove_file(path).unwrap();
    }
    #[test]
    fn character_part_cache_reuses_decoder_and_preserves_limits_errors_and_composition() {
        let source = pna();
        let path = Path::new("actor.arc");
        let parsed = advhd_image::Pna::parse(&source).unwrap();
        let mut cache = SessionResources::with_budgets(24, 0);
        let first = cache.character(path, "actor.pna", &source, &[0]).unwrap();
        // Raw selections have distinct composite keys, while the native sorted,
        // deduplicated part selection is exactly the same in both draws.
        let second = cache
            .character(path, "actor.pna", &source, &[0, 0])
            .unwrap();
        assert_eq!(first.rgba(), second.rgba());
        assert_eq!(
            second.rgba(),
            parsed
                .composite_character(&[0, 0], Default::default())
                .unwrap()
                .rgba()
        );
        assert_eq!(
            (
                cache.stats().character_part_decodes,
                cache.stats().character_part_hits
            ),
            (1, 1)
        );
        assert!(cache.stats().decoded_bytes <= 24);
        let strict = advhd_image::PngDecodeLimits {
            max_input_bytes: PNG.len() - 1,
            ..Default::default()
        };
        let expected = parsed.composite_character(&[0], strict).unwrap_err();
        let mut parts = CharacterParts {
            images: &mut cache.images,
            stats: &mut cache.stats,
            path,
            name: "actor.pna",
            pending: None,
        };
        let actual = parsed
            .composite_character_with_cache(&[0], strict, &mut parts)
            .unwrap_err();
        assert_eq!(format!("{actual:?}"), format!("{expected:?}"));
        let mut bad = source.clone();
        let last = bad.len() - 1;
        bad[last] ^= 1;
        let mut failed = SessionResources::with_budgets(24, 0);
        for _ in 0..2 {
            assert!(failed.character(path, "bad.pna", &bad, &[0]).is_err());
        }
        assert_eq!(failed.stats().character_part_decodes, 0);
        assert_eq!(failed.stats().decoded_bytes, 0);
    }

    #[test]
    fn delegated_audio_validates_once_and_retains_only_metadata() {
        let ogg = include_bytes!("../../../tests/fixtures/audio/synthetic-stereo.ogg");
        let path = archive(&[("voice.ogg", ogg), ("bad.ogg", b"not ogg")]);
        let mut cache = SessionResources::default();
        let (bytes, first) = cache.audio(&path, "voice.ogg", false).unwrap();
        assert!(bytes.is_none());
        let (_, again) = cache.audio(&path, "VOICE.OGG", false).unwrap();
        assert_eq!(
            (first.offset, first.length, first.channels),
            (again.offset, ogg.len() as u64, 2)
        );
        for _ in 0..2 {
            assert!(cache.audio(&path, "bad.ogg", false).is_err());
        }
        assert_eq!(cache.stats().audio_hits, 1);
        assert_eq!(cache.stats().payload_reads, 3);
        let (bytes, pcm_metadata) = cache.audio(&path, "voice.ogg", true).unwrap();
        assert_eq!(bytes.unwrap(), ogg);
        assert_eq!(pcm_metadata.length, first.length);
        assert_eq!(
            (cache.stats().decoded_bytes, cache.stats().source_bytes),
            (0, 0)
        );
        drop(cache);
        std::fs::remove_file(path).unwrap();
    }
    #[test]
    fn disabled_cache_revalidates_assets_and_duplicate_names_remain_errors() {
        let path = archive(&[("a.png", PNG)]);
        let mut cache = SessionResources::new(false, false);
        let first = cache.png(&path, "a.png").unwrap();
        let again = cache.png(&path, "a.png").unwrap();
        assert_eq!(first.rgba(), again.rgba());
        assert!(!Rc::ptr_eq(&first, &again));
        assert_eq!(
            (
                cache.stats().index_reads,
                cache.stats().payload_reads,
                cache.stats().png_decodes,
                cache.stats().decoded_bytes
            ),
            (2, 2, 2, 0)
        );
        drop(cache);
        std::fs::remove_file(path).unwrap();
        let duplicate = archive(&[("A.PNG", PNG), ("a.png", PNG)]);
        let mut cache = SessionResources::default();
        assert!(cache.png(&duplicate, "a.png").is_err());
        assert_eq!(cache.stats().png_decodes, 0);
        drop(cache);
        std::fs::remove_file(duplicate).unwrap();
    }
}
