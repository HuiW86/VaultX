use std::sync::Mutex;
use tauri::{AppHandle, Emitter, State};
use serde::{Deserialize, Serialize};

use crate::crypto::encryption::{self, is_sensitive_field_type};
use crate::db::queries::{self, EntrySummary, Field, FieldInput};
use crate::state::AppState;

#[derive(Debug, Deserialize)]
pub struct CreateEntryInput {
    pub vault_id: String,
    pub category: String,
    pub title: String,
    pub subtitle: Option<String>,
    pub fields: Vec<FieldInputDto>,
}

#[derive(Debug, Deserialize)]
pub struct FieldInputDto {
    pub field_type: String,
    pub label: String,
    pub value: String, // plaintext from frontend
    pub sort_order: i32,
}

#[derive(Debug, Deserialize)]
pub struct UpdateEntryInput {
    pub entry_id: String,
    pub title: Option<String>,
    pub subtitle: Option<String>,
    pub fields: Option<Vec<FieldInputDto>>,
}

/// Decrypted field for frontend display
#[derive(Debug, Serialize)]
pub struct DecryptedField {
    pub id: String,
    pub entry_id: String,
    pub field_type: String,
    pub label: String,
    pub value: String, // plaintext
    pub sort_order: i32,
    pub sensitive: bool,
}

#[derive(Debug, Serialize)]
pub struct EntryDetailResponse {
    pub entry: queries::Entry,
    pub fields: Vec<DecryptedField>,
}

fn require_unlocked(app: &AppState) -> Result<(), String> {
    if !app.is_unlocked() {
        return Err("Vault is locked".to_string());
    }
    Ok(())
}

fn encrypt_field_value(key: &[u8; 32], field_type: &str, plaintext: &str) -> Result<Vec<u8>, String> {
    if is_sensitive_field_type(field_type) {
        encryption::encrypt(key, plaintext.as_bytes())
    } else {
        Ok(plaintext.as_bytes().to_vec())
    }
}

fn decrypt_field(key: &[u8; 32], field: &Field) -> Result<DecryptedField, String> {
    let sensitive = is_sensitive_field_type(&field.field_type);
    let plaintext = if sensitive {
        let bytes = encryption::decrypt(key, &field.value)?;
        String::from_utf8(bytes).map_err(|e| format!("Invalid UTF-8: {e}"))?
    } else {
        String::from_utf8(field.value.clone()).map_err(|e| format!("Invalid UTF-8: {e}"))?
    };

    Ok(DecryptedField {
        id: field.id.clone(),
        entry_id: field.entry_id.clone(),
        field_type: field.field_type.clone(),
        label: field.label.clone(),
        value: plaintext,
        sort_order: field.sort_order,
        sensitive,
    })
}

#[tauri::command]
pub fn create_entry(input: CreateEntryInput, state: State<'_, Mutex<AppState>>) -> Result<EntrySummary, String> {
    let app = state.lock().map_err(|_| "State lock poisoned".to_string())?;
    require_unlocked(&app)?;
    let db = app.db.as_ref().unwrap();
    let key = app.dek.as_ref().unwrap();

    let fields: Result<Vec<FieldInput>, String> = input
        .fields
        .iter()
        .map(|f| {
            let encrypted = encrypt_field_value(key, &f.field_type, &f.value)?;
            Ok(FieldInput {
                field_type: f.field_type.clone(),
                label: f.label.clone(),
                value: encrypted,
                sort_order: f.sort_order,
            })
        })
        .collect();

    let result = queries::create_entry(
        db,
        &input.vault_id,
        &input.category,
        &input.title,
        input.subtitle.as_deref(),
        &fields?,
    )?;

    Ok(EntrySummary {
        id: result.entry.id,
        vault_id: result.entry.vault_id,
        category: result.entry.category,
        title: result.entry.title,
        subtitle: result.entry.subtitle,
        icon_url: result.entry.icon_url,
        favorite: result.entry.favorite,
        trashed: result.entry.trashed,
        updated_at: result.entry.updated_at,
    })
}

#[tauri::command]
pub fn get_entry(entry_id: String, state: State<'_, Mutex<AppState>>) -> Result<EntryDetailResponse, String> {
    let app = state.lock().map_err(|_| "State lock poisoned".to_string())?;
    require_unlocked(&app)?;
    let db = app.db.as_ref().unwrap();
    let key = app.dek.as_ref().unwrap();

    let entry_with_fields = queries::get_entry(db, &entry_id)?;
    let decrypted_fields: Result<Vec<DecryptedField>, String> = entry_with_fields
        .fields
        .iter()
        .map(|f| decrypt_field(key, f))
        .collect();

    Ok(EntryDetailResponse {
        entry: entry_with_fields.entry,
        fields: decrypted_fields?,
    })
}

#[tauri::command]
pub fn list_entries(
    vault_id: Option<String>,
    category: Option<String>,
    trashed: Option<bool>,
    state: State<'_, Mutex<AppState>>,
) -> Result<Vec<EntrySummary>, String> {
    let app = state.lock().map_err(|_| "State lock poisoned".to_string())?;
    require_unlocked(&app)?;
    let db = app.db.as_ref().unwrap();

    queries::list_entries(
        db,
        vault_id.as_deref(),
        category.as_deref(),
        trashed.unwrap_or(false),
    )
}

#[tauri::command]
pub fn update_entry(input: UpdateEntryInput, state: State<'_, Mutex<AppState>>) -> Result<(), String> {
    let app = state.lock().map_err(|_| "State lock poisoned".to_string())?;
    require_unlocked(&app)?;
    let db = app.db.as_ref().unwrap();
    let key = app.dek.as_ref().unwrap();

    // If fields are being updated, save old password values to history
    if let Some(ref new_fields) = input.fields {
        let old_entry = queries::get_entry(db, &input.entry_id)?;
        for old_field in &old_entry.fields {
            if old_field.field_type == "password" {
                queries::save_password_history(db, &input.entry_id, &old_field.value)?;
            }
        }

        let encrypted_fields: Result<Vec<FieldInput>, String> = new_fields
            .iter()
            .map(|f| {
                let encrypted = encrypt_field_value(key, &f.field_type, &f.value)?;
                Ok(FieldInput {
                    field_type: f.field_type.clone(),
                    label: f.label.clone(),
                    value: encrypted,
                    sort_order: f.sort_order,
                })
            })
            .collect();

        queries::update_entry(
            db,
            &input.entry_id,
            input.title.as_deref(),
            input.subtitle.as_deref(),
            Some(&encrypted_fields?),
        )?;
    } else {
        queries::update_entry(
            db,
            &input.entry_id,
            input.title.as_deref(),
            input.subtitle.as_deref(),
            None,
        )?;
    }

    Ok(())
}

#[tauri::command]
pub fn trash_entry(entry_id: String, state: State<'_, Mutex<AppState>>) -> Result<(), String> {
    let app = state.lock().map_err(|_| "State lock poisoned".to_string())?;
    require_unlocked(&app)?;
    let db = app.db.as_ref().unwrap();
    queries::trash_entry(db, &entry_id)
}

#[tauri::command]
pub fn get_category_counts(
    vault_id: Option<String>,
    state: State<'_, Mutex<AppState>>,
) -> Result<Vec<(String, i64)>, String> {
    let app = state.lock().map_err(|_| "State lock poisoned".to_string())?;
    require_unlocked(&app)?;
    let db = app.db.as_ref().unwrap();
    queries::get_category_counts(db, vault_id.as_deref())
}

#[derive(Debug, Deserialize)]
pub struct GeneratePasswordParams {
    pub length: Option<usize>,
    pub uppercase: Option<bool>,
    pub lowercase: Option<bool>,
    pub digits: Option<bool>,
    pub symbols: Option<bool>,
    pub mode: Option<String>, // "random" | "words"
    pub separator: Option<String>,
    pub word_count: Option<usize>,
}

#[derive(Debug, Serialize)]
pub struct GeneratedPassword {
    pub password: String,
    pub strength: u8, // 0-4 matching zxcvbn scores
}

// EFF short diceware word list (1296 words, ~13KB embedded)
const EFF_WORDS: &str = include_str!("../../data/eff-short-wordlist.txt");

fn eff_word_list() -> Vec<&'static str> {
    EFF_WORDS
        .lines()
        .filter_map(|line| line.split_whitespace().nth(1))
        .collect()
}

fn estimate_strength(password: &str) -> u8 {
    let len = password.len();
    let has_upper = password.chars().any(|c| c.is_ascii_uppercase());
    let has_lower = password.chars().any(|c| c.is_ascii_lowercase());
    let has_digit = password.chars().any(|c| c.is_ascii_digit());
    let has_symbol = password.chars().any(|c| !c.is_alphanumeric());
    let variety = [has_upper, has_lower, has_digit, has_symbol]
        .iter()
        .filter(|&&v| v)
        .count();

    match (len, variety) {
        (0..=7, _) => 0,
        (8..=11, 0..=1) => 1,
        (8..=11, _) => 2,
        (12..=19, 0..=2) => 2,
        (12..=19, _) => 3,
        (_, _) => 4,
    }
}

#[tauri::command]
pub fn generate_password(params: Option<GeneratePasswordParams>) -> GeneratedPassword {
    use rand::seq::SliceRandom;
    use rand::Rng;

    let params = params.unwrap_or(GeneratePasswordParams {
        length: None,
        uppercase: None,
        lowercase: None,
        digits: None,
        symbols: None,
        mode: None,
        separator: None,
        word_count: None,
    });

    let mode = params.mode.as_deref().unwrap_or("random");

    let password = if mode == "words" {
        let words = eff_word_list();
        if words.is_empty() {
            return GeneratedPassword {
                password: String::new(),
                strength: 0,
            };
        }
        let mut rng = rand::thread_rng();
        let count = params.word_count.unwrap_or(5).clamp(3, 10);
        let sep = params.separator.as_deref().unwrap_or("-");
        let selected: Vec<&str> = (0..count)
            .map(|_| *words.choose(&mut rng).unwrap())
            .collect();
        selected.join(sep)
    } else {
        let length = params.length.unwrap_or(20).clamp(8, 128);
        let use_upper = params.uppercase.unwrap_or(true);
        let use_lower = params.lowercase.unwrap_or(true);
        let use_digits = params.digits.unwrap_or(true);
        let use_symbols = params.symbols.unwrap_or(true);

        let mut charset = Vec::new();
        if use_upper {
            charset.extend_from_slice(b"ABCDEFGHIJKLMNOPQRSTUVWXYZ");
        }
        if use_lower {
            charset.extend_from_slice(b"abcdefghijklmnopqrstuvwxyz");
        }
        if use_digits {
            charset.extend_from_slice(b"0123456789");
        }
        if use_symbols {
            charset.extend_from_slice(b"!@#$%^&*()-_=+[]{}|;:,.<>?");
        }
        if charset.is_empty() {
            charset.extend_from_slice(b"abcdefghijklmnopqrstuvwxyz");
        }

        let mut rng = rand::thread_rng();
        (0..length)
            .map(|_| charset[rng.gen_range(0..charset.len())] as char)
            .collect()
    };

    let strength = estimate_strength(&password);
    GeneratedPassword { password, strength }
}

#[tauri::command]
pub fn copy_to_clipboard(
    value: String,
    clear_after_ms: Option<u64>,
    app_handle: AppHandle,
    state: State<'_, Mutex<AppState>>,
) -> Result<(), String> {
    let value = zeroize::Zeroizing::new(value);

    // The frontend never passes a timeout, so fall back to the user's setting
    // (previously a hard-coded 30s, which ignored `clipboard_clear_seconds`).
    let setting_seconds = {
        let app = state.lock().map_err(|_| "State lock poisoned".to_string())?;
        crate::commands::settings::read_settings(&app.data_dir).clipboard_clear_seconds
    };
    let timeout = crate::clipboard::resolve_timeout(clear_after_ms, setting_seconds);

    // Write to system clipboard via arboard
    let mut clipboard = arboard::Clipboard::new()
        .map_err(|e| format!("Cannot access clipboard: {e}"))?;
    clipboard
        .set_text(value.as_str())
        .map_err(|e| format!("Cannot write to clipboard: {e}"))?;
    let generation = crate::clipboard::mark_copied(&value);

    // Emit event to frontend for Toast display (0 = never cleared)
    let timeout_ms = timeout.map(|t| t.as_millis() as u64).unwrap_or(0);
    let _ = app_handle.emit("clipboard:copied", timeout_ms);

    // Clear after the timeout, but only if this is still the latest copy and the
    // clipboard still holds it (see crate::clipboard).
    if let Some(timeout) = timeout {
        std::thread::spawn(move || {
            std::thread::sleep(timeout);
            if crate::clipboard::clear_after_timeout(generation) {
                let _ = app_handle.emit("clipboard:cleared", ());
            }
        });
    }

    Ok(())
}

#[tauri::command]
pub fn list_vaults(state: State<'_, Mutex<AppState>>) -> Result<Vec<queries::Vault>, String> {
    let app = state.lock().map_err(|_| "State lock poisoned".to_string())?;
    require_unlocked(&app)?;
    let db = app.db.as_ref().unwrap();
    queries::list_vaults(db)
}
