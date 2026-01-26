use alloc::boxed::Box;
use alloc::vec::Vec;
use esp_hal::gpio::{AnyPin, Input, InputConfig, Pull};
use fundsp::prelude::*;

const KEY_PITCHES: [f32; 5] = [
    261.63, // C4
    293.66, // D4
    329.63, // E4
    349.23, // F4
    392.00, // G4
];

/// Pre-allocated voice with sine oscillator and envelope
struct Voice {
    /// The audio unit for this voice (sine oscillator with envelope)
    unit: Box<dyn AudioUnit>,
    /// Current gate state (true = key pressed)
    gate: bool,
    /// Envelope level (0.0 to 1.0)
    envelope: f32,
}

impl Voice {
    fn new(frequency: f32, sample_rate: f64) -> Self {
        let mut unit = Box::new(saw_hz(frequency));
        unit.set_sample_rate(sample_rate);
        unit.allocate();
        Self {
            unit,
            gate: false,
            envelope: 0.0,
        }
    }

    /// Get next sample with simple envelope applied
    fn get_sample(&mut self) -> f32 {
        // Simple envelope: fast attack, medium release
        const ATTACK_RATE: f32 = 0.01;
        const RELEASE_RATE: f32 = 0.0005;

        if self.gate {
            self.envelope = (self.envelope + ATTACK_RATE).min(1.0);
        } else {
            self.envelope = (self.envelope - RELEASE_RATE).max(0.0);
        }

        if self.envelope > 0.0 {
            let sample = self.unit.get_mono();
            (sample as f32) * self.envelope * 0.3
        } else {
            // Skip processing when silent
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

    pub fn get_sample(&mut self) -> f32 {
        // Update gate states based on key inputs
        for (input, voice) in self.inputs.iter().zip(self.voices.iter_mut()) {
            voice.gate = input.is_low();
        }

        // Mix all voices
        let mut output = 0.0;
        for voice in self.voices.iter_mut() {
            output += voice.get_sample();
        }

        output
    }
}
