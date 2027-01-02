/**
 * Minimal binary Garmin FIT file generator matching the synthetic FIT fixture in
 * `apps/backend/crates/switchback-engine/src/fit.rs`. Produces a spec-valid `.fit`
 * file with CRC-16 checksums, Session, Lap, and 1 Hz HR/power/cadence Record messages.
 */

const CRC_TABLE: readonly number[] = [
  0x0000, 0xcc01, 0xd801, 0x1400, 0xf001, 0x3c00, 0x2800, 0xe401, 0xa001, 0x6c00, 0x7800, 0xb401,
  0x5000, 0x9c01, 0x8801, 0x4400,
];

const FIT_EPOCH_UNIX_SECS = Math.floor(Date.UTC(1989, 11, 31, 0, 0, 0) / 1000);

function fitCrc16(bytes: readonly number[]): number {
  let crc = 0;
  for (const byte of bytes) {
    let tmp = CRC_TABLE[crc & 0x0f] ?? 0;
    crc = (crc >> 4) & 0x0fff;
    crc = crc ^ tmp ^ (CRC_TABLE[byte & 0x0f] ?? 0);
    tmp = CRC_TABLE[crc & 0x0f] ?? 0;
    crc = (crc >> 4) & 0x0fff;
    crc = crc ^ tmp ^ (CRC_TABLE[(byte >> 4) & 0x0f] ?? 0);
  }
  return crc & 0xffff;
}

function pushU16Le(buf: number[], value: number): void {
  buf.push(value & 0xff, (value >>> 8) & 0xff);
}

function pushU32Le(buf: number[], value: number): void {
  buf.push(value & 0xff, (value >>> 8) & 0xff, (value >>> 16) & 0xff, (value >>> 24) & 0xff);
}

/**
 * Generates a valid binary `.fit` running activity with `recordCount` 1 Hz telemetry samples.
 */
export function buildSyntheticFitBuffer(
  recordCount = 60,
  startDate: Date = new Date(Date.now() - 3600_000),
): Buffer {
  const data: number[] = [];
  const startUnixSecs = Math.floor(startDate.getTime() / 1000);
  const fitStart = Math.max(1, startUnixSecs - FIT_EPOCH_UNIX_SECS);

  // Definition local 0: Session (mesg_num 18)
  data.push(0x40, 0x00, 0x00);
  pushU16Le(data, 18);
  data.push(6);
  data.push(5, 1, 0x00); // sport (enum)
  data.push(2, 4, 0x86); // start_time (uint32)
  data.push(7, 4, 0x86); // total_elapsed_time (uint32, scale 1000)
  data.push(9, 4, 0x86); // total_distance (uint32, scale 100)
  data.push(16, 1, 0x02); // avg_heart_rate (uint8)
  data.push(20, 2, 0x84); // avg_power (uint16)

  // Data local 0: Session (running = 1, 5,000 m)
  data.push(0x00);
  data.push(1);
  pushU32Le(data, fitStart);
  pushU32Le(data, recordCount * 1000);
  pushU32Le(data, 500_000);
  data.push(152);
  pushU16Le(data, 285);

  // Definition local 1: Lap (mesg_num 19)
  data.push(0x41, 0x00, 0x00);
  pushU16Le(data, 19);
  data.push(3);
  data.push(2, 4, 0x86); // start_time
  data.push(7, 4, 0x86); // total_elapsed_time
  data.push(15, 1, 0x02); // avg_heart_rate

  // Data local 1: Lap
  data.push(0x01);
  pushU32Le(data, fitStart);
  pushU32Le(data, recordCount * 1000);
  data.push(152);

  // Definition local 2: Record (mesg_num 20)
  data.push(0x42, 0x00, 0x00);
  pushU16Le(data, 20);
  data.push(4);
  data.push(253, 4, 0x86); // timestamp
  data.push(3, 1, 0x02); // heart_rate
  data.push(7, 2, 0x84); // power
  data.push(4, 1, 0x02); // cadence

  for (let offset = 0; offset < recordCount; offset += 1) {
    data.push(0x02);
    pushU32Le(data, fitStart + offset);
    data.push(145 + (offset % 15));
    pushU16Le(data, 260 + (offset % 30));
    data.push(88);
  }

  const header: number[] = [14, 0x20, 0x00, 0x08];
  pushU32Le(header, data.length);
  header.push(0x2e, 0x46, 0x49, 0x54); // ".FIT"
  pushU16Le(header, fitCrc16(header));

  const fitBytes = [...header, ...data];
  pushU16Le(fitBytes, fitCrc16(data));
  return Buffer.from(fitBytes);
}
