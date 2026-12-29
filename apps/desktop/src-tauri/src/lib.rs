// SPDX-License-Identifier: GPL-3.0-or-later
//! Tauri shell: the one-window GUI over the pipeline.

mod wrap;

use std::sync::Mutex;

use tauri::Manager;

// Enforce the former opener scope in the host, before invoking the OS.
fn checked_link(raw: &str) -> Result<tauri::Url, String> {
    let url = tauri::Url::parse(raw).map_err(|_| "Invalid URL")?;
    if url.scheme() != "https" || url.host_str().is_none() || !raw.starts_with("https://") {
        return Err("Only HTTPS links are allowed".into());
    }
    Ok(url)
}

#[tauri::command]
fn open_https(url: String) -> Result<(), String> {
    open::that_detached(checked_link(&url)?.as_str()).map_err(|e| e.to_string())
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    // EPUBs passed on the command line (or dropped on the app icon) open in the list;
    // `--export-to DIR` converts them straight away.
    let args: Vec<String> = std::env::args().skip(1).collect();
    let (preload, preload_target) = deckle_app::commands::parse_cli_args(&args);
    let start_tab = if args.iter().any(|a| a == "--daily") {
        "daily"
    } else if args.iter().any(|a| a == "--kindle") {
        "kindle"
    } else {
        "books"
    };
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_process::init())
        .plugin(tauri_plugin_updater::Builder::new().build())
        .setup(move |app| {
            let settings_file = wrap::settings_file(app.handle());
            let devices_file = wrap::devices_file(app.handle());
            app.manage(deckle_app::state::AppState {
                settings_file,
                devices_file,
                preload: Mutex::new(preload.clone()),
                preload_target: Mutex::new(preload_target.clone()),
                start_tab,
                keys: deckle_app::state::system_keys(),
            });
            // A watcher still on the build this app replaced lacks its new routes (#234).
            std::thread::spawn(|| {
                if let Err(e) = deckle_digest::schedule::refresh_watcher() {
                    eprintln!("watcher: can't restart it on this build: {e}");
                }
            });
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            open_https,
            wrap::app_version,
            wrap::capabilities,
            wrap::take_preloaded_books,
            wrap::take_preloaded_target,
            wrap::inspect_books,
            wrap::bind_books,
            wrap::import_articles,
            wrap::list_devices,
            wrap::set_device_options,
            wrap::name_kindle,
            wrap::set_kindle_paper,
            wrap::plan_books,
            wrap::previewer_status,
            wrap::get_settings,
            wrap::set_settings,
            wrap::set_illustrations_key,
            wrap::run_books,
            wrap::reveal,
            wrap::start_tab,
            wrap::cookbook_preview,
            wrap::cookbook_add,
            wrap::cookbook_book,
            wrap::cookbook_update,
            wrap::cookbook_remove,
            wrap::cookbook_save_config,
            wrap::cookbook_send_now,
            wrap::cookbook_preview_book,
            wrap::cookbook_delivery,
            wrap::cookbook_set_kindle,
            wrap::cookbook_illustrate,
            wrap::cookbook_illustrate_stop,
            wrap::llm_recommended,
            wrap::llm_check,
            wrap::llm_pull,
            wrap::llm_pull_stop,
            wrap::puzzles_kinds,
            wrap::puzzles_preview,
            wrap::puzzles_make,
            wrap::puzzles_list,
            wrap::puzzles_send,
            wrap::puzzles_sources,
            wrap::puzzles_bundle_targets,
            wrap::puzzles_sunday_get,
            wrap::puzzles_sunday_set,
            wrap::daily_state,
            wrap::papers_list,
            wrap::masthead_missing,
            wrap::paper_create,
            wrap::daily_setup,
            wrap::daily_save,
            wrap::press_setup,
            wrap::daily_day_preview,
            wrap::geocode,
            wrap::reading_list,
            wrap::reading_save,
            wrap::reading_remove,
            wrap::bookmarklet,
            wrap::bookmarklet_page_open,
            wrap::recipe_bookmarklet,
            wrap::edition_preview,
            wrap::daily_run,
            wrap::schedule_get,
            wrap::schedule_set,
            wrap::email_status,
            wrap::email_set_password,
            wrap::reader_server_status,
            wrap::readers_backup,
            wrap::readers_edit,
            wrap::readers_last_backup,
            wrap::readers_library,
            wrap::readers_list,
            wrap::readers_remove,
            wrap::koreader_status,
            wrap::koreader_preview,
            wrap::koreader_install,
            wrap::koreader_update,
            wrap::koreader_remove,
            wrap::koreader_rollback,
            wrap::koreader_set_enabled,
            wrap::koreader_set_patches,
            wrap::koreader_store_list,
            wrap::koreader_store_search,
            wrap::koreader_store_readme,
            wrap::koreader_store_updates,
            wrap::reader_server_set_password,
            wrap::shelves_apply,
            wrap::shelves_kobo_ok,
            wrap::shelves_set,
            wrap::shelves_status,
            wrap::calibre_create_columns,
            wrap::calibre_set_password,
            wrap::calibre_writeback_confirm,
            wrap::calibre_writeback_set,
            wrap::calibre_writeback_status,
            wrap::calibre_writeback_write,
            wrap::wireless_cancel,
            wrap::wireless_queue,
            wrap::wireless_remove,
            wrap::wireless_set_password,
            wrap::wireless_status,
            wrap::email_test,
            wrap::subscriptions_status,
            wrap::subscription_set_password,
            wrap::subscription_test,
            wrap::subscription_forget,
            wrap::library_status,
            wrap::library_catalog,
            wrap::library_search,
            wrap::library_covers,
            wrap::workshop_preview,
            wrap::workshop_save,
            wrap::directors_cut,
            wrap::book_preflight,
            wrap::cover_candidates,
            wrap::cover_fetch,
            wrap::library_fix_details,
            wrap::library_read_details,
            wrap::library_suggest_details,
            wrap::library_sent_kindles,
            wrap::library_watch_set,
            wrap::library_watch_scan,
            wrap::library_set,
            wrap::device_books,
            wrap::device_remove,
            wrap::device_remove_many,
            wrap::device_backup,
            wrap::device_restore,
            wrap::device_upgrades,
            wrap::device_edit_source,
            wrap::device_put_back,
            wrap::device_rebuild,
            wrap::library_sources,
            wrap::library_sources_set,
            wrap::highlights_status,
            wrap::highlights_set,
            wrap::highlights_write,
            wrap::words_anki,
            wrap::readership_report,
            wrap::readership_apply,
            wrap::readership_dismiss,
            wrap::readership_set,
            wrap::interests_accept,
            wrap::interests_dismiss,
            wrap::morgue_month,
            wrap::morgue_search,
            wrap::morgue_show,
            wrap::morgue_send,
            wrap::morgue_open,
            wrap::shelf_status,
            wrap::shelf_forget,
            wrap::shelf_set,
            wrap::daily_edit,
            wrap::serial_evidence,
            wrap::serial_atlas,
            wrap::serial_profiles,
            wrap::serial_collect,
            wrap::daily_serial,
            wrap::daily_magazine,
            wrap::daily_pen,
            wrap::pen_drop,
            wrap::daily_pen_preview,
            wrap::daily_press,
            wrap::daily_press_page,
            wrap::daily_proof,
            wrap::time_machine,
            wrap::time_machine_export,
            wrap::daily_next,
            wrap::daily_next_refresh,
            wrap::press_stop,
        ])
        .run(tauri::generate_context!())
        .expect("error while running Deckle");
}

#[test]
fn desktop_links_only_accept_https() {
    assert_eq!(
        checked_link("https://example.org/a b").unwrap().as_str(),
        "https://example.org/a%20b"
    );
    for raw in [
        "https://",
        "https:relative",
        "file:///tmp/test",
        "http://example.org",
        "javascript:void(0)",
        "--help",
    ] {
        assert!(checked_link(raw).is_err());
    }
}
