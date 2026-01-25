#![no_std]
#![no_main]
extern crate alloc;
use esp_backtrace as _;
use esp_hal::i2s::master::{Endianness, WsWidth};
use esp_println::println;
use fundsp::prelude::*;
esp_bootloader_esp_idf::esp_app_desc!();

const FS: u32 = 48000;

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
    // I2S configuration (GPIO 6: BCLK, GPIO 7: LRCK, GPIO 8: DOUT)
    let i2s = esp_hal::i2s::master::I2s::new(
        peripherals.I2S0,
        peripherals.DMA_CH0,
        esp_hal::i2s::master::Config::new_tdm_pcm_long()
            // .with_msb_shift(false)
            // .with_endianness(Endianness::LittleEndian)
            // //.with_ws_width(WsWidth::Bits(32))
            // .with_ws_width(WsWidth::Bits(32))
            .with_sample_rate(esp_hal::time::Rate::from_hz(FS))
            .with_data_format(esp_hal::i2s::master::DataFormat::Data32Channel16),
        // .with_channels(esp_hal::i2s::master::Channels::STEREO),
    )
    .unwrap();
    // Correct destructuring: (rx_buffer, rx_descriptors, tx_buffer, tx_descriptors)
    let (_, _, _, tx_descriptors) = esp_hal::dma_buffers!(0, 4 * 4092);
    let mut i2s_tx = i2s
        .i2s_tx
        .with_bclk(peripherals.GPIO6)
        .with_ws(peripherals.GPIO7)
        .with_dout(peripherals.GPIO8)
        .build(tx_descriptors);
    // Initialize the synthesizer node
    let mut synth = poly_saw_hz::<f32>(440.0);
    synth.set_sample_rate(FS as f64);
    let mut samples = [0i16; 512];
    println!("Audio loop starting");
    loop {
        for i in 0..samples.len() / 2 {
            let val = synth.get_mono();
            let sample = (val * 5000.0) as i16;
            samples[i * 2] = sample;
            samples[i * 2 + 1] = -sample;
        }
        i2s_tx.write_words(&samples).unwrap();
    }
}
