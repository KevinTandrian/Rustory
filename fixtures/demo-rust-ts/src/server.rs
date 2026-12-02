use std::collections::HashMap;

pub struct RequestContext {
    pub session_id: String,
    pub path: String,
}

pub fn handle_incoming_request(ctx: &RequestContext) -> Result<String, &'static str> {
    if ctx.session_id.trim().is_empty() {
        return Err("Session ID wajib diisi");
    }
    let mut routes = HashMap::new();
    routes.insert("/health", "OK");
    routes.insert("/api/items", "Items list");
    Ok(routes.get(ctx.path.as_str()).copied().unwrap_or("Not Found").to_string())
}
