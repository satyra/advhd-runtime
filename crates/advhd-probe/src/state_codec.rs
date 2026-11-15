use bincode::Options;

pub(crate) const LIMIT: u64 = 512 * 1024 * 1024;

pub(crate) fn encode<T: serde::Serialize>(value: &T) -> Result<Vec<u8>, String> {
    bincode::DefaultOptions::new()
        .with_fixint_encoding()
        .with_limit(LIMIT)
        .serialize(value)
        .map_err(|e| format!("core snapshot encode: {e}"))
}
pub(crate) fn decode<T: serde::de::DeserializeOwned>(bytes: &[u8]) -> Result<T, String> {
    if bytes.len() as u64 > LIMIT {
        return Err("core snapshot size limit".into());
    }
    bincode::DefaultOptions::new()
        .with_fixint_encoding()
        .with_limit(LIMIT)
        .reject_trailing_bytes()
        .deserialize(bytes)
        .map_err(|e| format!("core snapshot decode: {e}"))
}

#[derive(serde::Serialize, serde::Deserialize)]
pub(crate) struct Header {
    pub version: u32,
    pub scope: crate::ProbeScope,
    pub entry: String,
}
impl Header {
    pub fn new(mut scope: crate::ProbeScope, entry: &crate::StoryEntry) -> Self {
        scope.session_resource_cache = false;
        scope.resource_cache_diagnostics = false;
        Self {
            version: 0x31533241,
            scope,
            entry: entry.encode(),
        }
    }
}
pub(crate) fn validate(
    scope: crate::ProbeScope,
    entry: &crate::StoryEntry,
    bytes: &[u8],
) -> Result<(), String> {
    if bytes.len() as u64 > LIMIT {
        return Err("core snapshot size limit".into());
    }
    let header: Header = bincode::DefaultOptions::new()
        .with_fixint_encoding()
        .with_limit(LIMIT)
        .allow_trailing_bytes()
        .deserialize(bytes)
        .map_err(|e| format!("core snapshot header: {e}"))?;
    let expected = Header::new(scope, entry);
    if header.version != expected.version
        || header.scope != expected.scope
        || header.entry != expected.entry
    {
        return Err("core snapshot version/scope/entry mismatch".into());
    }
    Ok(())
}

impl<'de> serde::Deserialize<'de> for crate::AudioPlayback {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        #[derive(serde::Deserialize)]
        struct Owned {
            slot: String,
            archive: String,
            offset: u64,
            length: u64,
            repeats: i16,
            base_volume: u16,
            fade_in_ticks: u32,
            delay_ticks: u32,
            pan: i16,
            source_channels: u8,
            associated_pan: bool,
        }
        let owned = <Owned as serde::Deserialize>::deserialize(deserializer)?;
        let archive = match owned.archive.as_str() {
            "Voice.arc" => "Voice.arc",
            "Bgm.arc" => "Bgm.arc",
            "Se.arc" => "Se.arc",
            _ => {
                return Err(serde::de::Error::custom(
                    "snapshot audio archive is not a supported route",
                ))
            }
        };
        Ok(Self {
            archive,
            slot: owned.slot,
            offset: owned.offset,
            length: owned.length,
            repeats: owned.repeats,
            base_volume: owned.base_volume,
            fade_in_ticks: owned.fade_in_ticks,
            delay_ticks: owned.delay_ticks,
            pan: owned.pan,
            source_channels: owned.source_channels,
            associated_pan: owned.associated_pan,
        })
    }
}

pub(crate) fn diagnostic_call(name: &str) -> Result<&'static str, String> {
    const CALLS: &[&str] = &[
        "show_name_component",
        "clear_name_component",
        "nameWindowVisible(false)",
        "stop_click_voice",
        "clear_page",
        "stopClickWaitAnimation",
        "setMessageColor(previous_read)",
        "submit_text",
        "activate_text",
        "capture_checkpoint",
        "capture_archived_text",
    ];
    CALLS
        .iter()
        .copied()
        .find(|call| *call == name)
        .ok_or_else(|| format!("unknown snapshot diagnostic call {name}"))
}

/// Restore-only measurements, using one origin before core initialization.
pub(crate) fn profile(started: Option<std::time::Instant>, stage: &str) {
    #[cfg(target_os = "android")]
    if let Some(started) = started {
        unsafe extern "C" {
            fn __android_log_write(
                priority: i32,
                tag: *const std::ffi::c_char,
                text: *const std::ffi::c_char,
            ) -> i32;
        }
        let message = std::ffi::CString::new(format!(
            "RESTORE_PROFILE_CORE stage={stage} elapsed_us={}",
            started.elapsed().as_micros()
        ))
        .unwrap();
        unsafe {
            __android_log_write(3, c"AdvHDCore".as_ptr(), message.as_ptr());
        }
    }
    #[cfg(not(target_os = "android"))]
    let _ = (started, stage);
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn header_rejects_wrong_scope_entry_version_and_truncation() {
        let scope = crate::ProbeScope::through_composited_transitions();
        let entry = crate::StoryEntry::Opening;
        let bytes = encode(&Header::new(scope, &entry)).unwrap();
        validate(scope, &entry, &bytes).unwrap();
        let mut different = scope;
        different.phase_checkpoint_enabled = !different.phase_checkpoint_enabled;
        assert!(validate(different, &entry, &bytes).is_err());
        assert!(validate(
            scope,
            &crate::StoryEntry::After {
                selection: 1,
                permanent_flags: vec![1008]
            },
            &bytes
        )
        .is_err());
        let mut invalid = bytes.clone();
        invalid[0] ^= 1;
        assert!(validate(scope, &entry, &invalid).is_err());
        assert!(validate(scope, &entry, &bytes[..bytes.len() - 1]).is_err());
        let mut trailing = bytes;
        trailing.push(0);
        assert!(decode::<Header>(&trailing).is_err());
    }
    #[test]
    fn image_payload_and_audio_route_are_validated_on_import() {
        let malformed = encode(&(2u32, 2u32, vec![0u8; 4])).unwrap();
        assert!(decode::<advhd_image::DecodedImage>(&malformed).is_err());
        let empty = encode(&(0u32, 0u32, Vec::<u8>::new())).unwrap();
        assert!(decode::<advhd_image::DecodedImage>(&empty).is_err());
        let overflow = encode(&(u32::MAX, u32::MAX, Vec::<u8>::new())).unwrap();
        assert!(decode::<advhd_image::DecodedImage>(&overflow).is_err());
        let valid = encode(&(1u32, 1u32, vec![10u8, 20, 30, 40])).unwrap();
        assert_eq!(
            decode::<advhd_image::DecodedImage>(&valid).unwrap().rgba(),
            &[10, 20, 30, 40]
        );
        let a = crate::AudioPlayback {
            slot: "bgm".into(),
            archive: "Bgm.arc",
            offset: 12,
            length: 100,
            repeats: -1,
            base_volume: 500,
            fade_in_ticks: 3,
            delay_ticks: 2,
            pan: -1,
            source_channels: 2,
            associated_pan: false,
        };
        assert_eq!(
            decode::<crate::AudioPlayback>(&encode(&a).unwrap()).unwrap(),
            a
        );
        let mut a = a;
        a.archive = "bad.arc";
        assert!(decode::<crate::AudioPlayback>(&encode(&a).unwrap()).is_err());
    }
}
