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
const TOTAL_DMA_BYTES: usize = 2048; // Total circular buffer size in bytes
const TOTAL_I16_SAMPLES: usize = TOTAL_DMA_BYTES / 2; // Total circular buffer size in i16 elements

#[esp_hal::main]
fn main() -> ! {
    let config = esp_hal::Config::default().with_cpu_clock(esp_hal::clock::CpuClock::max());
    let peripherals = esp_hal::init(config);

    // Increase heap to 256KB to accommodate fundsp wavetables
    esp_alloc::heap_allocator!(size: 256 * 1024);
    println!("Synth starting...");
    // Disable Watchdogs
    let mut timg0 = esp_hal::timer::timg::TimerGroup::new(peripherals.TIMG0);
    timg0.wdt.disable();
    let mut timg1 = esp_hal::timer::timg::TimerGroup::new(peripherals.TIMG1);
    timg1.wdt.disable();
    // I2S configuration for PCM5102 (GPIO 6: BCLK, GPIO 7: LRCK, GPIO 2: DOUT)
    let i2s = esp_hal::i2s::master::I2s::new(
        peripherals.I2S0,
        peripherals.DMA_CH0,
        esp_hal::i2s::master::Config::new_tdm_msb()
            .with_sample_rate(esp_hal::time::Rate::from_hz(FS))
            .with_data_format(esp_hal::i2s::master::DataFormat::Data16Channel16),
    )
    .unwrap();
    // Create DMA buffers for double buffering
    let (_, _, _, tx_descriptors) = esp_hal::dma_circular_buffers!(0, TOTAL_DMA_BYTES);
    let mut i2s_tx = i2s
        .i2s_tx
        .with_bclk(peripherals.GPIO6)
        .with_ws(peripherals.GPIO7)
        .with_dout(peripherals.GPIO2)
        .build(tx_descriptors);

    let mut xsmt = Output::new(peripherals.GPIO5, Level::High, OutputConfig::default());
    let key_pins: Vec<AnyPin> = vec![
        peripherals.GPIO18.degrade(),
        peripherals.GPIO19.degrade(),
        peripherals.GPIO20.degrade(),
        peripherals.GPIO21.degrade(),
        peripherals.GPIO22.degrade(),
    ];

    // start tread

    xsmt.set_high();

    let mut synth = KeyboardSynth::new(key_pins, FS);

    // Zero-initialize the buffer slice that will be used by DMA.
    let data = [0i16; TOTAL_I16_SAMPLES];
    let mut transfer = i2s_tx.write_dma_circular(&data).unwrap();

    loop {
        if transfer.available().is_ok_and(|x| x > 0 && (x % 4) == 0) {
            transfer
                .push_with(|buf| {
                    let mut bytes_pushed = 0;
                    for chunk in buf.chunks_exact_mut(4) {
                        let val = synth.get_sample();
                        let sample = (val * 15000.0) as i16;
                        let bytes = sample.to_le_bytes();
                        chunk[0] = bytes[0];
                        chunk[1] = bytes[1];
                        chunk[2] = bytes[0];
                        chunk[3] = bytes[1];
                        bytes_pushed += 4;
                    }
                    bytes_pushed
                })
                .unwrap();
        }
    }
}

