#![forbid(unsafe_code)]

fn main() -> Result<(), slint::PlatformError> {
    rfa_ui::app::run_app()
}
