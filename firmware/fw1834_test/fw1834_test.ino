// FW1834 bench test for an Arduino Nano.
//
// Drives one bar directly, without the Art-Net controller, to tell whether
// the bars light at all. The FW1834 takes the SK6812 RGBW protocol (800 kHz,
// no header); on the Ledsune bars the bytes go R G B W, which a fresh bar
// confirmed. This uses the Adafruit NeoPixel library rather than hand-written
// timing.
// Install it once from the Arduino IDE: Tools > Manage Libraries >
// "Adafruit NeoPixel".
//
// The whole bar steps through red, green, blue, white and all four together,
// one second each; the built-in LED "L" toggles on each step, and the serial
// monitor (115200 baud) names the colour being sent.
//
// Frames are sent back to back rather than once per step: a single frame
// lasts 0.4 ms, which a multimeter cannot see, while a continuous stream
// reads as roughly 1 V on D6 and on the data pad.
//
// Wiring: D6 -> 330 ohm resistor -> bar data (green wire)
//         Nano GND -> bar GND (black wire)
// The bar keeps its 24 V from its own supply. Never bring 24 V to the Nano;
// the Nano is powered by USB.

#include <Adafruit_NeoPixel.h>

const uint8_t DATA_PIN = 6;
// Enough for 10 chained bars of 10 pixels. Each bar keeps the first pixels it
// receives and passes the rest on, so a shorter chain just drops the excess.
const uint16_t PIXELS = 100;
const uint8_t LEVEL = 120;   // 0..255

Adafruit_NeoPixel bar(PIXELS, DATA_PIN, NEO_RGBW + NEO_KHZ800);

struct Step {
  const char *name;
  uint8_t r, g, b, w;
};

const Step STEPS[] = {
  {"rouge", LEVEL, 0, 0, 0},
  {"vert", 0, LEVEL, 0, 0},
  {"bleu", 0, 0, LEVEL, 0},
  {"blanc (W)", 0, 0, 0, LEVEL},
  {"tout", LEVEL, LEVEL, LEVEL, LEVEL},
};

void setup() {
  pinMode(LED_BUILTIN, OUTPUT);
  Serial.begin(115200);
  bar.begin();
  bar.show();
  Serial.println(F("FW1834 test: rouge, vert, bleu, blanc, tout - 1 s chacun"));
}

void loop() {
  static int8_t shown = -1;
  const uint8_t count = sizeof(STEPS) / sizeof(STEPS[0]);
  const uint8_t step = (millis() / 1000) % count;
  const Step &s = STEPS[step];

  if (step != shown) {
    shown = step;
    digitalWrite(LED_BUILTIN, step % 2 ? HIGH : LOW);
    Serial.println(s.name);
  }

  bar.fill(bar.Color(s.r, s.g, s.b, s.w));
  bar.show();
}
