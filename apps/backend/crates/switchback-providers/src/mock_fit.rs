//! Minimal deterministic `.FIT` binary and uncompressed `STORE` ZIP builders for [`crate::mock`].

use chrono::{DateTime, Utc};
use switchback_domain::SportCategory;
use switchback_engine::fit_crc16;

/// Number of 1 Hz telemetry records emitted by [`build_minimal_mock_fit`].
pub(crate) const MOCK_FIT_RECORD_COUNT: u32 = 10;

/// Unix timestamp of the ANT FIT epoch (`1989-12-31T00:00:00Z`).
const FIT_EPOCH_UNIX_SECS: i64 = 631_065_600;

/// Builds a valid uncompressed (STORE) single-file ZIP archive without external zip crates.
pub(crate) fn build_minimal_stored_zip(filename: &str, payload: &[u8]) -> Vec<u8> {
    let name_bytes = filename.as_bytes();
    let name_len = u16::try_from(name_bytes.len()).unwrap_or(u16::MAX);
    let data_len = u32::try_from(payload.len()).unwrap_or(u32::MAX);
    let crc = crc32_ieee(payload);

    let mut out = Vec::with_capacity(98 + name_bytes.len() * 2 + payload.len());
    // Local file header
    out.extend_from_slice(b"PK\x03\x04");
    out.extend_from_slice(&20_u16.to_le_bytes()); // version needed
    out.extend_from_slice(&0_u16.to_le_bytes()); // flags
    out.extend_from_slice(&0_u16.to_le_bytes()); // compression = STORE
    out.extend_from_slice(&0_u16.to_le_bytes()); // mod time
    out.extend_from_slice(&0_u16.to_le_bytes()); // mod date
    out.extend_from_slice(&crc.to_le_bytes());
    out.extend_from_slice(&data_len.to_le_bytes());
    out.extend_from_slice(&data_len.to_le_bytes());
    out.extend_from_slice(&name_len.to_le_bytes());
    out.extend_from_slice(&0_u16.to_le_bytes()); // extra len
    out.extend_from_slice(&name_bytes[..usize::from(name_len)]);
    out.extend_from_slice(payload);

    let cd_offset = u32::try_from(out.len()).unwrap_or(u32::MAX);
    // Central directory header
    out.extend_from_slice(b"PK\x01\x02");
    out.extend_from_slice(&20_u16.to_le_bytes()); // version made by
    out.extend_from_slice(&20_u16.to_le_bytes()); // version needed
    out.extend_from_slice(&0_u16.to_le_bytes()); // flags
    out.extend_from_slice(&0_u16.to_le_bytes()); // compression = STORE
    out.extend_from_slice(&0_u16.to_le_bytes()); // mod time
    out.extend_from_slice(&0_u16.to_le_bytes()); // mod date
    out.extend_from_slice(&crc.to_le_bytes());
    out.extend_from_slice(&data_len.to_le_bytes());
    out.extend_from_slice(&data_len.to_le_bytes());
    out.extend_from_slice(&name_len.to_le_bytes());
    out.extend_from_slice(&0_u16.to_le_bytes()); // extra len
    out.extend_from_slice(&0_u16.to_le_bytes()); // comment len
    out.extend_from_slice(&0_u16.to_le_bytes()); // disk start
    out.extend_from_slice(&0_u16.to_le_bytes()); // internal attrs
    out.extend_from_slice(&0_u32.to_le_bytes()); // external attrs
    out.extend_from_slice(&0_u32.to_le_bytes()); // local header offset
    out.extend_from_slice(&name_bytes[..usize::from(name_len)]);

    let cd_size = u32::try_from(out.len())
        .unwrap_or(u32::MAX)
        .saturating_sub(cd_offset);
    // End of central directory record
    out.extend_from_slice(b"PK\x05\x06");
    out.extend_from_slice(&0_u16.to_le_bytes());
    out.extend_from_slice(&0_u16.to_le_bytes());
    out.extend_from_slice(&1_u16.to_le_bytes());
    out.extend_from_slice(&1_u16.to_le_bytes());
    out.extend_from_slice(&cd_size.to_le_bytes());
    out.extend_from_slice(&cd_offset.to_le_bytes());
    out.extend_from_slice(&0_u16.to_le_bytes());
    out
}

fn crc32_ieee(bytes: &[u8]) -> u32 {
    let mut crc = 0xFFFF_FFFF_u32;
    for &byte in bytes {
        crc ^= u32::from(byte);
        for _ in 0..8 {
            let mask = (crc & 1).wrapping_neg();
            crc = (crc >> 1) ^ (0xEDB8_8320 & mask);
        }
    }
    !crc
}

const fn fit_sport_enum(sport: SportCategory) -> u8 {
    match sport {
        SportCategory::Running => 1,
        SportCategory::Cycling => 2,
        SportCategory::Swimming => 5,
        SportCategory::Triathlon => 18,
        SportCategory::Strength => 10,
        SportCategory::Other => 0,
    }
}

struct FitSessionSpec {
    fit_start: u32,
    sport: SportCategory,
    record_count: u32,
    avg_hr: u8,
    avg_power: Option<u16>,
}

fn append_fit_file_id(data: &mut Vec<u8>, fit_start: u32) {
    // Definition local 0: FileId (mesg_num 0)
    data.extend_from_slice(&[0x40, 0x00, 0x00]);
    data.extend_from_slice(&0_u16.to_le_bytes());
    data.push(5); // 5 fields
    data.extend_from_slice(&[0, 1, 0x00]); // type (enum): 4 = activity
    data.extend_from_slice(&[1, 2, 0x84]); // manufacturer (uint16): 1 = garmin
    data.extend_from_slice(&[2, 2, 0x84]); // product (uint16)
    data.extend_from_slice(&[3, 4, 0x8C]); // serial_number (uint32z)
    data.extend_from_slice(&[4, 4, 0x86]); // time_created (uint32)

    // Data local 0: FileId
    data.push(0x00);
    data.push(4);
    data.extend_from_slice(&1_u16.to_le_bytes());
    data.extend_from_slice(&3_943_u16.to_le_bytes());
    data.extend_from_slice(&100_001_u32.to_le_bytes());
    data.extend_from_slice(&fit_start.to_le_bytes());
}

fn append_fit_session(data: &mut Vec<u8>, spec: &FitSessionSpec) {
    // Definition local 1: Session (mesg_num 18)
    data.extend_from_slice(&[0x41, 0x00, 0x00]);
    data.extend_from_slice(&18_u16.to_le_bytes());
    data.push(6); // 6 fields
    data.extend_from_slice(&[5, 1, 0x00]); // sport (enum)
    data.extend_from_slice(&[2, 4, 0x86]); // start_time (uint32)
    data.extend_from_slice(&[7, 4, 0x86]); // total_elapsed_time (uint32, scale 1000)
    data.extend_from_slice(&[9, 4, 0x86]); // total_distance (uint32, scale 100)
    data.extend_from_slice(&[16, 1, 0x02]); // avg_heart_rate (uint8)
    data.extend_from_slice(&[20, 2, 0x84]); // avg_power (uint16)

    // Data local 1: Session
    data.push(0x01);
    data.push(fit_sport_enum(spec.sport));
    data.extend_from_slice(&spec.fit_start.to_le_bytes());
    data.extend_from_slice(&spec.record_count.saturating_mul(1_000).to_le_bytes());
    data.extend_from_slice(&spec.record_count.saturating_mul(350).to_le_bytes());
    data.push(spec.avg_hr);
    data.extend_from_slice(&spec.avg_power.unwrap_or(u16::MAX).to_le_bytes());
}

fn append_fit_lap(data: &mut Vec<u8>, fit_start: u32, record_count: u32, avg_hr: u8) {
    // Definition local 2: Lap (mesg_num 19)
    data.extend_from_slice(&[0x42, 0x00, 0x00]);
    data.extend_from_slice(&19_u16.to_le_bytes());
    data.push(3); // 3 fields
    data.extend_from_slice(&[2, 4, 0x86]); // start_time (uint32)
    data.extend_from_slice(&[7, 4, 0x86]); // total_elapsed_time (uint32, scale 1000)
    data.extend_from_slice(&[15, 1, 0x02]); // avg_heart_rate (uint8)

    // Data local 2: Lap
    data.push(0x02);
    data.extend_from_slice(&fit_start.to_le_bytes());
    data.extend_from_slice(&record_count.saturating_mul(1_000).to_le_bytes());
    data.push(avg_hr);
}

fn append_fit_records(
    data: &mut Vec<u8>,
    fit_start: u32,
    record_count: u32,
    avg_hr: u8,
    avg_power: Option<u16>,
) {
    // Definition local 3: Record (mesg_num 20)
    data.extend_from_slice(&[0x43, 0x00, 0x00]);
    data.extend_from_slice(&20_u16.to_le_bytes());
    data.push(6); // 6 fields
    data.extend_from_slice(&[253, 4, 0x86]); // timestamp (uint32)
    data.extend_from_slice(&[3, 1, 0x02]); // heart_rate (uint8)
    data.extend_from_slice(&[7, 2, 0x84]); // power (uint16)
    data.extend_from_slice(&[4, 1, 0x02]); // cadence (uint8)
    data.extend_from_slice(&[6, 2, 0x84]); // speed (uint16, scale 1000)
    data.extend_from_slice(&[2, 2, 0x84]); // altitude (uint16, scale 5, offset 500)

    for offset in 0..record_count {
        let step = u8::try_from(offset).unwrap_or(u8::MAX);
        let hr = avg_hr.saturating_sub(4).saturating_add(step % 8);
        let power = avg_power.map_or(u16::MAX, |p| {
            p.saturating_sub(15).saturating_add(u16::from(step) * 5)
        });
        let cadence = 88_u8.saturating_add(step % 4);
        let speed_mm_per_s = 3_500_u16.saturating_add(u16::from(step) * 40);
        let altitude_raw = 10_750_u16.saturating_add(u16::from(step) * 5);

        data.push(0x03);
        data.extend_from_slice(&fit_start.saturating_add(offset).to_le_bytes());
        data.push(hr);
        data.extend_from_slice(&power.to_le_bytes());
        data.push(cadence);
        data.extend_from_slice(&speed_mm_per_s.to_le_bytes());
        data.extend_from_slice(&altitude_raw.to_le_bytes());
    }
}

/// Builds a valid minimal binary `.FIT` file (14-byte header + `FileId`, `Session`, `Lap`, and
/// `Record` messages + ANT FIT SDK CRC-16).
pub(crate) fn build_minimal_mock_fit(
    start_time: DateTime<Utc>,
    sport: SportCategory,
    avg_hr: u8,
    avg_power: Option<u16>,
) -> Vec<u8> {
    let fit_start =
        u32::try_from((start_time.timestamp() - FIT_EPOCH_UNIX_SECS).max(0)).unwrap_or(u32::MAX);
    let session = FitSessionSpec {
        fit_start,
        sport,
        record_count: MOCK_FIT_RECORD_COUNT,
        avg_hr,
        avg_power,
    };
    let mut data = Vec::with_capacity(256);
    append_fit_file_id(&mut data, fit_start);
    append_fit_session(&mut data, &session);
    append_fit_lap(&mut data, fit_start, MOCK_FIT_RECORD_COUNT, avg_hr);
    append_fit_records(
        &mut data,
        fit_start,
        MOCK_FIT_RECORD_COUNT,
        avg_hr,
        avg_power,
    );

    let data_len = u32::try_from(data.len()).unwrap_or(u32::MAX);
    let mut header = Vec::with_capacity(14);
    header.extend_from_slice(&[14, 0x20, 0x00, 0x08]);
    header.extend_from_slice(&data_len.to_le_bytes());
    header.extend_from_slice(b".FIT");
    let header_crc = fit_crc16(&header);
    header.extend_from_slice(&header_crc.to_le_bytes());

    let file_crc = fit_crc16(&data);
    let mut fit = Vec::with_capacity(header.len() + data.len() + 2);
    fit.extend_from_slice(&header);
    fit.extend_from_slice(&data);
    fit.extend_from_slice(&file_crc.to_le_bytes());
    fit
}
