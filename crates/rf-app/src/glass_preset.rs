//! Settings › Look and feel › Glass and transparency: the "Glass" choice at the top of the page (design 1.2.2, step M15). It stores
//! nothing of its own: each of its two set-ups writes the settings that decide where HyperGlass is (the window's material, the
//! menus', the Open / Save window), and the page reads back which set-up they make, or "Custom" when they make none.
//!
//! WHY: "glass" was asked about more than anything but the Dock (FAQ #2), and about thirty answers each had to name three or four
//! switches on two categories. People choose where glass is, not five materials one by one; the rows below stay for fine control.
//!
//! Pure: it names fields and values. The page applies a set-up through `settings::update`.

use crate::settings::{BackdropPref, MenuMaterial, Settings};

/// One set-up of the choice.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Preset {
    /// HyperGlass on the window, its menus and the Open / Save window.
    Everywhere,
    /// No HyperGlass anywhere: for screenshots, recordings and screen sharing, which can leave glass out.
    None,
}

impl Preset {
    pub(crate) const ALL: [Preset; 2] = [Preset::Everywhere, Preset::None];
}

/// Where the settings put glass now: the window, the menus, the Open / Save window.
fn glass_at(s: &Settings) -> [bool; 3] {
    let window = s.backdrop == BackdropPref::Glass;
    // ("Automatic" menus take the window's material, HyperGlass included: `rf_ui::look::Material::resolve`)
    let menus = s.menu_material == MenuMaterial::Glass || (s.menu_material == MenuMaterial::Automatic && window);
    // (the Open / Save window shows the main window's material only while its switch is on: `workspace::picker_matte`)
    let picker = window && s.picker_see_through;
    [window, menus, picker]
}

/// The set-up the settings make, or `None` for "Custom".
pub(crate) fn of(s: &Settings) -> Option<Preset> {
    match glass_at(s) {
        [true, true, true] => Some(Preset::Everywhere),
        [false, false, false] => Some(Preset::None),
        _ => None,
    }
}

/// Writes a set-up. A window or menu material that is not HyperGlass is kept when glass leaves it (a Mica or Acrylic chosen by
/// hand stays); one that is HyperGlass goes back to its default.
pub(crate) fn apply(s: &mut Settings, preset: Preset) {
    let d = Settings::default();
    let glass = preset == Preset::Everywhere;
    if glass {
        s.backdrop = BackdropPref::Glass;
        if s.menu_material != MenuMaterial::Glass {
            s.menu_material = MenuMaterial::Automatic;
        }
    } else {
        if s.backdrop == BackdropPref::Glass {
            s.backdrop = d.backdrop;
        }
        if s.menu_material == MenuMaterial::Glass {
            s.menu_material = d.menu_material;
        }
    }
    s.picker_see_through = glass;
}
