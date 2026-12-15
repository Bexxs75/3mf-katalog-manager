//! Printer connection: reads the filament used by finished prints from the
//! printer (Klipper/Moonraker first) and deducts it from a spool after
//! confirmation. Home network only, read-only requests, off by default.

pub mod address;
pub mod api_key;
pub mod booking;
pub mod failure;
#[cfg(test)]
pub(crate) mod fake_moonraker;
pub mod matching;
pub mod moonraker;
pub mod status;
pub mod sync;
pub mod views;

/// Result of "Test connection".
#[derive(Debug, Clone, PartialEq)]
pub struct ConnectionInfo {
    /// Software version on the printer, e.g. "v0.8.0-209-g4235789-dirty".
    pub version: String,
    /// The base that actually works, e.g. "http://192.168.1.60".
    pub base_url: String,
    /// Printer clock minus local clock in seconds; 0 when the difference is within
    /// the tolerance or unknown. Printers without NTP can be years off, and their
    /// timestamps have to be shifted before they are compared with local times.
    pub clock_offset_s: f64,
}

/// Finished or ended early (cancelled, error, crash).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum JobOutcome {
    Completed,
    Partial,
}

impl JobOutcome {
    pub fn as_str(self) -> &'static str {
        match self {
            JobOutcome::Completed => "completed",
            JobOutcome::Partial => "partial",
        }
    }
}

pub(crate) const MAX_SLOTS: usize = 16;
pub(crate) const MAX_SLOT_LABEL_BYTES: usize = 512;

// Two 512-byte labels per slot, even if every byte is escaped as \uXXXX.
pub(crate) const MAX_SLOTS_JSON_BYTES: usize = 128 * 1024;

pub(crate) fn decode_slots(raw: &[u8], ratio: f64) -> Option<Vec<FilamentSlot>> {
    use serde::de::{Deserializer, Error, SeqAccess, Visitor};

    struct Slots;
    impl<'de> Visitor<'de> for Slots {
        type Value = Vec<FilamentSlot>;
        fn expecting(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
            f.write_str("filament slots")
        }
        fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<Self::Value, A::Error> {
            let mut slots = Vec::new();
            while let Some(slot) = seq.next_element::<FilamentSlot>()? {
                if slots.len() == MAX_SLOTS
                    || slot
                        .material
                        .iter()
                        .chain(&slot.color)
                        .any(|label| label.len() > MAX_SLOT_LABEL_BYTES)
                {
                    return Err(A::Error::custom("invalid filament slots"));
                }
                slots.push(slot);
            }
            Ok(slots)
        }
    }

    if raw.len() > MAX_SLOTS_JSON_BYTES || !ratio.is_finite() || ratio < 0.0 {
        return None;
    }
    let mut json = serde_json::Deserializer::from_slice(raw);
    let slots = json.deserialize_seq(Slots).ok()?;
    json.end().ok()?;
    // Tenths must still be distinguishable in an f64, including after scaling.
    let valid = |g: f64| (0.0..=(1_u64 << 52) as f64 / 10.0).contains(&g);
    let sum: f64 = slots.iter().map(|s| s.grams).sum();
    (sum > 0.0
        && valid(sum)
        && valid(sum * ratio)
        && slots
            .iter()
            .all(|s| valid(s.grams) && valid(s.grams * ratio)))
    .then_some(slots)
}

pub(crate) fn slot_ratio(used: f64, total: Option<f64>) -> f64 {
    total.filter(|t| *t > 0.0).map_or(1.0, |t| used / t)
}

/// Position in the list is the printer's zero-based slot index, including unused slots.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct FilamentSlot {
    pub grams: f64,
    pub material: Option<String>,
    pub color: Option<String>,
}

/// A finished print as a printer reports it (vendor-neutral).
#[derive(Debug, Clone, PartialEq)]
pub struct RemoteJob {
    pub remote_id: String,
    pub file_name: String,
    pub outcome: JobOutcome,
    pub raw_status: String,
    pub ended_at: f64,
    pub print_duration_s: f64,
    /// 0 when the printer reported no usage.
    pub used_mm: f64,
    /// Whether there is filament to deduct. A print without usage (cancelled right at the start,
    /// shut down before extruding) is still taken over, but only as history.
    pub deductible: bool,
    pub slicer_total_mm: Option<f64>,
    pub slicer_weight_g: Option<f64>,
    pub slots: Vec<FilamentSlot>,
    pub material: Option<String>,
    pub thumbnail_path: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LinkError {
    /// Network failure that none of the more specific classes names (no route, unknown cause).
    Unreachable,
    /// The printer did not answer within the time limit.
    Timeout,
    /// Nothing listens on the address: the printer is off or Moonraker is not running.
    ConnectionRefused,
    /// The connection broke off without an answer.
    ConnectionReset,
    /// 502, 503 or 504: a web server in front of Moonraker is up while Moonraker restarts.
    ServerBusy,
    NameResolutionFailed,
    ContainerLocalName,
    ContainerLoopback,
    AuthRequired,
    /// The printer answered 401/403 although a key was sent.
    AuthRejected,
    BadResponse(String),
    HistoryMissing,
    AddressNotAllowed,
}

impl LinkError {
    /// Key for the database and the UI.
    pub fn code(&self) -> &'static str {
        match self {
            LinkError::Unreachable => "unreachable",
            LinkError::Timeout => "timeout",
            LinkError::ConnectionRefused => "connection_refused",
            LinkError::ConnectionReset => "connection_reset",
            LinkError::ServerBusy => "server_busy",
            LinkError::NameResolutionFailed => "name_resolution_failed",
            LinkError::ContainerLocalName => "container_local_name",
            LinkError::ContainerLoopback => "container_loopback",
            LinkError::AuthRequired => "auth_required",
            LinkError::AuthRejected => "auth_rejected",
            LinkError::BadResponse(_) => "bad_response",
            LinkError::HistoryMissing => "history_missing",
            LinkError::AddressNotAllowed => "address_not_allowed",
        }
    }
}

impl LinkError {
    /// A failure that usually goes away by itself (printer switched off, restarting, Wi-Fi
    /// hiccup): worth another try and, for a while, no reason for a red error.
    pub fn is_transient(&self) -> bool {
        status::is_transient_code(self.code())
    }
}

pub const KIND_MOONRAKER: &str = "moonraker";

/// Common interface of all printer systems. Blocking; callers run in the background thread or in `spawn_blocking`.
pub trait PrinterLink: Send {
    /// Checks address and connection, returns the working base URL.
    fn test(&self) -> Result<ConnectionInfo, LinkError>;
    /// Finished prints with `ended_at > since`, both in local Unix seconds: the
    /// adapter converts with `info.clock_offset_s` in both directions.
    fn jobs_ended_since(
        &self,
        info: &ConnectionInfo,
        since: f64,
    ) -> Result<Vec<RemoteJob>, LinkError>;
    /// Thumbnail (PNG) for a path from `RemoteJob::thumbnail_path`.
    fn thumbnail(&self, base_url: &str, path: &str) -> Result<Vec<u8>, LinkError>;
    /// Finished prints that ended at or before `before` (local Unix seconds), newest first, as many
    /// as the paging limit allows. Adapters that cannot look back return nothing.
    fn jobs_ended_before(
        &self,
        _info: &ConnectionInfo,
        _before: f64,
    ) -> Result<Vec<RemoteJob>, LinkError> {
        Ok(Vec::new())
    }
    /// Hard end of everything this link still does (all printers together get one budget per pass).
    /// Adapters without time limits ignore it.
    fn set_deadline(&mut self, _deadline: std::time::Instant) {}
}

pub fn make_link(
    kind: &str,
    address: &str,
    api_key: Option<&api_key::ApiKey>,
    policy: address::AddressPolicy,
) -> Result<Box<dyn PrinterLink>, LinkError> {
    match kind {
        KIND_MOONRAKER => Ok(Box::new(moonraker::MoonrakerLink::try_new(
            address,
            api_key.cloned(),
            policy,
        )?)),
        other => Err(LinkError::BadResponse(format!(
            "unbekannter Druckertyp {other}"
        ))),
    }
}
