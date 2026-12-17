use super::*;

pub async fn get(id: &str) -> Result<Project> {
    let url = format!("{}/projects/{}", API_BASE, id);
    handle_response(Request::get(&url)).await
}

pub async fn delete(id: &str) -> Result<()> {
    let url = format!("{}/projects/{}", API_BASE, id);
    let response = Request::delete(&url)
        .send()
        .await
        .map_err(|e| ApiClientError::Network(e.to_string()))?;

    if response.status() >= 200 && response.status() < 300 {
        Ok(())
    } else {
        let error = response
            .json::<ApiError>()
            .await
            .map_err(|e| ApiClientError::Deserialization(e.to_string()))?;
        Err(ApiClientError::Server(error))
    }
}
