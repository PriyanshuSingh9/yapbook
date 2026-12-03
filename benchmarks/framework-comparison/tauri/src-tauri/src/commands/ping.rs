use yapbook_core::AppResult;

/// Baseline IPC smoke-test command verifying frontend-to-Rust roundtrip.
#[tauri::command]
pub fn ping() -> AppResult<String> {
    Ok("pong".to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_ping_returns_pong() {
        let resp = ping().expect("ping succeeds");
        assert_eq!(resp, "pong");
    }
}
