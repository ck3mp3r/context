use super::*;

#[allow(clippy::too_many_arguments)]
pub async fn list_for_task_list(
    list_id: &str,
    limit: Option<usize>,
    offset: Option<usize>,
    status: Option<&str>,
    sort: Option<&str>,
    order: Option<&str>,
    parent_id: Option<&str>,
    task_type: Option<&str>,
    before_cursor: Option<&str>,
    after_cursor: Option<&str>,
) -> Result<Paginated<Task>> {
    let mut url = format!("{}/task-lists/{}/tasks", API_BASE, list_id);
    let mut query_params = vec![];

    if let Some(lim) = limit {
        query_params.push(format!("limit={}", lim));
    }
    if let Some(off) = offset {
        query_params.push(format!("offset={}", off));
    }
    if let Some(s) = status {
        query_params.push(format!("status={}", s));
    }
    if let Some(s) = sort {
        query_params.push(format!("sort={}", s));
    }
    if let Some(o) = order {
        query_params.push(format!("order={}", o));
    }
    if let Some(p) = parent_id {
        query_params.push(format!("parent_id={}", p));
    }
    if let Some(t) = task_type {
        query_params.push(format!("type={}", t));
    }
    if let Some(before) = before_cursor {
        query_params.push(format!("before_cursor={}", before));
    }
    if let Some(after) = after_cursor {
        query_params.push(format!("after_cursor={}", after));
    }
    query_params.push(format!("include_description={}", true));

    if !query_params.is_empty() {
        url = format!("{}?{}", url, query_params.join("&"));
    }

    handle_response(Request::get(&url)).await
}

pub async fn get(id: &str) -> Result<Task> {
    let url = format!("{}/tasks/{}", API_BASE, id);
    handle_response(Request::get(&url)).await
}
