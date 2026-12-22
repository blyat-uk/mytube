pub mod add;
pub mod app_update;
pub mod avatar;
pub mod cli;
pub mod commands;
pub mod config;
pub mod cookie_file;
pub mod db;
pub mod descriptions;
pub mod detect;
pub mod library_transfer;
pub mod models;
pub mod part_links;
pub mod player;
pub mod poll;
pub mod proc;
pub mod quality;
pub mod recs;
pub mod removed;
pub mod queue;
pub mod resolve;
pub mod rss;
pub mod search;
pub mod siblings;
pub mod sync;
pub mod tools;
pub mod transfer;
pub mod tray;
pub mod upload_date;
pub mod watch_page;
pub mod window;
pub mod ytdlp;

use std::sync::Arc;
use tauri::Manager;

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        // First, before anything else has been built: a second launch must be
        // turned away before it registers a tray of its own. Two copies share
        // the tray id, and therefore the same
        // `$XDG_RUNTIME_DIR/tray-icon/tray-icon-mytube-<n>.png` -- each one's
        // `set_icon` deletes the file the other's indicator is still pointing
        // at, so one of the two icons goes blank and stops badging. They also
        // both poll and both write the same SQLite file.
        //
        // Launching mytube again is how you ask for the window back, so that
        // is what it does.
        .plugin(tauri_plugin_single_instance::init(|app, _argv, _cwd| {
            tray::show_window(app);
        }))
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_dialog::init())
        .setup(|app| {
            config::ensure_dirs()?;
            let settings = config::load().unwrap_or_default();
            // Off the main thread: the download directory is often on a disk
            // that spins down, and waking it here held the first paint for
            // seconds. Nothing waits on it -- `queue::run_one` creates the
            // directory itself before every download.
            let download_dir = settings.download_dir.clone();
            std::thread::spawn(move || {
                std::fs::create_dir_all(download_dir).ok();
            });
            // What a crash or a forced quit left in the private temp
            // directories of earlier runs' yt-dlp (`proc::Scratch`). A thread
            // of its own: nothing waits on it.
            std::thread::spawn(proc::sweep_stale_scratch);

            // The tray first: `window::track` asks whether one exists before it
            // turns a close into a hide. Only logged on failure — an app with
            // no tray is worth having, and it then closes the ordinary way.
            if let Err(err) = tray::init(app.handle()) {
                eprintln!("mytube: no tray icon: {err}");
            }

            // Before the database and the poller: the window is created hidden,
            // so nothing is on screen until this shows it.
            if let Some(win) = window::main_window(app.handle()) {
                window::restore(&win, &settings);
                window::track(&win, window::Geometry::from_settings(&settings));
            }

            let db = Arc::new(db::Db::open(&config::db_path())?);
            // A yt-dlp child never survives an app restart.
            db.reset_stale_downloads()?;

            let http = reqwest::Client::builder()
                .timeout(std::time::Duration::from_secs(30))
                .build()?;

            let tools = tools::Tools::new(tools::bin_dir(), http.clone());
            tools.set_app(app.handle().clone());

            let queue = Arc::new(queue::Queue::new(
                db.clone(),
                app.handle().clone(),
                settings.max_concurrent_downloads,
                tools.clone(),
            ));

            let state = Arc::new(poll::AppState {
                db,
                http,
                queue,
                poll_lock: Arc::new(tokio::sync::Mutex::new(())),
                tools,
            });
            app.manage(state.clone());

            // Cloud sync, on a clock of its own: a minute's timer, or a nudge
            // from `sync_nudge` / `sync_now`. It does nothing at all while sync is off, and
            // its first wake is the startup pull.
            let syncer = Arc::new(sync::Syncer::new(sync::state::path()));
            app.manage(syncer.clone());
            tauri::async_runtime::spawn(sync::run_clock(
                app.handle().clone(),
                state.clone(),
                syncer,
            ));

            // Startup poll, then a repeating background timer.
            let handle = app.handle().clone();
            // The external tools, on a clock of their own rather than the
            // poll's: a first run downloads ~150 MB, and the startup poll must
            // not sit behind that -- its RSS half needs no tool at all, and a
            // listing that fails for want of yt-dlp is already swallowed.
            // Hourly is often enough to retry a failed install; the update
            // check inside `maybe_update` is itself gated to once a day.
            let tools_state = state.clone();
            tauri::async_runtime::spawn(async move {
                loop {
                    let s = config::load().unwrap_or_default();
                    tools_state.tools.ensure_all(&s).await;
                    tools_state.tools.maybe_update(&s).await;
                    tokio::time::sleep(std::time::Duration::from_secs(3600)).await;
                }
            });

            // MyTube's own releases, on a third clock. The first check waits a
            // minute so it never competes with the startup poll or a first
            // run's tool downloads; after that hourly, which only reads a file
            // -- `app_update::tick` asks GitHub at most once a day. Not folded
            // into the tools loop: `ensure_all` can spend minutes downloading,
            // and that would hold the check up behind it.
            let update_app = app.handle().clone();
            let update_http = state.http.clone();
            tauri::async_runtime::spawn(async move {
                tokio::time::sleep(std::time::Duration::from_secs(60)).await;
                loop {
                    let s = config::load().unwrap_or_default();
                    app_update::tick(&update_app, &update_http, &s).await;
                    tokio::time::sleep(std::time::Duration::from_secs(3600)).await;
                }
            });

            // The descriptions no source has given yet, one watch page at a
            // time on a clock of its own -- see `descriptions` for the pace.
            tauri::async_runtime::spawn(descriptions::run(state.clone()));

            // Recommendations: one watch page per new subscription video, one
            // check per candidate channel, on the same pace -- see `recs`.
            tauri::async_runtime::spawn(recs::run(state.clone()));

            // Auto-clear: each subscription's whole uploads playlist, once a
            // day, at random times -- see `removed`.
            tauri::async_runtime::spawn(removed::run(state.clone(), app.handle().clone()));

            tauri::async_runtime::spawn(async move {
                // Replaces absent and approximate-bucket dates with real ones.
                let fixed = poll::repair_dates(&state).await;
                if fixed > 0 {
                    eprintln!("mytube: corrected {fixed} upload dates");
                }
                if settings.poll_on_startup {
                    let channels = state.db.list_subscribed_channels().unwrap_or_default();
                    if !channels.is_empty() {
                        poll::poll_channels(&state, &handle, channels).await;
                    }
                }
                loop {
                    let mins = config::load()
                        .map(|s| s.poll_interval_minutes)
                        .unwrap_or(30);
                    tokio::time::sleep(std::time::Duration::from_secs(mins * 60)).await;
                    let channels = state.db.list_subscribed_channels().unwrap_or_default();
                    if !channels.is_empty() {
                        poll::poll_channels(&state, &handle, channels).await;
                    }
                }
            });
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            commands::get_settings,
            commands::save_settings,
            commands::save_view_state,
            commands::list_channels,
            commands::add_channel,
            commands::add_video,
            commands::classify_add_input,
            commands::preview_add,
            commands::add_playlist,
            commands::remove_channel,
            commands::list_recommendations,
            commands::dismiss_recommendation,
            commands::import_takeout_csv,
            commands::preview_takeout_csv,
            commands::set_video_hidden,
            commands::set_series_hidden,
            commands::set_series_auto_download,
            commands::delete_video,
            commands::subscription_stats,
            commands::feed_stats,
            commands::poll_all,
            commands::poll_channel,
            commands::set_channel_member,
            commands::auto_download_backlog_count,
            commands::set_channel_auto_download,
            commands::list_videos,
            commands::list_video_groups,
            commands::mark_siblings,
            commands::unlink_siblings,
            commands::set_watched,
            commands::set_watch_later,
            commands::set_series_watch_later,
            commands::enqueue_download,
            commands::enqueue_downloads,
            commands::download_series,
            commands::probe_formats,
            commands::cancel_download,
            commands::open_in_player,
            commands::delete_download,
            commands::transfer_estimate,
            commands::export_config,
            commands::read_archive,
            commands::import_config,
            commands::detect_players,
            commands::detect_browsers,
            commands::inspect_cookies_file,
            commands::open_full_disk_access,
            commands::tools_status,
            commands::tools_update_now,
            commands::app_version_info,
            commands::check_app_update_now,
            commands::sync_status,
            commands::sync_turn_on,
            commands::sync_join,
            commands::sync_leave,
            commands::sync_nudge,
            commands::sync_now,
        ])
        .build(tauri::generate_context!())
        .expect("error while building tauri application")
        .run(|app, event| match event {
            // Cmd+Q on macOS ends the loop without closing the window, so this
            // is the only event that sees it; `save_on_exit` skips every exit
            // that has already saved through `CloseRequested`.
            tauri::RunEvent::Exit => window::save_on_exit(app),
            // A Dock click. With the window closed to the tray it is the
            // obvious way back, and without this it would do nothing at all.
            #[cfg(target_os = "macos")]
            tauri::RunEvent::Reopen { .. } => tray::show_window(app),
            _ => {}
        });
}
