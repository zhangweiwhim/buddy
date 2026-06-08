//! Hardware abstraction for ESP32 — display, buttons, buzzer.
//!
//! Default pin mapping (ESP32-S3 + ST7789 240x240):
//!   SPI: MOSI=GPIO35, SCK=GPIO36, CS=GPIO34, DC=GPIO37, RST=GPIO38
//!   Backlight: GPIO33
//!   Button: GPIO0 (BOOT button)
//!
//! Override via sdkconfig or by editing the constants below.

use esp_idf_hal::gpio::{self, PinDriver, Input, Output, Pull};
use esp_idf_hal::peripherals::Peripherals;
use esp_idf_hal::spi::{self, SpiDeviceDriver, SpiDriverConfig, SpiConfig};
use esp_idf_hal::units::FromValueType;
use display_interface_spi::SPIInterface;
use embedded_graphics::pixelcolor::Rgb565;
use mipidsi::Builder;

pub type Display = mipidsi::Display<
    SPIInterface<SpiDeviceDriver<'static, spi::SpiDriver<'static>>, PinDriver<'static, gpio::Gpio37, Output>>,
    mipidsi::models::ST7789,
    PinDriver<'static, gpio::Gpio38, Output>,
>;

pub struct Buttons {
    boot: PinDriver<'static, gpio::Gpio0, Input>,
}

impl Buttons {
    pub fn is_pressed(&self) -> bool {
        self.boot.is_low()
    }
}

/// Initialize the display AND buttons from a single `Peripherals::take()`.
/// `take()` is a one-shot global — the old separate init_display + init_buttons
/// each called it, so the second call returned Err and `.unwrap()` panicked at
/// boot before the main loop was ever reached. Both peripherals are now claimed
/// from the one take here.
pub fn init() -> (Display, Buttons) {
    let peripherals = Peripherals::take().unwrap();

    // ── Display (SPI bus + ST7789) ──
    let spi = peripherals.spi2;
    let sclk = peripherals.pins.gpio36;
    let mosi = peripherals.pins.gpio35;
    let cs = peripherals.pins.gpio34;
    let dc = PinDriver::output(peripherals.pins.gpio37).unwrap();
    let rst = PinDriver::output(peripherals.pins.gpio38).unwrap();

    // Backlight
    let mut bl = PinDriver::output(peripherals.pins.gpio33).unwrap();
    bl.set_high().unwrap();

    let driver = spi::SpiDriver::new(
        spi,
        sclk,
        mosi,
        None::<gpio::AnyIOPin>,
        &SpiDriverConfig::default(),
    )
    .unwrap();

    let config = SpiConfig::new().baudrate(40.MHz().into());
    let spi_device = SpiDeviceDriver::new(driver, Some(cs), &config).unwrap();

    let spi_iface = SPIInterface::new(spi_device, dc);

    let display = Builder::new(mipidsi::models::ST7789, spi_iface)
        .reset_pin(rst)
        .display_size(240, 240)
        .init(&mut esp_idf_hal::delay::FreeRtos)
        .unwrap();

    // ── Button (BOOT / GPIO0) — claimed from the same Peripherals ──
    let mut boot = PinDriver::input(peripherals.pins.gpio0).unwrap();
    boot.set_pull(Pull::Up).unwrap();

    (display, Buttons { boot })
}
