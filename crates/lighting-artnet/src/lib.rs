use std::io;
use std::net::{Ipv4Addr, UdpSocket};

/// Standard Art-Net UDP port (docs section 30).
pub const PORT: u16 = 6454;

const OP_DMX: [u8; 2] = [0x00, 0x50];
const PROTOCOL_VERSION: [u8; 2] = [0x00, 0x0e];

/// Encodes a single ArtDMX packet for one universe (docs section 12: one
/// universe carries up to 512 DMX channels). This module knows nothing about
/// effects or pixels — only the wire format (docs section 74).
pub fn encode_art_dmx(universe: u16, sequence: u8, physical: u8, data: &[u8]) -> Vec<u8> {
    assert!(data.len() <= 512, "DMX universe cannot exceed 512 channels");

    let mut packet = Vec::with_capacity(18 + data.len());
    packet.extend_from_slice(b"Art-Net\0");
    packet.extend_from_slice(&OP_DMX);
    packet.extend_from_slice(&PROTOCOL_VERSION);
    packet.push(sequence);
    packet.push(physical);
    packet.push((universe & 0xff) as u8);
    packet.push((universe >> 8) as u8);
    let len = data.len() as u16;
    packet.push((len >> 8) as u8);
    packet.push((len & 0xff) as u8);
    packet.extend_from_slice(data);
    packet
}

/// Opens the sending socket the way the Art-Net spec asks: from port 6454,
/// on the local address that routes to the node. Some nodes ignore packets
/// from any other port (a Clen CL-104PS stays on "??" otherwise), and with
/// several link-local adapters an unbound socket may not leave through the
/// one the node is on. Falls back to any free port if 6454 is taken, by a
/// test script or another Art-Net program.
fn bind_source(target_ip: Ipv4Addr) -> io::Result<UdpSocket> {
    let local_ip = UdpSocket::bind(("0.0.0.0", 0))
        .and_then(|probe| {
            probe.connect((target_ip, PORT))?;
            probe.local_addr()
        })
        .map(|address| address.ip())
        .unwrap_or(Ipv4Addr::UNSPECIFIED.into());
    UdpSocket::bind((local_ip, PORT)).or_else(|_| UdpSocket::bind((local_ip, 0)))
}

/// Sends ArtDMX packets to a fixed destination over UDP.
pub struct ArtNetSender {
    socket: UdpSocket,
    target: (Ipv4Addr, u16),
    sequence: u8,
}

impl ArtNetSender {
    pub fn new(target_ip: Ipv4Addr) -> io::Result<Self> {
        Self::with_port(target_ip, PORT)
    }

    pub fn with_port(target_ip: Ipv4Addr, port: u16) -> io::Result<Self> {
        let socket = bind_source(target_ip)?;
        Ok(Self { socket, target: (target_ip, port), sequence: 1 })
    }

    /// Sends one universe, padded with zeros to a full 512 channels: some
    /// nodes drop shorter ArtDMX packets, and the channels past the rig are
    /// black either way.
    pub fn send_universe(&mut self, universe: u16, data: &[u8]) -> io::Result<()> {
        let mut channels = [0u8; 512];
        let len = data.len().min(512);
        channels[..len].copy_from_slice(&data[..len]);
        let packet = encode_art_dmx(universe, self.sequence, 0, &channels);
        self.socket.send_to(&packet, self.target)?;
        self.sequence = if self.sequence >= 255 { 1 } else { self.sequence + 1 };
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn header_and_opcode_are_correct() {
        let packet = encode_art_dmx(0, 1, 0, &[1, 2, 3]);
        assert_eq!(&packet[0..8], b"Art-Net\0");
        assert_eq!(&packet[8..10], &OP_DMX);
        assert_eq!(&packet[10..12], &PROTOCOL_VERSION);
    }

    #[test]
    fn universe_is_split_low_byte_first() {
        let packet = encode_art_dmx(0x0142, 1, 0, &[]);
        assert_eq!(packet[14], 0x42);
        assert_eq!(packet[15], 0x01);
    }

    #[test]
    fn length_is_encoded_big_endian() {
        let data = vec![0u8; 512];
        let packet = encode_art_dmx(0, 1, 0, &data);
        assert_eq!(packet[16], 0x02);
        assert_eq!(packet[17], 0x00);
        assert_eq!(&packet[18..], data.as_slice());
    }

    #[test]
    fn sender_delivers_packet_over_loopback() {
        let receiver = UdpSocket::bind("127.0.0.1:0").unwrap();
        let receiver_port = receiver.local_addr().unwrap().port();
        receiver.set_read_timeout(Some(std::time::Duration::from_secs(2))).unwrap();

        let mut sender = ArtNetSender::with_port(Ipv4Addr::LOCALHOST, receiver_port).unwrap();
        sender.send_universe(3, &[10, 20, 30, 40]).unwrap();

        let mut buf = [0u8; 1024];
        let (len, _) = receiver.recv_from(&mut buf).unwrap();
        let received = &buf[..len];

        assert_eq!(&received[0..8], b"Art-Net\0");
        assert_eq!(received[14], 3);
        assert_eq!(&received[18..22], &[10, 20, 30, 40]);
        assert_eq!(received.len(), 18 + 512, "a short universe goes out padded to 512 channels");
        assert!(received[22..].iter().all(|&channel| channel == 0));
    }
}
