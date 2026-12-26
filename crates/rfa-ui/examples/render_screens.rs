//! Host-only screenshot harness for visually auditing the Slint UI without an
//! Android device. Renders `AppWindow` with the software renderer at the phone
//! (412x915) and desktop (1280x800) viewports and writes PNG files to the
//! directory given as the first argument (default: `target/screens`).
//!
//! Usage: `cargo run -p rfa-ui --example render_screens -- [out-dir]`

use rfa_ui::{AppActions, AppWindow};
use slint::platform::software_renderer::{MinimalSoftwareWindow, PremultipliedRgbaColor};
use slint::platform::{Platform, WindowAdapter};
use slint::{ComponentHandle, PhysicalSize};
use std::path::{Path, PathBuf};
use std::rc::Rc;

struct HeadlessPlatform {
    window: Rc<MinimalSoftwareWindow>,
}

impl Platform for HeadlessPlatform {
    fn create_window_adapter(&self) -> Result<Rc<dyn WindowAdapter>, slint::PlatformError> {
        Ok(self.window.clone())
    }
}

fn write_png(
    path: &Path,
    width: u32,
    height: u32,
    pixels: &[PremultipliedRgbaColor],
) -> Result<(), String> {
    let file = std::fs::File::create(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let mut encoder = png::Encoder::new(std::io::BufWriter::new(file), width, height);
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_depth(png::BitDepth::Eight);
    let mut writer = encoder
        .write_header()
        .map_err(|e| format!("{}: {e}", path.display()))?;
    let mut bytes = Vec::with_capacity(pixels.len() * 4);
    for p in pixels {
        bytes.extend_from_slice(&[p.red, p.green, p.blue, p.alpha]);
    }
    writer
        .write_image_data(&bytes)
        .map_err(|e| format!("{}: {e}", path.display()))?;
    Ok(())
}

fn render(
    msw: &Rc<MinimalSoftwareWindow>,
    out_dir: &Path,
    name: &str,
    width: u32,
    height: u32,
) -> Result<(), String> {
    msw.set_size(PhysicalSize::new(width, height));
    // Let the layout settle after a resize, then render full frames.
    msw.window().request_redraw();
    let mut buffer = vec![
        PremultipliedRgbaColor {
            red: 0,
            green: 0,
            blue: 0,
            alpha: 255,
        };
        (width * height) as usize
    ];
    for _ in 0..4 {
        if !msw.draw_if_needed(|renderer| {
            renderer.render(buffer.as_mut_slice(), width as usize);
        }) {
            break;
        }
    }
    let path = out_dir.join(format!("{name}.png"));
    write_png(&path, width, height, &buffer)?;
    println!("wrote {} ({}x{})", path.display(), width, height);
    Ok(())
}

fn action(window: &AppWindow, name: &str, arg: &str, arg2: &str, flag: bool) {
    window
        .global::<AppActions>()
        .invoke_action(name.into(), arg.into(), arg2.into(), flag);
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let out_dir = std::env::args()
        .nth(1)
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("target/screens"));
    std::fs::create_dir_all(&out_dir)?;

    let msw = MinimalSoftwareWindow::new(
        slint::platform::software_renderer::RepaintBufferType::NewBuffer,
    );
    slint::platform::set_platform(Box::new(HeadlessPlatform {
        window: msw.clone(),
    }))
    .map_err(|e| format!("set_platform failed: {e:?}"))?;

    let window = AppWindow::new()?;
    rfa_ui::app::bind_app(&window);
    window.show()?;

    const PW: u32 = rfa_ui::viewport::MOBILE_W;
    const PH: u32 = rfa_ui::viewport::MOBILE_H;
    const DW: u32 = rfa_ui::viewport::DESKTOP_W;
    const DH: u32 = rfa_ui::viewport::DESKTOP_H;

    // ---- Phone tour (412x915) ------------------------------------------
    render(&msw, &out_dir, "phone-01-home", PW, PH)?;

    action(&window, "navigate", "browser", "", false);
    render(&msw, &out_dir, "phone-02-browser", PW, PH)?;

    action(&window, "open", "dir:download", "", false);
    render(&msw, &out_dir, "phone-03-folder", PW, PH)?;

    action(&window, "select", "f:inv1", "", false);
    action(&window, "toggle-select", "f:inv2", "", false);
    render(&msw, &out_dir, "phone-04-selected", PW, PH)?;

    action(&window, "preview", "f:inv1", "", false);
    render(&msw, &out_dir, "phone-05-preview", PW, PH)?;
    action(&window, "preview-close", "", "", false);

    action(&window, "clear-selection", "", "", false);
    action(&window, "navigate", "recent", "", false);
    render(&msw, &out_dir, "phone-06-recent", PW, PH)?;

    action(&window, "navigate", "operations", "", false);
    render(&msw, &out_dir, "phone-07-operations", PW, PH)?;

    action(&window, "navigate", "settings", "", false);
    render(&msw, &out_dir, "phone-08-settings", PW, PH)?;

    action(&window, "navigate", "trash", "", false);
    render(&msw, &out_dir, "phone-09-trash", PW, PH)?;

    action(&window, "open-search", "", "", false);
    render(&msw, &out_dir, "phone-10-search", PW, PH)?;

    // ---- Desktop tour (1280x800) ----------------------------------------
    action(&window, "navigate", "home", "", false);
    render(&msw, &out_dir, "desktop-01-home", DW, DH)?;
    action(&window, "navigate", "browser", "", false);
    action(&window, "open", "dir:download", "", false);
    action(&window, "select", "f:inv1", "", false);
    render(&msw, &out_dir, "desktop-02-browser-selected", DW, DH)?;
    action(&window, "preview", "f:inv1", "", false);
    render(&msw, &out_dir, "desktop-03-preview", DW, DH)?;
    action(&window, "preview-close", "", "", false);
    action(&window, "navigate", "settings", "", false);
    render(&msw, &out_dir, "desktop-04-settings", DW, DH)?;

    Ok(())
}
