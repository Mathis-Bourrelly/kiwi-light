use std::io;
use std::net::Ipv4Addr;

use lighting_artnet::ArtNetSender;
use lighting_sacn::SacnSender;

/// Abstraction over "where the frame's channels actually go" (docs section 30,
/// 73). The engine renders frames without knowing which backend is active.
pub trait OutputBackend {
    fn send_frame(&mut self, universes: &[(u16, Vec<u8>)]) -> io::Result<()>;
}

pub struct ArtNetOutput {
    sender: ArtNetSender,
}

impl ArtNetOutput {
    pub fn new(target_ip: Ipv4Addr) -> io::Result<Self> {
        Ok(Self { sender: ArtNetSender::new(target_ip)? })
    }
}

impl OutputBackend for ArtNetOutput {
    fn send_frame(&mut self, universes: &[(u16, Vec<u8>)]) -> io::Result<()> {
        for (universe, data) in universes {
            self.sender.send_universe(*universe, data)?;
        }
        Ok(())
    }
}

pub struct SacnOutput {
    sender: SacnSender,
}

impl SacnOutput {
    pub fn new(target_ip: Ipv4Addr) -> io::Result<Self> {
        Ok(Self { sender: SacnSender::new(target_ip)? })
    }
}

impl OutputBackend for SacnOutput {
    fn send_frame(&mut self, universes: &[(u16, Vec<u8>)]) -> io::Result<()> {
        for (universe, data) in universes {
            self.sender.send_universe(*universe, data)?;
        }
        Ok(())
    }
}

/// Records whatever was sent, for tests and pre-hardware verification (docs section 51).
#[derive(Default)]
pub struct MockOutput {
    pub sent: Vec<(u16, Vec<u8>)>,
}

impl OutputBackend for MockOutput {
    fn send_frame(&mut self, universes: &[(u16, Vec<u8>)]) -> io::Result<()> {
        self.sent = universes.to_vec();
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mock_output_records_last_frame() {
        let mut output = MockOutput::default();
        output.send_frame(&[(1, vec![1, 2, 3])]).unwrap();
        assert_eq!(output.sent, vec![(1, vec![1, 2, 3])]);
    }
}
