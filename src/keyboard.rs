use alloc::boxed::Box;
use alloc::vec;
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

pub struct KeyboardSynth<'a> {
    inputs: Vec<Input<'a>>,
    event_ids: Vec<Option<EventId>>,
    sequencer: Sequencer,
    output_backend: BlockRateAdapter,
}

impl<'a> KeyboardSynth<'a> {
    pub fn new(input_pins: Vec<AnyPin<'a>>, sample_rate: u32) -> Self {
        let mut inputs = Vec::new();

        for pin in input_pins {
            let input = Input::new(pin, InputConfig::default().with_pull(Pull::Up));
            inputs.push(input);
        }

        let mut sequencer = Sequencer::new(0, 1, ReplayMode::None);
        let sequencer_backend = sequencer.backend();
        let mut output = Net::wrap(Box::new(sequencer_backend));
        output.set_sample_rate(sample_rate as f64);
        let output_backend = BlockRateAdapter::new(Box::new(output.backend()));
        let event_ids = vec![None; inputs.len()];

        Self {
            inputs,
            event_ids,
            sequencer,
            output_backend,
        }
    }

    pub fn get_sample(&mut self) -> f32 {
        for (i, (input, id)) in self
            .inputs
            .iter()
            .zip(self.event_ids.iter_mut())
            .enumerate()
        {
            if input.is_high() && id.is_none() {
                let mut tone = Net::wrap(Box::new(triangle_hz(KEY_PITCHES[i]) * 0.3));
                tone.ping(false, AttoHash::new(123453123));
                *id = Some(self.sequencer.push_relative(
                    0.0,
                    f64::INFINITY,
                    Fade::Power,
                    0.0,
                    0.0,
                    Box::new(tone),
                ));
            }
            if input.is_low()
                && let Some(some_id) = id
            {
                self.sequencer.edit_relative(*some_id, 0.0, 0.0);
                *id = None;
            }
        }

        self.output_backend.get_mono()
    }
}
