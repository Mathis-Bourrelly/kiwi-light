"""Forwards OBS Studio scene changes to Kiwi Light as OSC messages.

Kiwi Light doesn't talk to OBS directly (OBS has no native OSC support) — this
bridge sits in between: it connects to OBS's built-in obs-websocket server,
listens for scene changes, and re-sends each one as an OSC `/scene` message
that Kiwi Light's built-in OSC listener understands (see engine.rs OSC_PORT).

Setup:
  1. pip install obsws-python python-osc
  2. In OBS: Tools > obs-websocket Settings > note the port and password
     (or disable authentication for local-only use).
  3. Fill in OBS_PASSWORD below (or set the OBS_WEBSOCKET_PASSWORD env var).
  4. Name your Kiwi Light cues exactly like your OBS scenes (case-insensitive)
     so `/scene "SceneName"` finds the right one.
  5. Run: python obs_to_osc_bridge.py
"""

import os
import time

import obsws_python as obs
from pythonosc.udp_client import SimpleUDPClient

OBS_HOST = "localhost"
OBS_PORT = 4455
OBS_PASSWORD = os.environ.get("OBS_WEBSOCKET_PASSWORD", "")

KIWI_LIGHT_HOST = "127.0.0.1"
KIWI_LIGHT_OSC_PORT = 9000

osc_client = SimpleUDPClient(KIWI_LIGHT_HOST, KIWI_LIGHT_OSC_PORT)


def on_current_program_scene_changed(data):
    scene_name = data.scene_name
    print(f"OBS scene -> {scene_name!r}, forwarding as /scene to Kiwi Light")
    osc_client.send_message("/scene", scene_name)


def main():
    print(f"Connecting to obs-websocket at {OBS_HOST}:{OBS_PORT} ...")
    client = obs.EventClient(host=OBS_HOST, port=OBS_PORT, password=OBS_PASSWORD)
    client.callback.register(on_current_program_scene_changed)
    print(f"Connected. Forwarding scene changes to Kiwi Light on {KIWI_LIGHT_HOST}:{KIWI_LIGHT_OSC_PORT}.")
    print("Press Ctrl+C to stop.")

    try:
        while True:
            time.sleep(1)
    except KeyboardInterrupt:
        print("\nStopping.")


if __name__ == "__main__":
    main()
