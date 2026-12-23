#![forbid(unsafe_code)]

use slint::ComponentHandle;

fn main() -> Result<(), slint::PlatformError> {
    let window = rfa_ui::AppWindow::new()?;
    window.run()
}
