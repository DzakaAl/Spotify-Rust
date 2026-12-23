//! Menghubungkan tombol di UI ke tindakannya.
use crate::{
    app::{App, with_app},
    browse::Place,
    i18n::{self, msg, tr, tr_with},
    soloist::Request,
    ui,
    web::{self, Control},
};
use slint::ComponentHandle;
use std::rc::Rc;

pub fn connect(window: &ui::App, app: &Rc<App>) {
    let call = |action: fn(&App)| {
        let app = app.clone();
        move || action(&app)
    };

    let player = window.global::<ui::Player>();
    player.on_toggle_play(call(App::toggle_play));
    player.on_next(call(App::next));
    player.on_previous(call(App::previous));
    player.on_toggle_shuffle(call(|app| {
        app.control(|player| player.toggle_shuffle(), |player| Control::Shuffle(!player.shuffle));
    }));
    player.on_cycle_repeat(call(|app| {
        app.control(|player| player.cycle_repeat(), |player| Control::Repeat(player.repeat.next()));
    }));
    player.on_toggle_like(call(App::toggle_like));
    player.on_seek({
        let app = app.clone();
        move |at| {
            app.control(|player| player.seek(at), |player| Control::Seek(player.position_at(at)));
        }
    });
    player.on_change_volume({
        let app = app.clone();
        move |level| {
            app.keep_volume();
            let percent = (level.clamp(0.0, 1.0) * 100.0).round() as u64;
            app.control(|player| player.set_volume(level), |_| Control::Volume(percent));
        }
    });
    player.on_play_uri({
        let app = app.clone();
        move |uri| app.play_uri(&uri)
    });

    player.on_add_to_queue({
        let app = app.clone();
        move |uri| {
            app.control(|player| player.add_to_queue(&uri), |_| Control::Queue(uri.to_string()));
            app.notify(&tr("Ditambahkan ke antrean"));
        }
    });

    player.on_set_sleep({
        let app = app.clone();
        move |minutes| app.set_sleep(minutes)
    });
    player.on_find_devices(call(App::find_devices));
    player.on_transfer({
        let app = app.clone();
        move |id| app.transfer(&id)
    });

    let lyrics = window.global::<ui::Lyrics>();
    // Dipanggil saat panelnya sedang dibuat, jadi dikerjakan setelahnya.
    lyrics.on_load(|| {
        slint::Timer::single_shot(std::time::Duration::ZERO, || with_app(App::open_lyrics));
    });
    lyrics.on_find_screens(call(App::find_screens));
    lyrics.on_expand({
        let app = app.clone();
        move |screen| app.expand_lyrics(screen)
    });
    lyrics.on_seek({
        let app = app.clone();
        move |row| app.seek_lyrics(row as usize)
    });

    let navigation = window.global::<ui::Navigation>();
    navigation.on_go_home(call(|app| app.open(Place::Home)));
    navigation.on_go_settings(call(|app| app.open(Place::Settings)));
    navigation.on_go_profile(call(|app| app.open(Place::Profile)));
    navigation.on_go_stats(call(|app| app.open(Place::Stats)));
    navigation.on_go_back(call(App::go_back));
    navigation.on_go_forward(call(App::go_forward));
    navigation.on_open_item({
        let app = app.clone();
        move |uri, title| app.open_item(&uri, &title)
    });

    let library = window.global::<ui::Library>();
    library.on_play_page(call(App::play_page));
    library.on_search({
        let app = app.clone();
        move |text| app.search(&text)
    });
    library.on_play_track({
        let app = app.clone();
        move |row| app.play_track(row as usize)
    });
    library.on_filter_list({
        let app = app.clone();
        move |text| app.filter_list(&text)
    });
    library.on_sort_list({
        let app = app.clone();
        move |sort| app.sort_list(sort)
    });
    library.on_create_playlist({
        let app = app.clone();
        move |name, track| app.create_playlist(&name, &track)
    });
    library.on_edit_playlist({
        let app = app.clone();
        move |uri, name, description, public| app.edit_playlist(&uri, &name, &description, public)
    });
    library.on_set_public({
        let app = app.clone();
        move |uri, public| app.set_public(&uri, public)
    });
    library.on_save_item({
        let app = app.clone();
        move |uri, saved| app.save_item(&uri, saved)
    });
    library.on_add_to_playlist({
        let app = app.clone();
        move |playlist, track| app.add_to_playlist(&playlist, &track)
    });
    library.on_remove_from_playlist({
        let app = app.clone();
        move |track| app.remove_from_playlist(&track)
    });
    library.on_move_track({
        let app = app.clone();
        move |row, step| app.move_track(row as usize, step)
    });

    let stats = window.global::<ui::Stats>();
    stats.on_load(call(App::show_stats));
    stats.on_clear(call(App::clear_stats));

    let updater = window.global::<ui::Updater>();
    updater.on_check(call(App::check_updates));
    updater.on_install(call(App::install_update));
    updater.on_skip(call(App::skip_update));

    let account = window.global::<ui::Account>();
    account.on_cancel(call(|app| app.ask_web(web::Request::CancelLogin)));
    account.on_reconnect(call(App::reconnect));
    account.on_log_out(call(App::log_out));
    account.on_disconnect(call(|app| app.ask_web(web::Request::Logout)));
    account.on_connect({
        let app = app.clone();
        move |id| login(&app, id.trim())
    });

    window.global::<ui::Settings>().on_change_language({
        let weak = window.as_weak();
        move |index| {
            if let Some(window) = weak.upgrade() {
                window.global::<ui::Settings>().set_language(index);
                i18n::select(index as usize);
            }
        }
    });

    let setup = window.global::<ui::Setup>();
    setup.on_retry(call(|app| app.request(Request::Retry)));
    setup.on_change_key(call(|app| app.request(Request::ForgetKey)));
    setup.on_open_connect(call(App::open_connect));
    setup.on_skip_connect(call(App::skip_connect));
    setup.on_submit_key({
        let app = app.clone();
        move |key| submit_key(&app, key.trim())
    });

    window.global::<ui::Shell>().on_open_page({
        let app = app.clone();
        move |page| {
            if let Err(error) = open_page(&page, &app.user.borrow()) {
                app.notify(&tr_with("Browser tidak bisa dibuka: {}", error));
            }
        }
    });
}

fn submit_key(app: &App, key: &str) {
    let Some(window) = app.window.upgrade() else { return };
    let detail = if web::valid_client_id(key) {
        msg("Itu Client ID, bukan kunci Soloist. Client ID diminta di langkah terakhir.")
    } else if key.contains(char::is_whitespace) || key.len() < 16 {
        msg("Kuncinya belum lengkap. Salin seluruh kode yang berawalan spak_.")
    } else {
        return app.request(Request::Key(key.to_owned()));
    };
    window.global::<ui::Setup>().set_detail(tr(detail).into());
}

fn login(app: &App, id: &str) {
    let Some(window) = app.window.upgrade() else { return };
    let account = window.global::<ui::Account>();
    if web::valid_client_id(id) {
        account.set_error("".into());
        account.set_connecting(true);
        app.ask_web(web::Request::Login(id.to_owned()));
    } else {
        let text = if id.starts_with("spak_") {
            msg(
                "Itu kunci Soloist, bukan Client ID. Client ID ada di halaman aplikasi yang kamu buat.",
            )
        } else {
            msg("Client ID terdiri dari 32 huruf dan angka")
        };
        account.set_error(tr(text).into());
    }
}

/// Membuka halaman bernama di browser.
fn open_page(page: &str, user: &str) -> std::io::Result<()> {
    if page == "profile" {
        return open::that_detached(profile_url(user).as_str());
    }
    let url = match page {
        "releases" => "https://github.com/DzakaAl/Spotify-Rust/releases/latest",
        "account" => "https://www.spotify.com/account/",
        "web-dashboard" => "https://developer.spotify.com/dashboard",
        "soloist-key" => "https://developer.spotify.com/dashboard/soloist",
        "soloist-download" => concat!(
            "https://developer.spotify.com/documentation/soloist/",
            "reference/downloads-and-updates"
        ),
        _ => return Ok(()),
    };
    open::that_detached(url)
}

/// Web API tidak bisa mengubah nama dan foto, jadi diubah di situs Spotify.
fn profile_url(user: &str) -> url::Url {
    let mut url = url::Url::parse("https://open.spotify.com").expect("alamat tetap");
    if let Ok(mut path) = url.path_segments_mut() {
        path.extend(["user", user]);
    }
    url
}

#[cfg(test)]
mod tests {
    #[test]
    fn id_akun_aman_di_alamat_profil() {
        let url = |user| super::profile_url(user).to_string();
        assert_eq!(url("uji"), "https://open.spotify.com/user/uji");
        assert_eq!(url("a/b?c"), "https://open.spotify.com/user/a%2Fb%3Fc");
    }
}
