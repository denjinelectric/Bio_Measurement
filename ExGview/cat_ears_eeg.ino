#include <Arduino.h>
#include <hardware/adc.h>
#include <math.h>
#include <stdint.h>
#include <stdlib.h>
#include <string.h>

// Hardware Pinout (Seeed XIAO RP2350 on cat_ears PCB)
// D0  (GPIO26, ADC0): CH1 analog output (J1 -> U1/IC1/U2B)
// D1  (GPIO27, ADC1): CH2 analog output (J2 -> U4/IC1/U5A)
// D8  (GPIO2):  Settling SW2 -> R37 -> U7 (TLP175A) CH1 DC servo (HIGH = normal EEG, LOW = fast-settle)
// D9  (GPIO4):  Settling SW1 -> R38 -> U8 (TLP175A) CH2 DC servo (HIGH = normal EEG, LOW = fast-settle)
// D10 (GPIO3):  J3 digital output (kept LOW)
// D7  (GPIO1):  J4 digital output (kept LOW)
// LED_BUILTIN (GPIO25): active-LOW
static const uint8_t PIN_SETTLE_CH1 = D8;
static const uint8_t PIN_SETTLE_CH2 = D9;
static const uint8_t PIN_AUX_J3 = D10;
static const uint8_t PIN_AUX_J4 = D7;

static const uint8_t ADC_CH1_INPUT = 0;  // GPIO26 (D0)
static const uint8_t ADC_CH2_INPUT = 1;  // GPIO27 (D1)
static const uint8_t ADC_CH1_GPIO = 26;
static const uint8_t ADC_CH2_GPIO = 27;

// AFE constants
static constexpr float VREF_V = 3.300f;
static constexpr float GNDREF_V = 1.650f;
static constexpr float ADC_MAX_COUNT = 4095.0f;
static constexpr float QSCALE = 16.0f;
static constexpr float AFE_GAIN = (13.0f / 3.0f) * 100.0f;  // 433.3333 V/V

// Saturation & settle timing thresholds
static constexpr uint16_t SAT_RAW_LOW = 120;      // out of 4095 (~0.097 V)
static constexpr uint16_t SAT_RAW_HIGH = 3975;    // out of 4095 (~3.203 V)
static constexpr uint16_t SAT_Q4_LOW = 1600;      // ~100 * 16
static constexpr uint16_t SAT_Q4_HIGH = 63920;    // ~3995 * 16
static constexpr uint32_t SETTLE_BOOT_MS = 300;
static constexpr uint32_t SETTLE_PULSE_MS = 500;
static constexpr uint32_t AUTO_SAT_HOLD_MS = 1500;
static constexpr uint32_t AUTO_COOLDOWN_MS = 3000;

// High-speed one-shot capture buffer
static constexpr size_t CAP_LEN = 4096;
static uint16_t cap_buf[CAP_LEN];
static const char HEX_CHARS[] = "0123456789ABCDEF";

// Decimation modes & Core 1 -> Core 0 SPSC ring buffer
enum DecimMode : uint8_t {
  DECIM_2CH = 0,
  DECIM_CH1_500K = 1,
  DECIM_CH2_500K = 2,
  DECIM_BURST = 3,
};

struct DecimSample {
  uint16_t ch1_q4;
  uint16_t ch2_q4;
};

static constexpr uint8_t DECIM_RB_MASK = 31u;
static DecimSample decim_rb[32];
static volatile uint32_t rb_head = 0;
static volatile uint32_t rb_tail = 0;

static volatile DecimMode decim_mode = DECIM_2CH;
static volatile bool adc_hw_ready = false;
static volatile bool adc_pause_req = false;
static volatile bool adc_paused_ack = false;
static volatile bool adc_reset_req = false;
static bool core1_adc_stopped = false;
static float hann_w[160];

// Sampling & state
static uint16_t sample_rate_hz = 250;
static uint32_t sample_period_us = 4000;
static uint8_t oversample_count = 32;  // 1 or 32 (used in DECIM_BURST)
static uint32_t next_sample_us = 0;
static uint32_t sample_seq = 0;

static bool auto_settle_enabled = false;
static bool test_mode = false;
static bool plotter_mode = false;

static bool hold_ch1 = false;
static bool hold_ch2 = false;
static bool ch1_settling = false;
static bool ch2_settling = false;
static uint32_t settle_ch1_until_ms = 0;
static uint32_t settle_ch2_until_ms = 0;

static uint32_t ch1_sat_start_ms = 0;
static uint32_t ch2_sat_start_ms = 0;
static bool ch1_sat_active = false;
static bool ch2_sat_active = false;
static uint32_t ch1_last_auto_ms = 0;
static uint32_t ch2_last_auto_ms = 0;

static uint32_t last_led_toggle_ms = 0;
static bool led_state = false;

enum LedMode : uint8_t {
  LED_OFF = 0,
  LED_DIM = 1,
  LED_BLINK = 2,
};
static LedMode led_mode = LED_OFF;

static char cmd_buf[64];
static size_t cmd_len = 0;

static void applySettlePins() {
  // TLP175A is Normally-Open (1a): HIGH conducts (~1/800 feedback, normal EEG),
  // LOW opens (1/1 feedback, fast DC-servo settling).
  const bool fast_ch1 = hold_ch1 || ch1_settling;
  const bool fast_ch2 = hold_ch2 || ch2_settling;
  digitalWrite(PIN_SETTLE_CH1, fast_ch1 ? LOW : HIGH);
  digitalWrite(PIN_SETTLE_CH2, fast_ch2 ? LOW : HIGH);
}

static void startSettle(bool ch1, bool ch2, uint32_t duration_ms) {
  const uint32_t now_ms = millis();
  if (ch1) {
    ch1_settling = true;
    settle_ch1_until_ms = now_ms + duration_ms;
    ch1_sat_active = false;
  }
  if (ch2) {
    ch2_settling = true;
    settle_ch2_until_ms = now_ms + duration_ms;
    ch2_sat_active = false;
  }
  applySettlePins();
}

static void updateSettleOutputs(uint32_t now_ms) {
  bool changed = false;
  if (ch1_settling && (int32_t)(now_ms - settle_ch1_until_ms) >= 0) {
    ch1_settling = false;
    changed = true;
  }
  if (ch2_settling && (int32_t)(now_ms - settle_ch2_until_ms) >= 0) {
    ch2_settling = false;
    changed = true;
  }
  if (changed) {
    applySettlePins();
  }
}

static uint16_t readChannelQ4(uint8_t adc_input) {
  adc_select_input(adc_input);
  // Discard 2 dummy reads to avoid mux S&H crosstalk
  (void)adc_read();
  (void)adc_read();

  if (oversample_count <= 1) {
    return static_cast<uint16_t>(adc_read() << 4);
  }

  uint32_t sum = 0;
  for (uint8_t i = 0; i < 32; ++i) {
    sum += adc_read();
  }
  // 32 * 12-bit -> divide by 2 for Q4 (16 * 12-bit_count, range 0..65520)
  return static_cast<uint16_t>((sum + 1u) >> 1);
}

static void buildHannWeights(uint16_t n_taps) {
  float sum = 0.0f;
  for (uint16_t i = 0; i < n_taps; ++i) {
    const float phase = 2.0f * 3.14159265f * (static_cast<float>(i) + 0.5f) / static_cast<float>(n_taps);
    const float w = 0.5f * (1.0f - cosf(phase));
    hann_w[i] = w;
    sum += w;
  }
  const float inv_sum = (sum > 0.0f) ? (1.0f / sum) : 1.0f;
  for (uint16_t i = 0; i < n_taps; ++i) {
    hann_w[i] *= inv_sum;
  }
}

static inline uint16_t rawMeanToQ4(float mean_raw) {
  const long val = lroundf(mean_raw * QSCALE);
  return static_cast<uint16_t>(constrain(val, 0L, 65520L));
}

static inline void pushDecimSample(uint16_t ch1_q4, uint16_t ch2_q4) {
  const uint32_t h = rb_head;
  const uint32_t t = rb_tail;
  if ((uint32_t)(h - t) >= 32u) {
    return;
  }
  decim_rb[h & DECIM_RB_MASK].ch1_q4 = ch1_q4;
  decim_rb[h & DECIM_RB_MASK].ch2_q4 = ch2_q4;
  __dmb();
  rb_head = h + 1u;
}

static inline bool popDecimSample(DecimSample* out) {
  const uint32_t t = rb_tail;
  const uint32_t h = rb_head;
  if (h == t) {
    return false;
  }
  __dmb();
  *out = decim_rb[t & DECIM_RB_MASK];
  __dmb();
  rb_tail = t + 1u;
  return true;
}

static void pauseCore1Adc() {
  adc_pause_req = true;
  __dmb();
  const uint32_t t0 = millis();
  while (!adc_paused_ack && (uint32_t)(millis() - t0) < 50u) {
    tight_loop_contents();
  }
}

static void resumeCore1Adc() {
  rb_tail = rb_head;
  adc_reset_req = true;
  __dmb();
  adc_pause_req = false;
  __dmb();
}

static void stopAdcFifo() {
  adc_run(false);
  adc_fifo_drain();
  adc_set_clkdiv(0.0f);
  adc_fifo_setup(false, false, 1, false, false);
}

static uint16_t adcFifoGetTimeout(uint32_t timeout_us) {
  const uint32_t t0 = micros();
  while (adc_fifo_is_empty()) {
    if ((uint32_t)(micros() - t0) >= timeout_us) {
      return 2048u;
    }
    tight_loop_contents();
  }
  return adc_fifo_get() & 0x0FFFu;
}

static void runHighSpeedCapture(uint8_t ch_num, uint32_t target_hz) {
  pauseCore1Adc();
  const uint8_t adc_input = (ch_num == 2) ? ADC_CH2_INPUT : ADC_CH1_INPUT;
  if (target_hz < 1000u) {
    target_hz = 20000u;
  } else if (target_hz > 500000u) {
    target_hz = 500000u;
  }

  const float clkdiv = (target_hz >= 500000u)
                           ? 0.0f
                           : (48000000.0f / static_cast<float>(target_hz) - 1.0f);
  const uint32_t actual_hz = (clkdiv <= 0.0f)
                                 ? 500000u
                                 : static_cast<uint32_t>(48000000.0f / (clkdiv + 1.0f) + 0.5f);

  adc_run(false);
  adc_fifo_drain();
  adc_set_round_robin(0);
  adc_select_input(adc_input);
  adc_fifo_setup(true, false, 1, false, false);
  adc_set_clkdiv(clkdiv);
  adc_run(true);

  // Discard 4 initial FIFO conversions after starting free-running mode
  for (int i = 0; i < 4; ++i) {
    (void)adcFifoGetTimeout(200000u);
  }
  for (size_t i = 0; i < CAP_LEN; ++i) {
    cap_buf[i] = adcFifoGetTimeout(200000u);
  }

  adc_run(false);
  adc_fifo_drain();
  adc_set_clkdiv(0.0f);
  adc_fifo_setup(false, false, 1, false, false);

  Serial.print(F("#CAP_BEGIN,ch="));
  Serial.print(ch_num);
  Serial.print(F(",fs="));
  Serial.print(actual_hz);
  Serial.print(F(",n="));
  Serial.print(CAP_LEN);
  Serial.print(F(",h1="));
  Serial.print(hold_ch1 ? 1 : 0);
  Serial.print(F(",h2="));
  Serial.print(hold_ch2 ? 1 : 0);
  Serial.println(F(",normal_pin=HIGH,pins=D8_D9"));

  // Stream 64 lines x 64 samples (3 hex chars per 12-bit sample)
  char line[10 + 64 * 3 + 2];
  memcpy(line, "#CAP_DATA,", 10);
  for (size_t base = 0; base < CAP_LEN; base += 64) {
    size_t pos = 10;
    for (size_t j = 0; j < 64; ++j) {
      const uint16_t v = cap_buf[base + j] & 0x0FFFu;
      line[pos++] = HEX_CHARS[(v >> 8) & 0x0F];
      line[pos++] = HEX_CHARS[(v >> 4) & 0x0F];
      line[pos++] = HEX_CHARS[v & 0x0F];
    }
    line[pos] = '\0';
    Serial.println(line);
  }

  Serial.println(F("#CAP_END"));
  Serial.flush();

  // Reset live sampling phase and resume Core 1 decimation after capture
  next_sample_us = micros() + sample_period_us;
  resumeCore1Adc();
}

static void updateAutoSettle(uint16_t ch1_q4, uint16_t ch2_q4, uint32_t now_ms) {
  if (!auto_settle_enabled || test_mode) {
    ch1_sat_active = false;
    ch2_sat_active = false;
    return;
  }

  const uint16_t raw1 = ch1_q4 >> 4;
  const uint16_t raw2 = ch2_q4 >> 4;

  if (!ch1_settling && !hold_ch1) {
    if (raw1 < SAT_RAW_LOW || raw1 > SAT_RAW_HIGH) {
      if (!ch1_sat_active) {
        ch1_sat_active = true;
        ch1_sat_start_ms = now_ms;
      } else if ((uint32_t)(now_ms - ch1_sat_start_ms) >= AUTO_SAT_HOLD_MS &&
                 (uint32_t)(now_ms - ch1_last_auto_ms) >= AUTO_COOLDOWN_MS) {
        ch1_last_auto_ms = now_ms;
        startSettle(true, false, SETTLE_PULSE_MS);
      }
    } else {
      ch1_sat_active = false;
    }
  }

  if (!ch2_settling && !hold_ch2) {
    if (raw2 < SAT_RAW_LOW || raw2 > SAT_RAW_HIGH) {
      if (!ch2_sat_active) {
        ch2_sat_active = true;
        ch2_sat_start_ms = now_ms;
      } else if ((uint32_t)(now_ms - ch2_sat_start_ms) >= AUTO_SAT_HOLD_MS &&
                 (uint32_t)(now_ms - ch2_last_auto_ms) >= AUTO_COOLDOWN_MS) {
        ch2_last_auto_ms = now_ms;
        startSettle(false, true, SETTLE_PULSE_MS);
      }
    } else {
      ch2_sat_active = false;
    }
  }
}

static void sendInfo() {
  Serial.print(F("#INFO,board=cat_ears_xiao_rp2350,fs="));
  Serial.print(sample_rate_hz);
  Serial.print(F(",osr="));
  Serial.print(oversample_count);
  Serial.print(F(",vref=3.300,gain=433.33,qscale=16,auto="));
  Serial.print(auto_settle_enabled ? 1 : 0);
  Serial.print(F(",test="));
  Serial.print(test_mode ? 1 : 0);
  Serial.print(F(",h1="));
  Serial.print(hold_ch1 ? 1 : 0);
  Serial.print(F(",h2="));
  Serial.print(hold_ch2 ? 1 : 0);
  Serial.print(F(",led="));
  Serial.print(static_cast<int>(led_mode));
  Serial.print(F(",decim="));
  switch (decim_mode) {
    case DECIM_2CH: Serial.print(F("2ch")); break;
    case DECIM_CH1_500K: Serial.print(F("ch1_500k")); break;
    case DECIM_CH2_500K: Serial.print(F("ch2_500k")); break;
    case DECIM_BURST: Serial.print(F("burst")); break;
  }
  Serial.println(F(",normal_pin=HIGH,pins=D8_D9"));
}

static void processCommand(const char* raw_cmd) {
  char cmd[64];
  size_t out = 0;
  for (size_t i = 0; raw_cmd[i] != '\0' && out < sizeof(cmd) - 1; ++i) {
    char c = raw_cmd[i];
    if (c == ' ' || c == '\t' || c == '\r' || c == '\n') {
      continue;
    }
    if (c >= 'a' && c <= 'z') {
      c = static_cast<char>(c - ('a' - 'A'));
    }
    cmd[out++] = c;
  }
  cmd[out] = '\0';

  if (out == 0) {
    return;
  }

  if (strcmp(cmd, "I") == 0) {
    sendInfo();
  } else if (strcmp(cmd, "S") == 0) {
    startSettle(true, true, SETTLE_PULSE_MS);
    Serial.println(F("#ACK,SETTLE,BOTH"));
  } else if (strcmp(cmd, "S1") == 0) {
    startSettle(true, false, SETTLE_PULSE_MS);
    Serial.println(F("#ACK,SETTLE,CH1"));
  } else if (strcmp(cmd, "S2") == 0) {
    startSettle(false, true, SETTLE_PULSE_MS);
    Serial.println(F("#ACK,SETTLE,CH2"));
  } else if (strcmp(cmd, "H1") == 0) {
    hold_ch1 = true;
    hold_ch2 = true;
    applySettlePins();
    Serial.println(F("#ACK,HOLD,BOTH,1"));
  } else if (strcmp(cmd, "H0") == 0) {
    hold_ch1 = false;
    hold_ch2 = false;
    applySettlePins();
    Serial.println(F("#ACK,HOLD,BOTH,0"));
  } else if (strcmp(cmd, "H11") == 0) {
    hold_ch1 = true;
    applySettlePins();
    Serial.println(F("#ACK,HOLD,CH1,1"));
  } else if (strcmp(cmd, "H10") == 0) {
    hold_ch1 = false;
    applySettlePins();
    Serial.println(F("#ACK,HOLD,CH1,0"));
  } else if (strcmp(cmd, "H21") == 0) {
    hold_ch2 = true;
    applySettlePins();
    Serial.println(F("#ACK,HOLD,CH2,1"));
  } else if (strcmp(cmd, "H20") == 0) {
    hold_ch2 = false;
    applySettlePins();
    Serial.println(F("#ACK,HOLD,CH2,0"));
  } else if (strcmp(cmd, "O1") == 0) {
    oversample_count = 1;
    Serial.println(F("#ACK,OSR,1"));
  } else if (strcmp(cmd, "O32") == 0) {
    oversample_count = 32;
    Serial.println(F("#ACK,OSR,32"));
  } else if (strcmp(cmd, "A1") == 0) {
    auto_settle_enabled = true;
    Serial.println(F("#ACK,AUTO,1"));
  } else if (strcmp(cmd, "A0") == 0) {
    auto_settle_enabled = false;
    ch1_sat_active = false;
    ch2_sat_active = false;
    Serial.println(F("#ACK,AUTO,0"));
  } else if (strcmp(cmd, "R250") == 0) {
    pauseCore1Adc();
    sample_rate_hz = 250;
    sample_period_us = 4000;
    next_sample_us = micros() + sample_period_us;
    resumeCore1Adc();
    Serial.println(F("#ACK,RATE,250"));
  } else if (strcmp(cmd, "R500") == 0) {
    pauseCore1Adc();
    sample_rate_hz = 500;
    sample_period_us = 2000;
    next_sample_us = micros() + sample_period_us;
    resumeCore1Adc();
    Serial.println(F("#ACK,RATE,500"));
  } else if (strcmp(cmd, "R1000") == 0) {
    pauseCore1Adc();
    sample_rate_hz = 1000;
    sample_period_us = 1000;
    next_sample_us = micros() + sample_period_us;
    resumeCore1Adc();
    Serial.println(F("#ACK,RATE,1000"));
  } else if (strcmp(cmd, "D0") == 0) {
    pauseCore1Adc();
    decim_mode = DECIM_2CH;
    next_sample_us = micros() + sample_period_us;
    resumeCore1Adc();
    Serial.println(F("#ACK,DECIM,2CH"));
  } else if (strcmp(cmd, "D1") == 0) {
    pauseCore1Adc();
    decim_mode = DECIM_CH1_500K;
    next_sample_us = micros() + sample_period_us;
    resumeCore1Adc();
    Serial.println(F("#ACK,DECIM,CH1_500K"));
  } else if (strcmp(cmd, "D2") == 0) {
    pauseCore1Adc();
    decim_mode = DECIM_CH2_500K;
    next_sample_us = micros() + sample_period_us;
    resumeCore1Adc();
    Serial.println(F("#ACK,DECIM,CH2_500K"));
  } else if (strcmp(cmd, "DB") == 0) {
    pauseCore1Adc();
    decim_mode = DECIM_BURST;
    next_sample_us = micros() + sample_period_us;
    resumeCore1Adc();
    Serial.println(F("#ACK,DECIM,BURST"));
  } else if (strcmp(cmd, "M1") == 0) {
    test_mode = true;
    Serial.println(F("#ACK,TEST,1"));
  } else if (strcmp(cmd, "M0") == 0) {
    test_mode = false;
    Serial.println(F("#ACK,TEST,0"));
  } else if (strcmp(cmd, "P1") == 0) {
    plotter_mode = true;
    Serial.println(F("#ACK,PLOTTER,1"));
  } else if (strcmp(cmd, "P0") == 0) {
    plotter_mode = false;
    Serial.println(F("#ACK,PLOTTER,0"));
  } else if (strcmp(cmd, "L0") == 0) {
    led_mode = LED_OFF;
    applyLedMode();
    Serial.println(F("#ACK,LED,0"));
  } else if (strcmp(cmd, "L1") == 0) {
    led_mode = LED_DIM;
    applyLedMode();
    Serial.println(F("#ACK,LED,1"));
  } else if (strcmp(cmd, "L2") == 0) {
    led_mode = LED_BLINK;
    applyLedMode();
    Serial.println(F("#ACK,LED,2"));
  } else if (cmd[0] == 'C' && (cmd[1] == '1' || cmd[1] == '2') && cmd[2] == ',') {
    const uint8_t ch_num = (cmd[1] == '2') ? 2u : 1u;
    const long ksps = strtol(cmd + 3, nullptr, 10);
    uint32_t target_hz = 100000u;
    if (ksps == 20) {
      target_hz = 20000u;
    } else if (ksps == 100) {
      target_hz = 100000u;
    } else if (ksps == 500) {
      target_hz = 500000u;
    } else if (ksps >= 1 && ksps <= 500) {
      target_hz = static_cast<uint32_t>(ksps) * 1000u;
    }
    runHighSpeedCapture(ch_num, target_hz);
  }
}

static void pollSerialCommands() {
  while (Serial.available() > 0) {
    const int ch = Serial.read();
    if (ch < 0) {
      break;
    }
    if (ch == '\n' || ch == '\r') {
      if (cmd_len > 0) {
        cmd_buf[cmd_len] = '\0';
        processCommand(cmd_buf);
        cmd_len = 0;
      }
    } else if (cmd_len < sizeof(cmd_buf) - 1) {
      cmd_buf[cmd_len++] = static_cast<char>(ch);
    }
  }
}

static void applyLedMode() {
  if (led_mode == LED_OFF) {
    pinMode(LED_BUILTIN, OUTPUT);
    digitalWrite(LED_BUILTIN, HIGH);
  } else if (led_mode == LED_DIM) {
    analogWriteFreq(20000);
    analogWriteRange(255);
    analogWrite(LED_BUILTIN, (hold_ch1 || hold_ch2 || ch1_settling || ch2_settling) ? 248 : 254);
  } else {
    pinMode(LED_BUILTIN, OUTPUT);
    digitalWrite(LED_BUILTIN, led_state ? LOW : HIGH);
  }
}

static void updateLed(uint32_t now_ms) {
  if (led_mode == LED_OFF) {
    return;
  }
  const bool settling_now = (hold_ch1 || hold_ch2 || ch1_settling || ch2_settling);
  if (led_mode == LED_DIM) {
    analogWrite(LED_BUILTIN, settling_now ? 248 : 254);
    return;
  }
  if (settling_now) {
    // Active-LOW LED held ON while settling photorelay is active
    digitalWrite(LED_BUILTIN, LOW);
    return;
  }
  if ((uint32_t)(now_ms - last_led_toggle_ms) >= 500) {
    last_led_toggle_ms = now_ms;
    led_state = !led_state;
    digitalWrite(LED_BUILTIN, led_state ? LOW : HIGH);
  }
}

void setup() {
  pinMode(PIN_SETTLE_CH1, OUTPUT);
  pinMode(PIN_SETTLE_CH2, OUTPUT);
  pinMode(PIN_AUX_J3, OUTPUT);
  pinMode(PIN_AUX_J4, OUTPUT);
  applyLedMode();

  digitalWrite(PIN_SETTLE_CH1, LOW);
  digitalWrite(PIN_SETTLE_CH2, LOW);
  digitalWrite(PIN_AUX_J3, LOW);
  digitalWrite(PIN_AUX_J4, LOW);

  Serial.begin(115200);

  adc_init();
  adc_gpio_init(ADC_CH1_GPIO);
  adc_gpio_init(ADC_CH2_GPIO);

  // Initial fast-settle pulse so DC servo stabilizes right at power-on
  startSettle(true, true, SETTLE_BOOT_MS);

  next_sample_us = micros() + sample_period_us;
  last_led_toggle_ms = millis();

  adc_pause_req = false;
  adc_reset_req = true;
  __dmb();
  adc_hw_ready = true;
  __dmb();
}

void setup1() {
  while (!adc_hw_ready) {
    tight_loop_contents();
  }
}

void loop1() {
  if (!adc_hw_ready || adc_pause_req || decim_mode == DECIM_BURST) {
    if (!core1_adc_stopped) {
      stopAdcFifo();
      core1_adc_stopped = true;
    }
    if (!adc_paused_ack) {
      adc_paused_ack = true;
      __dmb();
    }
    delayMicroseconds(100);
    return;
  }

  core1_adc_stopped = false;
  adc_paused_ack = false;
  adc_reset_req = false;
  __dmb();

  const DecimMode mode = decim_mode;
  const uint16_t fs_hz = sample_rate_hz;
  const uint32_t frame_us = sample_period_us;
  stopAdcFifo();

  if (mode == DECIM_2CH) {
    const uint16_t half = (fs_hz == 1000u) ? 16u : ((fs_hz == 500u) ? 32u : 64u);
    const uint16_t n_taps = static_cast<uint16_t>(half * 2u);
    buildHannWeights(n_taps);

    float acc1_a = 0.0f, acc1_b = 0.0f;
    float acc2_a = 0.0f, acc2_b = 0.0f;
    uint16_t slot_idx = 0;
    uint16_t sub_idx = 0;
    bool primed = false;
    uint32_t period_start_us = micros();

    while (!adc_pause_req && !adc_reset_req && decim_mode == DECIM_2CH) {
      const uint32_t target_us = period_start_us + ((static_cast<uint32_t>(sub_idx) * 125u) >> 1);
      while ((int32_t)(micros() - target_us) < 0) {
        if (adc_pause_req || adc_reset_req) {
          return;
        }
      }
      const uint32_t now_us = micros();
      if ((uint32_t)(now_us - target_us) > frame_us * 4u) {
        period_start_us = now_us;
        sub_idx = 0;
      }

      adc_select_input(ADC_CH1_INPUT);
      (void)adc_read();
      (void)adc_read();
      uint32_t sum1 = 0;
      for (uint8_t k = 0; k < 6; ++k) {
        sum1 += adc_read();
      }

      adc_select_input(ADC_CH2_INPUT);
      (void)adc_read();
      (void)adc_read();
      uint32_t sum2 = 0;
      for (uint8_t k = 0; k < 6; ++k) {
        sum2 += adc_read();
      }

      const float v1 = static_cast<float>(sum1) * (1.0f / 6.0f);
      const float v2 = static_cast<float>(sum2) * (1.0f / 6.0f);
      const uint16_t idx_b = static_cast<uint16_t>((slot_idx + half) % n_taps);
      const float wa = hann_w[slot_idx];
      const float wb = hann_w[idx_b];

      acc1_a += v1 * wa;
      acc1_b += v1 * wb;
      acc2_a += v2 * wa;
      acc2_b += v2 * wb;

      if (slot_idx == static_cast<uint16_t>(n_taps - 1u)) {
        pushDecimSample(rawMeanToQ4(acc1_a), rawMeanToQ4(acc2_a));
        acc1_a = 0.0f;
        acc2_a = 0.0f;
        primed = true;
      } else if (slot_idx == static_cast<uint16_t>(half - 1u)) {
        if (primed) {
          pushDecimSample(rawMeanToQ4(acc1_b), rawMeanToQ4(acc2_b));
        }
        acc1_b = 0.0f;
        acc2_b = 0.0f;
      }

      ++slot_idx;
      if (slot_idx >= n_taps) {
        slot_idx = 0;
      }
      ++sub_idx;
      if (sub_idx >= half) {
        sub_idx = 0;
        period_start_us += frame_us;
      }
    }
  } else if (mode == DECIM_CH1_500K || mode == DECIM_CH2_500K) {
    const bool is_ch2 = (mode == DECIM_CH2_500K);
    const uint8_t target_in = is_ch2 ? ADC_CH2_INPUT : ADC_CH1_INPUT;
    const uint16_t half = (fs_hz == 1000u) ? 20u : ((fs_hz == 500u) ? 40u : 80u);
    const uint16_t n_taps = static_cast<uint16_t>(half * 2u);
    buildHannWeights(n_taps);

    adc_set_round_robin(0);
    adc_select_input(target_in);
    adc_fifo_setup(true, false, 1, false, false);
    adc_set_clkdiv(0.0f);
    adc_run(true);
    for (int i = 0; i < 4; ++i) {
      (void)adc_fifo_get_blocking();
    }

    float acc_a = 0.0f, acc_b = 0.0f;
    uint16_t slot_idx = 0;
    bool primed = false;
    constexpr uint16_t MID_Q4 = 2048u << 4;

    while (!adc_pause_req && !adc_reset_req && decim_mode == mode) {
      uint32_t sum = 0;
      for (uint8_t k = 0; k < 25; ++k) {
        sum += (adc_fifo_get_blocking() & 0x0FFFu);
      }
      const float v = static_cast<float>(sum) * (1.0f / 25.0f);
      const uint16_t idx_b = static_cast<uint16_t>((slot_idx + half) % n_taps);
      const float wa = hann_w[slot_idx];
      const float wb = hann_w[idx_b];

      acc_a += v * wa;
      acc_b += v * wb;

      if (slot_idx == static_cast<uint16_t>(n_taps - 1u)) {
        const uint16_t q4 = rawMeanToQ4(acc_a);
        pushDecimSample(is_ch2 ? MID_Q4 : q4, is_ch2 ? q4 : MID_Q4);
        acc_a = 0.0f;
        primed = true;
      } else if (slot_idx == static_cast<uint16_t>(half - 1u)) {
        if (primed) {
          const uint16_t q4 = rawMeanToQ4(acc_b);
          pushDecimSample(is_ch2 ? MID_Q4 : q4, is_ch2 ? q4 : MID_Q4);
        }
        acc_b = 0.0f;
      }

      ++slot_idx;
      if (slot_idx >= n_taps) {
        slot_idx = 0;
      }
    }
    stopAdcFifo();
  }
}

void loop() {
  pollSerialCommands();

  const uint32_t now_ms = millis();
  updateSettleOutputs(now_ms);
  updateLed(now_ms);

  uint16_t ch1_q4 = 0;
  uint16_t ch2_q4 = 0;

  if (test_mode) {
    const uint32_t now_us = micros();
    if ((int32_t)(now_us - next_sample_us) < 0) {
      return;
    }
    if ((uint32_t)(now_us - next_sample_us) > sample_period_us * 4u) {
      next_sample_us = now_us + sample_period_us;
    } else {
      next_sample_us += sample_period_us;
    }
    // Synthetic 10 Hz (alpha ~40 uVpp) + 20 Hz (beta ~15 uVpp) around mid-scale
    const float t = static_cast<float>(sample_seq) / static_cast<float>(sample_rate_hz);
    constexpr float q4_per_uv = (AFE_GAIN * 1e-6f) * (ADC_MAX_COUNT * QSCALE / VREF_V);
    const float uv1 = 20.0f * sinf(2.0f * 3.14159265f * 10.0f * t) +
                      7.5f * sinf(2.0f * 3.14159265f * 20.0f * t);
    const float uv2 = 16.0f * sinf(2.0f * 3.14159265f * 11.0f * t + 0.7f) +
                      9.0f * sinf(2.0f * 3.14159265f * 20.0f * t);
    const float q4_mid = 2048.0f * QSCALE;
    ch1_q4 = static_cast<uint16_t>(constrain(lroundf(q4_mid - uv1 * q4_per_uv), 0L, 65520L));
    ch2_q4 = static_cast<uint16_t>(constrain(lroundf(q4_mid - uv2 * q4_per_uv), 0L, 65520L));
  } else if (decim_mode != DECIM_BURST) {
    DecimSample ds;
    if (!popDecimSample(&ds)) {
      return;
    }
    ch1_q4 = ds.ch1_q4;
    ch2_q4 = ds.ch2_q4;
    updateAutoSettle(ch1_q4, ch2_q4, now_ms);
  } else {
    const uint32_t now_us = micros();
    if ((int32_t)(now_us - next_sample_us) < 0) {
      return;
    }
    if ((uint32_t)(now_us - next_sample_us) > sample_period_us * 4u) {
      next_sample_us = now_us + sample_period_us;
    } else {
      next_sample_us += sample_period_us;
    }
    ch1_q4 = readChannelQ4(ADC_CH1_INPUT);
    ch2_q4 = readChannelQ4(ADC_CH2_INPUT);
    updateAutoSettle(ch1_q4, ch2_q4, now_ms);
  }

  uint8_t flags = 0;
  if (hold_ch1 || ch1_settling) flags |= 0x01;
  if (hold_ch2 || ch2_settling) flags |= 0x02;
  if (ch1_q4 < SAT_Q4_LOW || ch1_q4 > SAT_Q4_HIGH) flags |= 0x04;
  if (ch2_q4 < SAT_Q4_LOW || ch2_q4 > SAT_Q4_HIGH) flags |= 0x08;
  if (hold_ch1) flags |= 0x10;
  if (hold_ch2) flags |= 0x20;

  if (plotter_mode) {
    constexpr float q4_to_v = VREF_V / (ADC_MAX_COUNT * QSCALE);
    const float v1 = static_cast<float>(ch1_q4) * q4_to_v;
    const float v2 = static_cast<float>(ch2_q4) * q4_to_v;
    const float uv1 = -(v1 - GNDREF_V) / AFE_GAIN * 1e6f;
    const float uv2 = -(v2 - GNDREF_V) / AFE_GAIN * 1e6f;
    Serial.print(uv1, 2);
    Serial.print(',');
    Serial.println(uv2, 2);
  } else {
    Serial.print(F("D,"));
    Serial.print(sample_seq);
    Serial.print(',');
    Serial.print(ch1_q4);
    Serial.print(',');
    Serial.print(ch2_q4);
    Serial.print(',');
    Serial.println(flags);
  }

  ++sample_seq;
}
