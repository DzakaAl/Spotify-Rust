//! Panggung lirik: gerak grafis 2D di GPU, dijalankan sebagai proses terpisah dari binari
//! yang sama. Aplikasi utama tetap ringan, dan panggung yang rusak tidak menghentikan musik.
pub mod change;
pub mod clock;
pub mod draw;
pub mod engine;
pub mod forms;
pub mod ipc;
pub mod layout;
#[cfg(debug_assertions)]
pub mod portrait;
pub mod render;
pub mod score;
pub mod text;
pub mod themes;
pub mod window;

use slint::winit_030::winit::monitor::MonitorHandle;

/// Argumen tersembunyi untuk menjalankan binari ini sebagai panggung.
pub const FLAG: &str = "--panggung";

/// Susunan layar dari sistem, untuk mengetahui kalau ada yang dipasang atau dicabut.
pub fn setup(monitors: &[MonitorHandle]) -> Vec<(i32, i32, u32, u32)> {
    let read = |monitor: &MonitorHandle| {
        let (at, size) = (monitor.position(), monitor.size());
        (at.x, at.y, size.width, size.height)
    };
    monitors.iter().map(read).collect()
}

/// Membagi letak dan ukuran layar dengan skalanya.
fn unscaled((x, y): (i32, i32), (width, height): (u32, u32), scale: f64) -> (i32, i32, u32, u32) {
    let scale = if scale > 0.0 { scale } else { 1.0 };
    let place = |value: i32| (f64::from(value) / scale).round() as i32;
    let length = |value: u32| (f64::from(value) / scale).floor() as u32;
    (place(x), place(y), length(width), length(height))
}

/// Letak layar di meja. Di Wayland dan macOS posisi dari winit dikali skala layar itu
/// sendiri, jadi dua layar yang skalanya berbeda tampak bertumpuk kalau tidak dibagi lagi.
pub fn desk(monitor: &MonitorHandle) -> (i32, i32, u32, u32) {
    // Winit memakai Wayland selama variabel ini ada; X11 dan Windows sudah memakai piksel.
    let logical = cfg!(target_os = "macos")
        || cfg!(target_os = "linux")
            && std::env::var_os("WAYLAND_DISPLAY").is_some_and(|name| !name.is_empty());
    let (at, size) = (monitor.position(), monitor.size());
    let scale = if logical { monitor.scale_factor() } else { 1.0 };
    unscaled((at.x, at.y), (size.width, size.height), scale)
}

/// Layar terurut sesuai arah baca: dari kiri, atau dari atas kalau susunannya bertumpuk.
pub fn ordered(mut found: Vec<MonitorHandle>) -> Vec<MonitorHandle> {
    // Satu layar bisa terdaftar lebih dari sekali, dan layar cermin cukup sekali.
    let mut seen = Vec::new();
    found.retain(|monitor| {
        let place = (desk(monitor), monitor.size());
        let new = !seen.contains(&place);
        seen.push(place);
        new
    });
    let middle = |monitor: &MonitorHandle| {
        let (x, y, width, height) = desk(monitor);
        (x + width as i32 / 2, y + height as i32 / 2)
    };
    let spread = |axis: fn((i32, i32)) -> i32| {
        let places = found.iter().map(|monitor| axis(middle(monitor)));
        places.clone().max().unwrap_or(0) - places.min().unwrap_or(0)
    };
    let stacked = spread(|at| at.1) > spread(|at| at.0);
    found.sort_by_key(|monitor| {
        let (x, y) = middle(monitor);
        if stacked { (y, x) } else { (x, y) }
    });
    found
}

#[cfg(test)]
mod tests {
    use super::{engine::*, unscaled};

    #[test]
    fn layar_berbeda_skala_tetap_satu_panel_masing_masing() {
        let left = [unscaled((0, 0), (3840, 2160), 2.0), unscaled((1920, 0), (1920, 1080), 1.0)];
        let right = [unscaled((0, 0), (1920, 1080), 1.0), unscaled((3840, 0), (3840, 2160), 2.0)];
        let below = [unscaled((0, 0), (1920, 1080), 1.0), unscaled((0, 2160), (3840, 2160), 2.0)];
        let sizes = [(1920.0, 1080.0); 2];
        for (screens, layout) in [(left, SIDE), (right, SIDE), (below, STACKED)] {
            for own in 0..2 {
                let arr = Arrangement::arrange(&screens, &sizes, own, layout);
                assert_eq!((arr.panes[own].w, arr.panes[own].h), sizes[own], "{screens:?}");
            }
        }
    }
}
