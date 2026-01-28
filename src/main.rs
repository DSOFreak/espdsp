#![no_std]
#![no_main]
extern crate alloc;
use alloc::vec;
use alloc::vec::Vec;

use esp_backtrace as _;

use esp_println::println;
esp_bootloader_esp_idf::esp_app_desc!();
use esp_hal::gpio::{AnyPin, Level, Output, OutputConfig, Pin};

mod keyboard;
use keyboard::KeyboardSynth;

const FS: u32 = 44_100;

// Total circular DMA buffer size
const DMA_BUFFER_SIZE: usize = FS as usize * 8 / 200;

#[esp_hal::main]
fn main() -> ! {
    let config = esp_hal::Config::default().with_cpu_clock(esp_hal::clock::CpuClock::max());
    let peripherals = esp_hal::init(config);

    esp_alloc::heap_allocator!(size: 256 * 1024);
    println!("Synth starting...");

    // Disable Watchdogs
    let mut timg0 = esp_hal::timer::timg::TimerGroup::new(peripherals.TIMG0);
    timg0.wdt.disable();
    let mut timg1 = esp_hal::timer::timg::TimerGroup::new(peripherals.TIMG1);
    timg1.wdt.disable();

    // I2S configuration for PCM5102
    let i2s = esp_hal::i2s::master::I2s::new(
        peripherals.I2S0,
        peripherals.DMA_CH0,
        esp_hal::i2s::master::Config::new_tdm_msb()
            .with_sample_rate(esp_hal::time::Rate::from_hz(FS))
            .with_data_format(esp_hal::i2s::master::DataFormat::Data16Channel16),
    )
    .unwrap();

    let (_, _, _, tx_descriptors) = esp_hal::dma_circular_buffers!(0, DMA_BUFFER_SIZE);
    let mut i2s_tx = i2s
        .i2s_tx
        .with_bclk(peripherals.GPIO6)
        .with_ws(peripherals.GPIO7)
        .with_dout(peripherals.GPIO2)
        .build(tx_descriptors);

    // XSMT pin for PCM5102 - set high to unmute
    let _xsmt = Output::new(peripherals.GPIO5, Level::High, OutputConfig::default());

    // LED for underflow indicator (starts OFF)
    let mut underflow_led = Output::new(peripherals.GPIO8, Level::Low, OutputConfig::default());

    // Timing pin for oscilloscope measurement of push_with callback duration
    let mut timing_pin = Output::new(peripherals.GPIO9, Level::Low, OutputConfig::default());

    let key_pins: Vec<AnyPin> = vec![
        peripherals.GPIO18.degrade(),
        peripherals.GPIO19.degrade(),
        peripherals.GPIO20.degrade(),
        peripherals.GPIO21.degrade(),
        peripherals.GPIO22.degrade(),
    ];

    let mut synth = KeyboardSynth::new(key_pins, FS);

    // Initialize DMA buffer with audio data
    let mut dma_buffer = [0u8; DMA_BUFFER_SIZE];
    for chunk in dma_buffer.chunks_exact_mut(4) {
        let val = synth.get_sample();
        let sample = (val * 15000.0) as i16;
        let bytes = sample.to_le_bytes();
        chunk[0] = bytes[0];
        chunk[1] = bytes[1];
        chunk[2] = bytes[0];
        chunk[3] = bytes[1];
    }

    let mut transfer = i2s_tx.write_dma_circular(&dma_buffer).unwrap();
    println!("Audio streaming started");

    // Track samples for periodic input polling
    let mut samples_since_poll: usize = 0;
    const POLL_HZ: usize = 50;
    const SAMPLES_PER_POLL: usize = FS as usize / POLL_HZ;

    loop {
        // Use push_with to write directly into the DMA buffer as space becomes available
        let result = transfer.push_with(|buf| {
            // Start timing pulse
            if (!buf.is_empty()) {
                timing_pin.set_high();
            }

            let mut bytes_written = 0;

            for chunk in buf.chunks_exact_mut(4) {
                // Poll inputs periodically
                if samples_since_poll >= SAMPLES_PER_POLL {
                    synth.poll_inputs();
                    samples_since_poll = 0;
                }

                let val = synth.get_sample();

                let sample = (val * 15000.0) as i16;
                let bytes = sample.to_le_bytes();
                chunk[0] = bytes[0];
                chunk[1] = bytes[1];
                chunk[2] = bytes[0];
                chunk[3] = bytes[1];

                bytes_written += 4;
                samples_since_poll += 1;
            }

            // End timing pulse
            timing_pin.set_low();

            bytes_written
        });

        if result.is_err() {
            // Toggle LED to indicate underflow - non-blocking
            underflow_led.toggle();
        }
    }
}
