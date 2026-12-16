//! XNU's pcblist_n is a sequence of length-tagged, 8-byte-aligned records.
//! Read the packed prefixes with checked slices, never by casting a sysctl
//! buffer to a Rust struct. Unknown layouts must not become traffic spikes.
use super::Bytes;
use std::net::Ipv6Addr;

fn u32_at(data: &[u8], offset: usize) -> Option<u32> {
    Some(u32::from_ne_bytes(
        data.get(offset..offset + 4)?.try_into().ok()?,
    ))
}

fn u64_at(data: &[u8], offset: usize) -> Option<u64> {
    Some(u64::from_ne_bytes(
        data.get(offset..offset + 8)?.try_into().ok()?,
    ))
}

pub(super) fn parse(
    mut data: &[u8],
    uid: u32,
    include_local: bool,
    mut visit: impl FnMut(u64, i32, Bytes) -> Option<()>,
) -> Option<()> {
    // bsd/netinet/in_pcb.h (xinpgen, xinpcb_n) and bsd/sys/socketvar.h
    // (xsocket_n, xsockstat_n). Both use 4-byte field packing.
    const GENERATION: usize = 24;
    if u32_at(data, 0)? as usize != GENERATION {
        return None;
    }
    if data.len() == GENERATION && u32_at(data, 4)? == 0 {
        return Some(());
    }
    data = data.get(GENERATION..)?;
    let mut connected = false;
    let mut owner = None;
    while !data.is_empty() {
        let len = u32_at(data, 0)? as usize;
        if len == GENERATION {
            return (data.len() == GENERATION).then_some(());
        }
        if len < GENERATION {
            return None;
        }
        let record = data.get(..len)?;
        data = data.get(len.next_multiple_of(8)..)?;
        match u32_at(record, 4)? {
            0x10 => {
                // XSO_INPCB
                owner = None;
                let peer = Ipv6Addr::from(<[u8; 16]>::try_from(record.get(48..64)?).ok()?);
                let local = record.get(64..80)?;
                // For IPv4, the foreign address occupies the last 4 bytes.
                let loopback = if record[44] & 1 != 0 {
                    record[60] == 127
                } else {
                    peer.is_loopback() || peer.to_ipv4_mapped().is_some_and(|ip| ip.is_loopback())
                };
                connected = record[16..18] != [0, 0]
                    && !peer.is_unspecified()
                    && (include_local || (!loopback && record[48..64] != *local));
            }
            0x01 => {
                // XSO_SOCKET
                let pid = u32_at(record, 68)? as i32;
                let generation = u64_at(record, 76)?;
                owner = (connected && pid > 0 && generation != 0 && u32_at(record, 64)? == uid)
                    .then_some((generation, pid));
            }
            0x08 => {
                // XSO_STATS: data_stats[SO_STATS_DATA], excluding dropped bytes
                if let Some((id, pid)) = owner.take() {
                    visit(
                        id,
                        pid,
                        Bytes {
                            down: u64_at(record, 16)?,
                            up: u64_at(record, 32)?,
                        },
                    )?;
                }
                connected = false;
            }
            _ => (),
        }
    }
    None // truncated reply, missing trailing xinpgen
}

#[cfg(test)]
mod tests {
    use super::*;

    fn add(data: &mut Vec<u8>, kind: u32, len: usize) -> &mut [u8] {
        let offset = data.len();
        data.resize(offset + len.next_multiple_of(8), 0);
        data[offset..offset + 4].copy_from_slice(&(len as u32).to_ne_bytes());
        data[offset + 4..offset + 8].copy_from_slice(&kind.to_ne_bytes());
        &mut data[offset..offset + len]
    }

    fn event(data: &mut Vec<u8>, uid: u32, peer: [u8; 4]) {
        let pcb = add(data, 0x10, 104);
        pcb[16] = 1;
        pcb[44] = 1;
        pcb[60..64].copy_from_slice(&peer);
        let socket = add(data, 1, 108);
        socket[64..68].copy_from_slice(&uid.to_ne_bytes());
        socket[68..72].copy_from_slice(&321u32.to_ne_bytes());
        socket[76..84].copy_from_slice(&12345u64.to_ne_bytes());
        add(data, 2, 32);
        add(data, 4, 32);
        let stats = add(data, 8, 136);
        stats[16..24].copy_from_slice(&8000u64.to_ne_bytes());
        stats[32..40].copy_from_slice(&9000u64.to_ne_bytes());
        stats[48..56].copy_from_slice(&9999u64.to_ne_bytes()); // dropped
    }

    #[test]
    fn darwin_attributes_connected_user_sockets_and_rejects_partial_snapshots() {
        let mut data = vec![];
        add(&mut data, 3, 24);
        event(&mut data, 501, [192, 0, 2, 1]);
        event(&mut data, 501, [127, 0, 0, 1]);
        event(&mut data, 502, [192, 0, 2, 2]);
        add(&mut data, 0, 24);
        let mut rows = vec![];
        parse(&data, 501, false, |id, pid, bytes| {
            rows.push((id, pid, bytes));
            Some(())
        })
        .unwrap();
        assert_eq!(
            rows,
            [(
                12345,
                321,
                Bytes {
                    up: 9000,
                    down: 8000
                }
            )]
        );
        for len in 0..data.len() {
            assert!(parse(&data[..len], 501, false, |_, _, _| Some(())).is_none());
        }
        data[24..28].fill(0);
        assert!(parse(&data, 501, false, |_, _, _| Some(())).is_none());
    }
}
