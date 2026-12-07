mod commands;
mod lan_sync;
mod state;
mod stickers;

use state::AppState;
use tauri::Manager;

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .setup(|app| {
            let app_data_dir = match app.path().app_data_dir() {
                Ok(dir) => {
                    std::fs::create_dir_all(&dir)?;
                    Some(dir)
                }
                Err(_) => None,
            };

            let db_url = match &app_data_dir {
                Some(dir) => {
                    let db_path = dir.join("mellowlight.db");
                    format!("sqlite:{}", db_path.to_string_lossy().replace('\\', "/"))
                }
                None => "sqlite::memory:".to_string(),
            };

            let app_state = tauri::async_runtime::block_on(AppState::init(&db_url, app_data_dir))
                .map_err(|e| std::io::Error::new(std::io::ErrorKind::Other, e.to_string()))?;

            app.manage(app_state);
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            commands::get_platform_info,
            commands::list_characters,
            commands::list_world_books,
            commands::upsert_character,
            commands::list_sessions,
            commands::create_session,
            commands::update_session_persona,
            commands::list_messages,
            commands::send_message,
            commands::switch_message_branch,
            commands::list_providers,
            commands::upsert_provider,
            commands::trigger_scene_illustration,
            commands::generate_character_from_doc,
            commands::generate_user_persona,
            commands::test_provider_connection,
            commands::get_vault_status,
            commands::unlock_vault,
            commands::lock_vault,
            commands::set_vault_master_password,
            commands::export_encrypted_vault,
            commands::import_encrypted_vault,
            commands::get_consistency_config,
            commands::update_consistency_config,
            commands::preview_consistency_workflow,
            commands::edit_message,
            commands::regenerate_message,
            commands::delete_message,
            commands::delete_session,
            commands::delete_character,
            commands::delete_provider,
            commands::list_media_providers,
            commands::upsert_media_provider,
            commands::delete_media_provider,
            commands::test_media_provider_connection,
            commands::list_session_memories,
            commands::get_memory_budget_stats,
            commands::consolidate_session_memories,
            commands::delete_memory_entry,
            commands::get_model_tier_config,
            commands::update_model_tier_config,
            commands::auto_tune_low_tier_model,
            commands::compile_character_low_tier_guide,
            commands::get_lan_sync_state,
            commands::set_lan_sync_config,
            commands::scan_lan_devices,
            commands::add_manual_lan_peer,
            commands::request_lan_pair,
            commands::respond_lan_pair,
            commands::unpair_lan_device,
            commands::sync_with_lan_peer,
            stickers::get_sticker_settings,
            stickers::set_sticker_settings,
            stickers::classify_sticker,
            stickers::confirm_sticker,
            stickers::list_stickers,
            stickers::get_sticker_image,
        ])
        .run(tauri::generate_context!())
        .expect("error while running Mellowlight tauri application");
}
