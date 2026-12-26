//! Application bootstrap wiring `AppWindow`, `AppState`, `VmStore`, and `AppActions`.

use crate::store::AppState;
use crate::vm::{build_app_vm, is_dark};
use crate::{AppActions, AppWindow, Theme, VmStore};
use slint::ComponentHandle;
use std::cell::RefCell;
use std::rc::Rc;

/// Bind state store and action callbacks onto an already-created `AppWindow`.
pub fn bind_app(window: &AppWindow) {
    let initial = AppState::seeded();
    #[cfg(target_os = "android")]
    let initial = {
        let mut initial = initial;
        if crate::android::all_files_access() {
            initial.enable_real_storage(crate::android::primary_storage_root());
        }
        initial
    };
    let state = Rc::new(RefCell::new(initial));
    sync_vm(window, &state.borrow());

    let weak = window.as_weak();
    let state_ref = Rc::clone(&state);
    window
        .global::<AppActions>()
        .on_action(move |name, arg, arg2, flag| {
            let mut s = state_ref.borrow_mut();
            #[cfg(target_os = "android")]
            if s.real_root.is_none() && crate::android::all_files_access() {
                // The user just returned from the system permission screen.
                s.enable_real_storage(crate::android::primary_storage_root());
            }
            s.dispatch(name.as_str(), arg.as_str(), arg2.as_str(), flag);
            if let Some(w) = weak.upgrade() {
                sync_vm(&w, &s);
            }
        });
}

fn sync_vm(window: &AppWindow, state: &AppState) {
    let theme = window.global::<Theme>();
    theme.set_dark(is_dark(state));
    theme.set_dynamic(state.settings.dynamic_color);
    window.global::<VmStore>().set_vm(build_app_vm(state));
}

/// Launch the RustyFiles Pro UI window.
pub fn run_app() -> Result<(), slint::PlatformError> {
    let window = AppWindow::new()?;
    bind_app(&window);
    window.run()
}
