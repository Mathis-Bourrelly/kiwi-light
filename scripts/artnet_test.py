"""Sends a plain Art-Net test signal to a node, without the Kiwi Light app.

Useful to check the wiring between a controller and its bars on its own:
every channel of the chosen universes is held at one level, so any pixel that
gets the data lights up, whatever its chip or colour order.

Usage (from the repo root):
  python scripts/artnet_test.py                      # 40 % white for 10 min on 169.254.103.2
  python scripts/artnet_test.py --level 100 --seconds 60
  python scripts/artnet_test.py --ip 2.0.0.15 --universes 0 1
  python scripts/artnet_test.py --fw1834                 # TM1814-style chips

Ctrl+C stops it; every channel is set back to 0 before quitting.

--fw1834 is for FW1834 / TM1814 chips driven by a controller that only knows
WS2811-type chips and passes the DMX bytes straight through. These chips drop
a frame unless it starts with an 8-byte current setting (4 bytes, then the
same 4 bytes inverted), so channels 1-8 of every universe carry that header
and the rest stays at the test level. Every universe gets one, because each
may start its own output; on a chained output the extra headers only tint
a couple of pixels far down the line.

It sends from UDP port 6454, which some controllers require, and polls the
node every 2 s; the first ArtPollReply is printed so you can see the node's
name and the universes it outputs.
"""

import argparse
import socket
import time

ARTNET_PORT = 6454
ART_POLL = b"Art-Net\0" + bytes([0x00, 0x20, 0, 14, 0x02, 0])


def art_dmx(universe: int, sequence: int, data: bytes) -> bytes:
    return (
        b"Art-Net\0"
        + bytes([0x00, 0x50, 0, 14, sequence, 0, universe & 0xFF, universe >> 8, len(data) >> 8, len(data) & 0xFF])
        + data
    )


def fw1834_header(current: int) -> bytes:
    """Current setting for the W, R, G and B outputs, then its bitwise inverse."""
    setting = bytes([current & 0x3F] * 4)
    return setting + bytes(b ^ 0xFF for b in setting)


def local_ip_towards(ip: str) -> str:
    probe = socket.socket(socket.AF_INET, socket.SOCK_DGRAM)
    try:
        probe.connect((ip, ARTNET_PORT))
        return probe.getsockname()[0]
    finally:
        probe.close()


def describe_reply(data: bytes) -> str:
    name = data[44:108].split(b"\0")[0].decode(errors="replace")
    universes = sorted({data[18] << 8 | data[19] << 4 | (data[190] & 0x0F)})
    return f"{name} - sortie univers {universes[0]}"


def main() -> None:
    parser = argparse.ArgumentParser(description="Art-Net test signal")
    parser.add_argument("--ip", default="169.254.103.2", help="adresse du boitier (defaut 169.254.103.2)")
    parser.add_argument("--level", type=float, default=40, help="niveau en %% sur tous les canaux (defaut 40)")
    parser.add_argument("--seconds", type=float, default=600, help="duree en secondes (defaut 600)")
    parser.add_argument("--universes", type=int, nargs="+", default=[0, 1, 2, 3], help="univers Art-Net (defaut 0 1 2 3)")
    parser.add_argument("--fw1834", action="store_true", help="en-tete de courant FW1834/TM1814 sur les canaux 1-8 (boitier en mode WS2811)")
    parser.add_argument("--current", type=int, default=31, help="reglage de courant FW1834, 0 a 63 (defaut 31)")
    args = parser.parse_args()

    level = round(max(0.0, min(100.0, args.level)) * 255 / 100)
    header = fw1834_header(max(0, min(63, args.current))) if args.fw1834 else b""
    local_ip = local_ip_towards(args.ip)

    sock = socket.socket(socket.AF_INET, socket.SOCK_DGRAM)
    try:
        sock.bind((local_ip, ARTNET_PORT))
    except OSError:
        sock.bind((local_ip, 0))  # 6454 already taken (the app is running?): any port
    sock.setblocking(False)

    print(f"{local_ip} -> {args.ip}  univers {args.universes}  niveau {args.level:g} %  pendant {args.seconds:g} s  (Ctrl+C pour arreter)")
    if header:
        print(f"mode FW1834 : en-tete {header.hex(' ')} sur les canaux 1-8, boitier a mettre en WS2811")

    sequence, next_poll, seen_nodes = 1, 0.0, set()
    lit = header + bytes([level] * (512 - len(header)))
    dark = header + bytes(512 - len(header))
    end = time.time() + args.seconds

    def send_all(data: bytes) -> None:
        nonlocal sequence
        for universe in args.universes:
            sock.sendto(art_dmx(universe, sequence, data), (args.ip, ARTNET_PORT))
        sequence = sequence % 255 + 1

    try:
        while time.time() < end:
            if time.time() >= next_poll:
                sock.sendto(ART_POLL, (args.ip, ARTNET_PORT))
                next_poll = time.time() + 2
            send_all(lit)
            while True:
                try:
                    reply, (sender, _) = sock.recvfrom(2048)
                except (BlockingIOError, ConnectionResetError):
                    break
                if reply[8:10] == b"\x00\x21" and sender not in seen_nodes:
                    seen_nodes.add(sender)
                    print(f"le boitier repond : {sender} {describe_reply(reply)}")
            time.sleep(1 / 30)
    except KeyboardInterrupt:
        pass
    finally:
        for _ in range(10):
            send_all(dark)
            time.sleep(1 / 30)
        print("arrete, tout remis a 0")
        if not seen_nodes:
            print("aucune reponse du boitier : verifie qu'il est en mode Art-Net (pas FILE:xxx)")


if __name__ == "__main__":
    main()
