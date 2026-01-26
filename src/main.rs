#![no_std]
#![no_main]
extern crate alloc;

use esp_backtrace as _;

use esp_println::println;
use fundsp::prelude::*;
esp_bootloader_esp_idf::esp_app_desc!();
use esp_hal::gpio::{AnyPin, Input, InputConfig, Level, Output, OutputConfig, Pin, Pull};

const FS: u32 = 44_100;
const BUFFER_SIZE: usize = 1024;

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
    // I2S configuration for PCM5102 (GPIO 6: BCLK, GPIO 7: LRCK, GPIO 8: DOUT)
    let i2s = esp_hal::i2s::master::I2s::new(
        peripherals.I2S0,
        peripherals.DMA_CH0,
        esp_hal::i2s::master::Config::new_tdm_msb()
            .with_sample_rate(esp_hal::time::Rate::from_hz(FS))
            .with_data_format(esp_hal::i2s::master::DataFormat::Data16Channel16),
    )
    .unwrap();
    // Create DMA buffers for double buffering
    let (_, _, _, tx_descriptors) = esp_hal::dma_circular_buffers!(0, BUFFER_SIZE * 8);
    let mut i2s_tx = i2s
        .i2s_tx
        .with_bclk(peripherals.GPIO6)
        .with_ws(peripherals.GPIO7)
        .with_dout(peripherals.GPIO2)
        .build(tx_descriptors);

    let mut xsmt = Output::new(peripherals.GPIO5, Level::High, OutputConfig::default());
    let key_pins: [AnyPin; 5] = [
        peripherals.GPIO18.degrade(),
        peripherals.GPIO19.degrade(),
        peripherals.GPIO20.degrade(),
        peripherals.GPIO21.degrade(),
        peripherals.GPIO22.degrade(),
    ];

    // start tread

    xsmt.set_high();

    let mut synth = sine_hz::<f32>(440.0);
    synth.set_sample_rate(FS as f64);

    // Double buffers for non-blocking audio
    let data = [0i16; BUFFER_SIZE];
    let mut transfer = i2s_tx.write_dma_circular(&data).unwrap();
    loop {
        if transfer.available().is_ok_and(|x| x > 0 && (x % 4) == 0) {
            transfer
                .push_with(|buf| {
                    for i in (0..buf.len()).step_by(4) {
                        let val = synth.get_mono();
                        let sample = (val * 15000.0) as i16;
                        let sample = sample.to_le_bytes();
                        buf[i] = sample[0];
                        buf[i + 1] = sample[1];
                        buf[i + 2] = sample[0];
                        buf[i + 3] = sample[1];
                    }
                    buf.len()
                })
                .unwrap();
        }
    }
}
