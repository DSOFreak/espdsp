use alloc::boxed::Box;
use alloc::vec::Vec;
use esp_hal::gpio::{AnyPin, Input, InputConfig, Pull};
use esp_println::println;
use fundsp::prelude::*;

const KEY_PITCHES: [f32; 5] = [
    261.63, // C4
    293.66, // D4
    329.63, // E4
    349.23, // F4
    392.00, // G4
];

// Envelope times in seconds
const ATTACK_TIME_SECS: f32 = 0.01; // 10ms attack
const RELEASE_TIME_SECS: f32 = 0.3; // 300ms release

/// Pre-allocated voice with sine oscillator and envelope
struct Voice {
    /// The audio unit for this voice (sine oscillator with envelope)
    unit: Box<dyn AudioUnit>,
    /// Current gate state (true = key pressed)
    gate: bool,
    /// Envelope level (0.0 to 1.0)
    envelope: f32,
    /// Per-sample attack increment (calculated from sample rate)
    attack_rate: f32,
    /// Per-sample release decrement (calculated from sample rate)
    release_rate: f32,
}

impl Voice {
    fn new(frequency: f32, sample_rate: f64) -> Self {
        let mut unit = Box::new(saw_hz(frequency));
        unit.set_sample_rate(sample_rate);
        unit.allocate();

        // Calculate per-sample rates from time constants
        // rate = 1.0 / (time_in_seconds * sample_rate)
        let attack_rate = 1.0 / (ATTACK_TIME_SECS * sample_rate as f32);
        let release_rate = 1.0 / (RELEASE_TIME_SECS * sample_rate as f32);

        Self {
            unit,
            gate: false,
            envelope: 0.0,
            attack_rate,
            release_rate,
        }
    }

    /// Get next sample with simple envelope applied
    #[inline(always)]
    fn get_sample(&mut self) -> f32 {
        if self.gate {
            self.envelope = (self.envelope + self.attack_rate).min(1.0);
        } else {
            self.envelope = (self.envelope - self.release_rate).max(0.0);
        }

        if self.envelope > 0.0 {
            let sample = self.unit.get_mono();
            (sample as f32) * self.envelope * 0.3
        } else {
            // Skip oscillator when silent
            0.0
        }
    }
}

pub struct KeyboardSynth<'a> {
    inputs: Vec<Input<'a>>,
    /// Pre-allocated voices - one per key
    voices: Vec<Voice>,
}

impl<'a> KeyboardSynth<'a> {
    pub fn new(input_pins: Vec<AnyPin<'a>>, sample_rate: u32) -> Self {
        let mut inputs = Vec::new();

        for pin in input_pins {
            let input = Input::new(pin, InputConfig::default().with_pull(Pull::Up));
            inputs.push(input);
        }

        // Pre-allocate all voices at startup
        let mut voices = Vec::with_capacity(KEY_PITCHES.len());
        for &pitch in KEY_PITCHES.iter() {
            voices.push(Voice::new(pitch, sample_rate as f64));
        }

        Self { inputs, voices }
    }

    /// Poll inputs and update gate states - call once per block
    pub fn poll_inputs(&mut self) {
        for (i, (input, voice)) in self.inputs.iter().zip(self.voices.iter_mut()).enumerate() {
            let pressed = input.is_low();
            if pressed != voice.gate {
                if pressed {
                    // println!("Key {} pressed ({}Hz)", i, KEY_PITCHES[i]);
                } else {
                    // println!("Key {} released", i);
                }
            }
            voice.gate = pressed;
        }
    }

    /// Get next sample - call for each sample in the block
    pub fn get_sample(&mut self) -> f32 {
        let mut output = 0.0;
        for voice in self.voices.iter_mut() {
            output += voice.get_sample();
        }
        output
    }
}
