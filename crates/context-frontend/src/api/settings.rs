use super::*;

/// Read the stored values, the built-in defaults, and the running config.
pub async fn get() -> Result<SettingsPayload> {
    let url = format!("{}/settings", API_BASE);
    handle_response(Request::get(&url)).await
}

/// Replace the stored values; the response is the updated triple.
pub async fn put(values: &SettingsValues) -> Result<SettingsPayload> {
    let url = format!("{}/settings", API_BASE);
    let request = Request::put(&url)
        .json(values)
        .map_err(|e| ApiClientError::Deserialization(e.to_string()))?;
    let response = request
        .send()
        .await
        .map_err(|e| ApiClientError::Network(e.to_string()))?;
    parse_response(response).await
}
