//! Platform-independent classification of potential AdvHD resources.

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum CandidateKind {
    Arc,
    Pna,
    Ws2,
}

/// Classifies an extension without its leading dot as a discovery hint.
///
/// A match does not establish the engine, version, or compatibility.
pub fn classify_extension(extension: &str) -> Option<CandidateKind> {
    if extension.eq_ignore_ascii_case("arc") {
        Some(CandidateKind::Arc)
    } else if extension.eq_ignore_ascii_case("pna") {
        Some(CandidateKind::Pna)
    } else if extension.eq_ignore_ascii_case("ws2") {
        Some(CandidateKind::Ws2)
    } else {
        None
    }
}
