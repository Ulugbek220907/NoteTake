use chrono::Local;
use mindhabit_brain::embeddings::count_indexed_notes;
use mindhabit_brain::{
    BrainAnswer, BrainEmbedder, BrainSearchHit, BrainStatus, InsightsReport, RelatedNote,
    answer_with_context, find_related_notes, generate_insights, hybrid_search,
    list_local_gguf_models, prepare_brain_context, sync_note_embeddings,
};
use mindhabit_core::{
    CoreDb, CreateHabitInput, DailyCheckin, Habit, HabitLog, HeatmapDay, ImportStats, Note,
    NoteFilter, TodayDashboard, UpdateHabitInput, UpsertNoteInput,
};
use serde::Serialize;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use tauri::{AppHandle, Emitter, Manager, State};
use tauri_plugin_fs::{FilePath, FsExt, OpenOptions};

pub struct AppState {
    db: Arc<Mutex<CoreDb>>,
    embedder: Arc<Mutex<BrainEmbedder>>,
    models_dir: PathBuf,
}

#[derive(Debug, Clone, Serialize)]
struct DownloadProgress {
    kind: String,
    file: String,
    downloaded_bytes: u64,
    total_bytes: Option<u64>,
    done: bool,
}

fn today_local() -> String {
    Local::now().format("%Y-%m-%d").to_string()
}

fn lock_db(db: &Arc<Mutex<CoreDb>>) -> Result<std::sync::MutexGuard<'_, CoreDb>, String> {
    db.lock().map_err(|_| "database lock poisoned".to_string())
}

fn lock_embedder(
    embedder: &Arc<Mutex<BrainEmbedder>>,
) -> Result<std::sync::MutexGuard<'_, BrainEmbedder>, String> {
    embedder
        .lock()
        .map_err(|_| "embedder lock poisoned".to_string())
}

fn to_file_path(source: &str) -> FilePath {
    source
        .parse::<FilePath>()
        .unwrap_or_else(|_| FilePath::Path(PathBuf::from(source)))
}

/// Best-effort human file name from a path or an Android `content://` URI
/// (whose last segment is a percent-encoded document id like `primary%3ADownload%2Fm.gguf`).
fn display_name_from_source(source: &str) -> String {
    let last = source.rsplit('/').next().unwrap_or(source);
    let decoded = percent_decode(last);
    decoded
        .rsplit(['/', ':', '\\'])
        .next()
        .filter(|s| !s.is_empty())
        .unwrap_or("imported-model.gguf")
        .to_string()
}

fn percent_decode(input: &str) -> String {
    let bytes = input.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            if let Some(v) = std::str::from_utf8(&bytes[i + 1..i + 3])
                .ok()
                .and_then(|h| u8::from_str_radix(h, 16).ok())
            {
                out.push(v);
                i += 3;
                continue;
            }
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

#[tauri::command]
fn get_today_dashboard(
    state: State<'_, AppState>,
    date: Option<String>,
) -> Result<TodayDashboard, String> {
    let target = date.unwrap_or_else(today_local);
    let db = lock_db(&state.db)?;
    db.get_today_dashboard(&target).map_err(|e| e.to_string())
}

#[tauri::command]
fn list_habits(
    state: State<'_, AppState>,
    include_archived: bool,
) -> Result<Vec<Habit>, String> {
    let db = lock_db(&state.db)?;
    db.list_habits(include_archived).map_err(|e| e.to_string())
}

#[tauri::command]
fn create_habit(state: State<'_, AppState>, input: CreateHabitInput) -> Result<Habit, String> {
    let mut db = lock_db(&state.db)?;
    db.create_habit(input).map_err(|e| e.to_string())
}

#[tauri::command]
fn update_habit(state: State<'_, AppState>, input: UpdateHabitInput) -> Result<Habit, String> {
    let mut db = lock_db(&state.db)?;
    db.update_habit(input).map_err(|e| e.to_string())
}

#[tauri::command]
fn delete_habit(state: State<'_, AppState>, habit_id: String) -> Result<(), String> {
    let mut db = lock_db(&state.db)?;
    db.delete_habit(&habit_id).map_err(|e| e.to_string())
}

#[tauri::command]
fn toggle_boolean_habit(
    state: State<'_, AppState>,
    habit_id: String,
    date: String,
) -> Result<bool, String> {
    let mut db = lock_db(&state.db)?;
    db.toggle_boolean_habit(&habit_id, &date)
        .map_err(|e| e.to_string())
}

#[tauri::command]
fn log_habit(
    state: State<'_, AppState>,
    habit_id: String,
    date: String,
    value: f64,
    duration_secs: i64,
    note_id: Option<String>,
) -> Result<HabitLog, String> {
    let mut db = lock_db(&state.db)?;
    db.log_habit(&habit_id, &date, value, duration_secs, note_id.as_deref())
        .map_err(|e| e.to_string())
}

#[tauri::command]
fn clear_habit_logs_for_date(
    state: State<'_, AppState>,
    habit_id: String,
    date: String,
) -> Result<(), String> {
    let mut db = lock_db(&state.db)?;
    db.clear_habit_logs_for_date(&habit_id, &date)
        .map_err(|e| e.to_string())
}

#[tauri::command]
fn start_timer(state: State<'_, AppState>, habit_id: String) -> Result<i64, String> {
    let mut db = lock_db(&state.db)?;
    db.start_timer(&habit_id, None).map_err(|e| e.to_string())
}

#[tauri::command]
fn stop_timer(
    state: State<'_, AppState>,
    habit_id: String,
    date: String,
) -> Result<HabitLog, String> {
    let mut db = lock_db(&state.db)?;
    db.stop_timer(&habit_id, &date, None)
        .map_err(|e| e.to_string())
}

#[tauri::command]
fn cancel_timer(state: State<'_, AppState>, habit_id: String) -> Result<(), String> {
    let mut db = lock_db(&state.db)?;
    db.cancel_timer(&habit_id).map_err(|e| e.to_string())
}

#[tauri::command]
fn get_heatmap(
    state: State<'_, AppState>,
    end_date: Option<String>,
    days: Option<u32>,
) -> Result<Vec<HeatmapDay>, String> {
    let end = end_date.unwrap_or_else(today_local);
    let db = lock_db(&state.db)?;
    db.get_heatmap(&end, days.unwrap_or(91))
        .map_err(|e| e.to_string())
}

#[tauri::command]
fn upsert_checkin(
    state: State<'_, AppState>,
    date: String,
    mood: Option<u8>,
    energy: Option<u8>,
    summary: String,
) -> Result<DailyCheckin, String> {
    let mut db = lock_db(&state.db)?;
    db.upsert_checkin(&date, mood, energy, &summary)
        .map_err(|e| e.to_string())
}

#[tauri::command]
fn list_notes(
    state: State<'_, AppState>,
    filter: Option<NoteFilter>,
) -> Result<Vec<Note>, String> {
    let db = lock_db(&state.db)?;
    db.list_notes(filter.unwrap_or_default())
        .map_err(|e| e.to_string())
}

#[tauri::command]
fn get_note(state: State<'_, AppState>, id: String) -> Result<Note, String> {
    let db = lock_db(&state.db)?;
    db.get_note(&id).map_err(|e| e.to_string())
}

#[tauri::command]
async fn upsert_note(state: State<'_, AppState>, input: UpsertNoteInput) -> Result<Note, String> {
    let db_arc = Arc::clone(&state.db);
    let emb_arc = Arc::clone(&state.embedder);

    tauri::async_runtime::spawn_blocking(move || {
        let mut db = lock_db(&db_arc)?;
        let note = db.upsert_note(input).map_err(|e| e.to_string())?;
        let embedder = lock_embedder(&emb_arc)?;
        let _ = sync_note_embeddings(&mut db, &embedder);
        Ok(note)
    })
    .await
    .map_err(|e| format!("task failed: {e}"))?
}

#[tauri::command]
fn delete_note(state: State<'_, AppState>, id: String) -> Result<(), String> {
    let mut db = lock_db(&state.db)?;
    db.delete_note(&id).map_err(|e| e.to_string())
}

#[tauri::command]
fn list_all_tags(state: State<'_, AppState>) -> Result<Vec<String>, String> {
    let db = lock_db(&state.db)?;
    db.list_all_tags().map_err(|e| e.to_string())
}

#[tauri::command]
fn get_brain_status(state: State<'_, AppState>) -> Result<BrainStatus, String> {
    let db = lock_db(&state.db)?;
    let embedder = lock_embedder(&state.embedder)?;
    let model_id = embedder.model_id();
    let total_notes = db
        .list_notes(NoteFilter {
            limit: Some(50_000),
            ..Default::default()
        })
        .map_err(|e| e.to_string())?
        .len();
    let indexed_notes = count_indexed_notes(&db, model_id).map_err(|e| e.to_string())?;
    let gguf_models = list_local_gguf_models(&state.models_dir).map_err(|e| e.to_string())?;

    Ok(BrainStatus {
        embedding_engine: model_id.to_string(),
        neural_model_installed: embedder.is_neural(),
        indexed_notes,
        total_notes,
        llm_supported: cfg!(feature = "llm"),
        gguf_models,
    })
}

#[tauri::command]
async fn search_brain(
    state: State<'_, AppState>,
    query: String,
    limit: Option<usize>,
) -> Result<Vec<BrainSearchHit>, String> {
    let db_arc = Arc::clone(&state.db);
    let emb_arc = Arc::clone(&state.embedder);

    tauri::async_runtime::spawn_blocking(move || {
        let mut db = lock_db(&db_arc)?;
        let embedder = lock_embedder(&emb_arc)?;
        hybrid_search(&mut db, &embedder, &query, limit.unwrap_or(15)).map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| format!("task failed: {e}"))?
}

#[tauri::command]
async fn get_related_notes(
    state: State<'_, AppState>,
    note_id: String,
    limit: Option<usize>,
) -> Result<Vec<RelatedNote>, String> {
    let db_arc = Arc::clone(&state.db);
    let emb_arc = Arc::clone(&state.embedder);

    tauri::async_runtime::spawn_blocking(move || {
        let mut db = lock_db(&db_arc)?;
        let embedder = lock_embedder(&emb_arc)?;
        find_related_notes(&mut db, &embedder, &note_id, limit.unwrap_or(5))
            .map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| format!("task failed: {e}"))?
}

#[tauri::command]
fn get_insights(state: State<'_, AppState>, date: Option<String>) -> Result<InsightsReport, String> {
    let target = date.unwrap_or_else(today_local);
    let db = lock_db(&state.db)?;
    generate_insights(&db, &target).map_err(|e| e.to_string())
}

#[tauri::command]
async fn ask_brain(
    state: State<'_, AppState>,
    question: String,
    date: Option<String>,
    model_filename: Option<String>,
) -> Result<BrainAnswer, String> {
    let db_arc = Arc::clone(&state.db);
    let emb_arc = Arc::clone(&state.embedder);
    let models_dir = state.models_dir.clone();
    let target = date.unwrap_or_else(today_local);

    tauri::async_runtime::spawn_blocking(move || {
        let started = std::time::Instant::now();
        // Hold the locks only for retrieval; the LLM run happens without them so
        // the rest of the app stays responsive while the model is thinking.
        let ctx = {
            let mut db = lock_db(&db_arc)?;
            let embedder = lock_embedder(&emb_arc)?;
            prepare_brain_context(&mut db, &embedder, &target, &question)
                .map_err(|e| e.to_string())?
        };
        answer_with_context(&models_dir, ctx, model_filename.as_deref(), started)
            .map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| format!("task failed: {e}"))?
}

fn stream_download(app: &AppHandle, kind: &str, url: &str, dest: &Path) -> Result<(), String> {
    if let Some(parent) = dest.parent() {
        std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    let filename = dest
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("model")
        .to_string();

    let tmp_path = dest.with_extension("part");
    let result = stream_to_file(app, kind, url, &tmp_path, &filename);
    match result {
        Ok((downloaded, total_bytes)) => {
            std::fs::rename(&tmp_path, dest).map_err(|e| e.to_string())?;
            let _ = app.emit(
                "model-download-progress",
                DownloadProgress {
                    kind: kind.to_string(),
                    file: filename,
                    downloaded_bytes: downloaded,
                    total_bytes: total_bytes.or(Some(downloaded)),
                    done: true,
                },
            );
            Ok(())
        }
        Err(e) => {
            let _ = std::fs::remove_file(&tmp_path);
            Err(e)
        }
    }
}

fn stream_to_file(
    app: &AppHandle,
    kind: &str,
    url: &str,
    tmp_path: &Path,
    filename: &str,
) -> Result<(u64, Option<u64>), String> {
    let mut resp = ureq::get(url)
        .call()
        .map_err(|e| format!("download failed ({url}): {e}"))?;

    let total_bytes = resp.body().content_length();
    let mut reader = resp.body_mut().as_reader();
    let mut out = std::fs::File::create(tmp_path).map_err(|e| e.to_string())?;

    let mut buf = vec![0u8; 64 * 1024];
    let mut downloaded: u64 = 0;
    let mut last_emit: u64 = 0;

    loop {
        let n = reader.read(&mut buf).map_err(|e| e.to_string())?;
        if n == 0 {
            break;
        }
        out.write_all(&buf[..n]).map_err(|e| e.to_string())?;
        downloaded += n as u64;

        if downloaded - last_emit >= 256 * 1024 {
            last_emit = downloaded;
            let _ = app.emit(
                "model-download-progress",
                DownloadProgress {
                    kind: kind.to_string(),
                    file: filename.to_string(),
                    downloaded_bytes: downloaded,
                    total_bytes,
                    done: false,
                },
            );
        }
    }

    out.flush().map_err(|e| e.to_string())?;
    if let Some(total) = total_bytes {
        if downloaded != total {
            return Err(format!("download incomplete ({downloaded} of {total} bytes)"));
        }
    }
    Ok((downloaded, total_bytes))
}

#[tauri::command]
async fn download_minilm_model(
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<BrainStatus, String> {
    let models_dir = state.models_dir.clone();
    let db_arc = Arc::clone(&state.db);
    let emb_arc = Arc::clone(&state.embedder);

    tauri::async_runtime::spawn_blocking(move || {
        let minilm_dir = models_dir.join("minilm");
        let base = "https://huggingface.co/sentence-transformers/all-MiniLM-L6-v2/resolve/main";
        for file in ["config.json", "tokenizer.json", "model.safetensors"] {
            let url = format!("{base}/{file}");
            let dest = minilm_dir.join(file);
            stream_download(&app, "minilm", &url, &dest)?;
        }

        let new_embedder = BrainEmbedder::load(&models_dir);
        let mut db = lock_db(&db_arc)?;
        let _ = sync_note_embeddings(&mut db, &new_embedder);
        let model_id = new_embedder.model_id().to_string();
        let neural_installed = new_embedder.is_neural();
        {
            let mut guard = lock_embedder(&emb_arc)?;
            *guard = new_embedder;
        }

        let total_notes = db
            .list_notes(NoteFilter {
                limit: Some(50_000),
                ..Default::default()
            })
            .map_err(|e| e.to_string())?
            .len();
        let indexed_notes = count_indexed_notes(&db, &model_id).map_err(|e| e.to_string())?;
        let gguf_models = list_local_gguf_models(&models_dir).map_err(|e| e.to_string())?;

        Ok(BrainStatus {
            embedding_engine: model_id,
            neural_model_installed: neural_installed,
            indexed_notes,
            total_notes,
            llm_supported: cfg!(feature = "llm"),
            gguf_models,
        })
    })
    .await
    .map_err(|e| format!("task failed: {e}"))?
}

#[tauri::command]
async fn download_gguf_preset(
    app: AppHandle,
    state: State<'_, AppState>,
    preset: String,
) -> Result<String, String> {
    let models_dir = state.models_dir.clone();

    tauri::async_runtime::spawn_blocking(move || {
        let (filename, url) = match preset.as_str() {
            "smollm2-360m" => (
                "SmolLM2-360M-Instruct-Q4_K_M.gguf",
                "https://huggingface.co/bartowski/SmolLM2-360M-Instruct-GGUF/resolve/main/SmolLM2-360M-Instruct-Q4_K_M.gguf",
            ),
            "qwen2.5-0.5b" => (
                "qwen2.5-0.5b-instruct-q4_k_m.gguf",
                "https://huggingface.co/Qwen/Qwen2.5-0.5B-Instruct-GGUF/resolve/main/qwen2.5-0.5b-instruct-q4_k_m.gguf",
            ),
            _ => return Err(format!("unknown model preset '{preset}'")),
        };

        let dest = models_dir.join("gguf").join(filename);
        stream_download(&app, "gguf", url, &dest)?;
        Ok(filename.to_string())
    })
    .await
    .map_err(|e| format!("task failed: {e}"))?
}

#[tauri::command]
async fn import_local_gguf(
    app: AppHandle,
    state: State<'_, AppState>,
    source: String,
    filename: Option<String>,
) -> Result<String, String> {
    let models_dir = state.models_dir.clone();

    tauri::async_runtime::spawn_blocking(move || {
        let fp = to_file_path(&source);
        let mut opts = OpenOptions::new();
        opts.read(true);
        let mut src_file = app
            .fs()
            .open(fp, opts)
            .map_err(|e| format!("failed to open selected file: {e}"))?;

        let mut magic = [0u8; 4];
        src_file
            .read_exact(&mut magic)
            .map_err(|_| "selected file is too small to be a GGUF model".to_string())?;
        if &magic != b"GGUF" {
            return Err("selected file is not a GGUF model".into());
        }

        let raw_name = filename
            .filter(|s| !s.trim().is_empty())
            .unwrap_or_else(|| display_name_from_source(&source));

        let sanitized: String = raw_name
            .chars()
            .map(|c| {
                if c.is_ascii_alphanumeric() || c == '.' || c == '-' || c == '_' {
                    c
                } else {
                    '_'
                }
            })
            .collect();
        let sanitized = sanitized.trim_matches('.').to_string();
        let sanitized = if sanitized.is_empty() {
            "imported-model".to_string()
        } else {
            sanitized
        };
        let final_name = if sanitized.to_lowercase().ends_with(".gguf") {
            sanitized
        } else {
            format!("{sanitized}.gguf")
        };

        let gguf_dir = models_dir.join("gguf");
        std::fs::create_dir_all(&gguf_dir).map_err(|e| e.to_string())?;
        let dest = gguf_dir.join(&final_name);
        let tmp = dest.with_extension("part");

        let mut dst_file = std::fs::File::create(&tmp).map_err(|e| e.to_string())?;
        let copy_result = dst_file
            .write_all(&magic)
            .and_then(|_| std::io::copy(&mut src_file, &mut dst_file).map(|_| ()));
        if let Err(e) = copy_result {
            drop(dst_file);
            let _ = std::fs::remove_file(&tmp);
            return Err(format!("failed to copy model: {e}"));
        }
        dst_file.flush().map_err(|e| e.to_string())?;
        drop(dst_file);
        std::fs::rename(&tmp, &dest).map_err(|e| e.to_string())?;

        Ok(final_name)
    })
    .await
    .map_err(|e| format!("task failed: {e}"))?
}

#[tauri::command]
fn delete_gguf_model(state: State<'_, AppState>, filename: String) -> Result<(), String> {
    if filename.contains('/') || filename.contains('\\') || filename.contains("..") {
        return Err("invalid filename".into());
    }
    let path = state.models_dir.join("gguf").join(&filename);
    if path.exists() {
        std::fs::remove_file(path).map_err(|e| e.to_string())?;
    }
    Ok(())
}

#[tauri::command]
fn export_backup_json(state: State<'_, AppState>) -> Result<String, String> {
    let db = lock_db(&state.db)?;
    db.export_json().map_err(|e| e.to_string())
}

#[tauri::command]
async fn import_backup_json(
    state: State<'_, AppState>,
    json_str: String,
    replace_existing: bool,
) -> Result<ImportStats, String> {
    let db_arc = Arc::clone(&state.db);
    let emb_arc = Arc::clone(&state.embedder);

    tauri::async_runtime::spawn_blocking(move || {
        let mut db = lock_db(&db_arc)?;
        let stats = db
            .import_json(&json_str, replace_existing)
            .map_err(|e| e.to_string())?;
        let embedder = lock_embedder(&emb_arc)?;
        let _ = sync_note_embeddings(&mut db, &embedder);
        Ok(stats)
    })
    .await
    .map_err(|e| format!("task failed: {e}"))?
}

#[tauri::command]
async fn import_backup_from_uri(
    app: AppHandle,
    state: State<'_, AppState>,
    source: String,
    replace_existing: bool,
) -> Result<ImportStats, String> {
    let db_arc = Arc::clone(&state.db);
    let emb_arc = Arc::clone(&state.embedder);

    tauri::async_runtime::spawn_blocking(move || {
        let fp = to_file_path(&source);
        let json_str = app
            .fs()
            .read_to_string(fp)
            .map_err(|e| format!("failed to read backup file: {e}"))?;
        let mut db = lock_db(&db_arc)?;
        let stats = db
            .import_json(&json_str, replace_existing)
            .map_err(|e| e.to_string())?;
        let embedder = lock_embedder(&emb_arc)?;
        let _ = sync_note_embeddings(&mut db, &embedder);
        Ok(stats)
    })
    .await
    .map_err(|e| format!("task failed: {e}"))?
}

#[tauri::command]
fn export_markdown_bundle(state: State<'_, AppState>, output_dir: String) -> Result<usize, String> {
    let db = lock_db(&state.db)?;
    db.export_markdown_bundle(Path::new(&output_dir))
        .map_err(|e| e.to_string())
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_fs::init())
        .setup(|app| {
            let data_dir = app
                .path()
                .app_data_dir()
                .map_err(|e| format!("failed to resolve app_data_dir: {e}"))?;
            let models_dir = data_dir.join("models");
            std::fs::create_dir_all(models_dir.join("minilm"))?;
            std::fs::create_dir_all(models_dir.join("gguf"))?;

            let db_path = data_dir.join("mindhabit.db");
            let mut db = CoreDb::open(&db_path)?;
            let embedder = BrainEmbedder::load(&models_dir);
            let _ = sync_note_embeddings(&mut db, &embedder);

            app.manage(AppState {
                db: Arc::new(Mutex::new(db)),
                embedder: Arc::new(Mutex::new(embedder)),
                models_dir,
            });
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            get_today_dashboard,
            list_habits,
            create_habit,
            update_habit,
            delete_habit,
            toggle_boolean_habit,
            log_habit,
            clear_habit_logs_for_date,
            start_timer,
            stop_timer,
            cancel_timer,
            get_heatmap,
            upsert_checkin,
            list_notes,
            get_note,
            upsert_note,
            delete_note,
            list_all_tags,
            get_brain_status,
            search_brain,
            get_related_notes,
            get_insights,
            ask_brain,
            download_minilm_model,
            download_gguf_preset,
            import_local_gguf,
            delete_gguf_model,
            export_backup_json,
            import_backup_json,
            import_backup_from_uri,
            export_markdown_bundle,
        ])
        .run(tauri::generate_context!())
        .expect("error while running MindHabit application");
}
