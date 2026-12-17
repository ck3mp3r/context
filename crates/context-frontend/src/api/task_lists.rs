use super::*;

pub async fn get(id: &str) -> Result<TaskList> {
    let url = format!("{}/task-lists/{}", API_BASE, id);
    handle_response(Request::get(&url)).await
}

pub async fn get_stats(id: &str) -> Result<TaskStats> {
    let url = format!("{}/task-lists/{}/stats", API_BASE, id);
    handle_response(Request::get(&url)).await
}
