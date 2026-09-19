use std::io;
use std::net::{Ipv4Addr, SocketAddr, UdpSocket};

/// Standard sACN (E1.31) UDP port (docs section 31).
pub const PORT: u16 = 5568;

const ACN_PACKET_IDENTIFIER: [u8; 12] = [0x41, 0x53, 0x43, 0x2D, 0x45, 0x31, 0x2E, 0x31, 0x37, 0x00, 0x00, 0x00];
const VECTOR_ROOT_E131_DATA: [u8; 4] = [0x00, 0x00, 0x00, 0x04];
const VECTOR_E131_DATA_PACKET: [u8; 4] = [0x00, 0x00, 0x00, 0x02];
const VECTOR_DMP_SET_PROPERTY: u8 = 0x02;

/// Arbitrary but fixed sender identifier. A real multi-source rig would want
/// a unique CID per instance; a single-source engine doesn't need one.
const DEFAULT_CID: [u8; 16] = [0x4b, 0x69, 0x77, 0x69, 0x4c, 0x69, 0x67, 0x68, 0x74, 0, 0, 0, 0, 0, 0, 0x01];

fn flags_and_length(length: u16) -> [u8; 2] {
    (0x7000u16 | (length & 0x0FFF)).to_be_bytes()
}

/// Encodes one E1.31 "data packet" (root + framing + DMP layers) carrying up
/// to 512 DMX channels for one universe. This module knows nothing about
/// effects or pixels — only the wire format (docs section 74's sibling for sACN).
pub fn encode_data_packet(cid: [u8; 16], source_name: &str, priority: u8, sequence: u8, universe: u16, dmx_data: &[u8]) -> Vec<u8> {
    assert!(dmx_data.len() <= 512, "DMX universe cannot exceed 512 channels");

    let dmp_pdu_length = 10 + 1 + dmx_data.len();
    let framing_pdu_length = 77 + dmp_pdu_length;
    let root_pdu_length = 22 + framing_pdu_length;

    let mut packet = Vec::with_capacity(16 + root_pdu_length);

    // Root layer
    packet.extend_from_slice(&[0x00, 0x10]);
    packet.extend_from_slice(&[0x00, 0x00]);
    packet.extend_from_slice(&ACN_PACKET_IDENTIFIER);
    packet.extend_from_slice(&flags_and_length(root_pdu_length as u16));
    packet.extend_from_slice(&VECTOR_ROOT_E131_DATA);
    packet.extend_from_slice(&cid);

    // Framing layer
    packet.extend_from_slice(&flags_and_length(framing_pdu_length as u16));
    packet.extend_from_slice(&VECTOR_E131_DATA_PACKET);
    let mut name_bytes = [0u8; 64];
    let name_src = source_name.as_bytes();
    let copy_len = name_src.len().min(64);
    name_bytes[..copy_len].copy_from_slice(&name_src[..copy_len]);
    packet.extend_from_slice(&name_bytes);
    packet.push(priority);
    packet.extend_from_slice(&[0x00, 0x00]); // synchronization address: none
    packet.push(sequence);
    packet.push(0x00); // options
    packet.extend_from_slice(&universe.to_be_bytes());

    // DMP layer
    packet.extend_from_slice(&flags_and_length(dmp_pdu_length as u16));
    packet.push(VECTOR_DMP_SET_PROPERTY);
    packet.push(0xa1); // address type (1 byte/unit) & data type
    packet.extend_from_slice(&[0x00, 0x00]); // first property address
    packet.extend_from_slice(&[0x00, 0x01]); // address increment
    packet.extend_from_slice(&((1 + dmx_data.len()) as u16).to_be_bytes());
    packet.push(0x00); // DMX start code
    packet.extend_from_slice(dmx_data);

    packet
}

/// Sends E1.31 data packets to a fixed destination over UDP (unicast — most
/// modern sACN receivers accept unicast even though the spec favors multicast).
pub struct SacnSender {
    socket: UdpSocket,
    target: SocketAddr,
    cid: [u8; 16],
    source_name: String,
    sequence: u8,
}

impl SacnSender {
    pub fn new(target_ip: Ipv4Addr) -> io::Result<Self> {
        Self::with_port(target_ip, PORT)
    }

    pub fn with_port(target_ip: Ipv4Addr, port: u16) -> io::Result<Self> {
        let socket = UdpSocket::bind(("0.0.0.0", 0))?;
        Ok(Self {
            socket,
            target: SocketAddr::from((target_ip, port)),
            cid: DEFAULT_CID,
            source_name: "Kiwi Light".to_string(),
            sequence: 1,
        })
    }

    pub fn send_universe(&mut self, universe: u16, data: &[u8]) -> io::Result<()> {
        let packet = encode_data_packet(self.cid, &self.source_name, 100, self.sequence, universe, data);
        self.socket.send_to(&packet, self.target)?;
        self.sequence = self.sequence.wrapping_add(1);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn root_layer_identifies_as_acn_e131_data() {
        let packet = encode_data_packet(DEFAULT_CID, "Test", 100, 1, 1, &[1, 2, 3]);
        assert_eq!(&packet[4..16], &ACN_PACKET_IDENTIFIER);
        assert_eq!(&packet[18..22], &VECTOR_ROOT_E131_DATA);
        assert_eq!(&packet[22..38], &DEFAULT_CID);
    }

    #[test]
    fn framing_layer_carries_universe_and_source_name() {
        let packet = encode_data_packet(DEFAULT_CID, "Kiwi Light", 100, 1, 0x0142, &[]);
        assert_eq!(&packet[40..44], &VECTOR_E131_DATA_PACKET);
        assert_eq!(&packet[44..54], b"Kiwi Light");
        let universe_bytes = &packet[113..115];
        assert_eq!(u16::from_be_bytes([universe_bytes[0], universe_bytes[1]]), 0x0142);
    }

    #[test]
    fn packet_length_matches_512_channel_universe() {
        let data = vec![0u8; 512];
        let packet = encode_data_packet(DEFAULT_CID, "Kiwi Light", 100, 1, 1, &data);
        assert_eq!(packet.len(), 638);
    }

    #[test]
    fn dmx_start_code_and_data_are_at_the_end() {
        let packet = encode_data_packet(DEFAULT_CID, "Kiwi Light", 100, 1, 1, &[10, 20, 30]);
        let len = packet.len();
        assert_eq!(packet[len - 4], 0x00); // start code
        assert_eq!(&packet[len - 3..], &[10, 20, 30]);
    }

    #[test]
    fn sender_delivers_packet_over_loopback() {
        let receiver = UdpSocket::bind("127.0.0.1:0").unwrap();
        let receiver_port = receiver.local_addr().unwrap().port();
        receiver.set_read_timeout(Some(std::time::Duration::from_secs(2))).unwrap();

        let mut sender = SacnSender::with_port(Ipv4Addr::LOCALHOST, receiver_port).unwrap();
        sender.send_universe(3, &[10, 20, 30, 40]).unwrap();

        let mut buf = [0u8; 1024];
        let (len, _) = receiver.recv_from(&mut buf).unwrap();
        let received = &buf[..len];

        assert_eq!(&received[4..16], &ACN_PACKET_IDENTIFIER);
        assert_eq!(received[len - 5], 0x00); // DMX start code
        assert_eq!(&received[len - 4..], &[10, 20, 30, 40]);
    }
}
