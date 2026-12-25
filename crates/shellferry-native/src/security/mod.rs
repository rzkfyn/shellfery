//! Owner: security (vault, TOTP, app lock, biometrics, Monitor panel, Security tab).

use gpui_kit::*;

macro_rules! placeholder_panel {
    ($name:ident, $title:literal) => {
        pub struct $name {}

        impl $name {
            pub fn new(_window: &mut Window, _cx: &mut Context<Self>) -> Self {
                Self {}
            }
        }

        impl Render for $name {
            fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
                div().size_full().p_3().child($title)
            }
        }
    };
}

placeholder_panel!(MonitorPanel, "Monitor");
placeholder_panel!(SecurityPanel, "Security");

/// Drawn over the whole window. Cover it (`absolute`, `inset_0`, `occlude`) while locked.
pub struct LockScreen {}

impl LockScreen {
    pub fn new(_window: &mut Window, _cx: &mut Context<Self>) -> Self {
        Self {}
    }
}

impl Render for LockScreen {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        Empty
    }
}
