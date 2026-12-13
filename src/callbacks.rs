//! Menghubungkan tombol di UI ke tindakannya.
use crate::{app::App, player::Player, soloist::Request, ui, web};
use slint::ComponentHandle;
use std::rc::Rc;

pub fn connect(window: &ui::App, app: &Rc<App>) {
    let call = |action: fn(&App)| {
        let app = app.clone();
        move || action(&app)
    };

    let player = window.global::<ui::Player>();
    player.on_toggle_play(call(|app| app.act(Player::toggle_play)));
    player.on_next(call(|app| app.act(Player::next)));
    player.on_previous(call(|app| app.act(Player::previous)));
    player.on_toggle_shuffle(call(|app| app.act(|player| player.toggle_shuffle())));
    player.on_cycle_repeat(call(|app| app.act(|player| player.cycle_repeat())));
    player.on_toggle_like(call(App::toggle_like));
    player.on_seek({
        let app = app.clone();
        move |at| app.act(|player| player.seek(at))
    });
    player.on_change_volume({
        let app = app.clone();
        move |level| app.act(|player| player.set_volume(level))
    });
    player.on_play_uri({
        let app = app.clone();
        move |uri| app.act(|player| player.play(&uri))
    });

    player.on_add_to_queue({
        let app = app.clone();
        move |uri| {
            app.act(|player| player.add_to_queue(&uri));
            app.notify("Ditambahkan ke antrean");
        }
    });

    let library = window.global::<ui::Library>();
    library.on_create_playlist({
        let app = app.clone();
        move |name, track| app.create_playlist(&name, &track)
    });
    library.on_add_to_playlist({
        let app = app.clone();
        move |playlist, track| app.add_to_playlist(&playlist.uri, &track)
    });
    library.on_remove_from_playlist({
        let app = app.clone();
        move |track| app.remove_from_playlist(&track)
    });
    library.on_open_selection(call(App::on_selection));
    library.on_play_all(call(App::play_list));
    library.on_search({
        let app = app.clone();
        move |text| app.search(&text)
    });
    library.on_play_track({
        let app = app.clone();
        move |row| app.play_track(row as usize)
    });

    let account = window.global::<ui::Account>();
    account.on_cancel(call(|app| app.ask_web(web::Request::CancelLogin)));
    account.on_disconnect(call(|app| app.ask_web(web::Request::Logout)));
    account.on_connect({
        let app = app.clone();
        move |id| login(&app, id.trim())
    });

    let setup = window.global::<ui::Setup>();
    setup.on_retry(call(|app| app.request(Request::Retry)));
    setup.on_change_key(call(|app| app.request(Request::ForgetKey)));
    setup.on_submit_key({
        let app = app.clone();
        move |key| app.request(Request::Key(key.trim().to_owned()))
    });

    window.global::<ui::Shell>().on_open_page({
        let app = app.clone();
        move |page| {
            if let Err(error) = open_page(&page) {
                app.notify(&format!("Browser tidak bisa dibuka: {error}"));
            }
        }
    });
}

fn login(app: &App, id: &str) {
    let Some(window) = app.window.upgrade() else { return };
    let account = window.global::<ui::Account>();
    if web::valid_client_id(id) {
        account.set_error("".into());
        account.set_connecting(true);
        app.ask_web(web::Request::Login(id.to_owned()));
    } else {
        account.set_error("Client ID terdiri dari 32 huruf dan angka".into());
    }
}

/// Membuka halaman bernama di browser.
fn open_page(page: &str) -> std::io::Result<()> {
    let url = match page {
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
