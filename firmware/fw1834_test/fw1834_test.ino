// FW1834 / TM1814 bench test for an Arduino Nano (ATmega328P, 16 MHz).
//
// Drives one bar directly, without the Art-Net controller, to tell whether
// the bars light at all with their chip's own protocol. Each frame is the
// 8-byte current setting (4 bytes, then the same 4 inverted) followed by one
// W, R, G, B quadruplet per pixel.
//
// Which polarity these chips expect is not known, so the sketch switches
// between the two every 5 s:
//   built-in LED "L" off -> normal polarity (line idles low, like WS2811)
//   built-in LED "L" on  -> inverted polarity (line idles high)
// The serial monitor (115200 baud) prints the same.
//
// Wiring: D6 -> 330 ohm resistor -> bar data (green wire)
//         Nano GND -> bar GND (black wire)
// The bar keeps its 24 V from its own supply. Never bring 24 V to the Nano;
// the Nano is powered by USB.

const uint8_t DATA_BIT = 6;          // D6 is bit 6 of PORTD
const uint8_t PIXELS = 10;           // one bar
const uint8_t CURRENT = 0x1F;        // FW1834 current setting, 0..63
const uint8_t LEVEL = 120;           // 0..255, same on W, R, G and B
const unsigned long PHASE_MS = 5000; // time spent on each polarity

uint8_t frame[8 + PIXELS * 4];

// One bit takes 20 cycles at 16 MHz (1.25 us). The line goes active, then
// falls back after about 6 cycles (375 ns) for a 0 or 12 cycles (750 ns)
// for a 1. The bit test (sbrs + out) costs 2 cycles whichever way it goes.
#define SEND_BIT(n)                     \
  PORTD = active;                       \
  __builtin_avr_delay_cycles(4);        \
  if (!(b & (1 << (n)))) PORTD = idle;  \
  __builtin_avr_delay_cycles(5);        \
  PORTD = idle;                         \
  __builtin_avr_delay_cycles(7);

uint8_t idleLevel(bool inverted) {
  const uint8_t mask = 1 << DATA_BIT;
  return inverted ? (PORTD | mask) : (PORTD & ~mask);
}

void sendFrame(bool inverted) {
  const uint8_t idle = idleLevel(inverted);
  const uint8_t active = idle ^ (1 << DATA_BIT);
  const uint8_t sreg = SREG;
  cli();
  for (uint8_t i = 0; i < sizeof(frame); i++) {
    const uint8_t b = frame[i];
    SEND_BIT(7) SEND_BIT(6) SEND_BIT(5) SEND_BIT(4)
    SEND_BIT(3) SEND_BIT(2) SEND_BIT(1) SEND_BIT(0)
  }
  SREG = sreg;
  delayMicroseconds(500);  // the line rests idle so the chips latch
}

void setup() {
  pinMode(6, OUTPUT);
  pinMode(LED_BUILTIN, OUTPUT);
  Serial.begin(115200);

  for (uint8_t i = 0; i < 4; i++) {
    frame[i] = CURRENT & 0x3F;
    frame[i + 4] = ~frame[i];
  }
  for (uint8_t i = 8; i < sizeof(frame); i++) frame[i] = LEVEL;

  Serial.println(F("FW1834 test: polarity switches every 5 s"));
}

void loop() {
  static int8_t current = -1;
  const bool inverted = (millis() / PHASE_MS) % 2;

  if (current != inverted) {
    current = inverted;
    PORTD = idleLevel(inverted);
    delay(2);  // a long idle before the first frame of this polarity
    digitalWrite(LED_BUILTIN, inverted ? HIGH : LOW);
    Serial.println(inverted ? F("polarite INVERSEE (LED L allumee)")
                            : F("polarite NORMALE (LED L eteinte)"));
  }

  sendFrame(inverted);
  delay(20);
}
