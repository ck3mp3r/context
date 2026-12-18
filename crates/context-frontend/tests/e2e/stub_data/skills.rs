//! The fixture skill row and its list page.

use crate::fixture::{PROJECT_ID, SKILL_ID};

/// The fixture skill, so the project dashboard lists a card to open the skill detail surface.
pub(crate) fn skill_record() -> String {
    format!(
        "{{\"id\":\"{SKILL_ID}\",\"name\":\"E2E Fixture Skill\",\"description\":\"Fixture skill served by the e2e harness.\",\"content\":\"Fixture skill body.\",\"tags\":[\"e2e\"],\"project_ids\":[\"{PROJECT_ID}\"],\"created_at\":\"2026-01-01 00:00:00\",\"updated_at\":\"2026-01-01 00:00:00\"}}"
    )
}

pub(crate) fn skill_page() -> String {
    format!(
        "{{\"items\":[{}],\"total\":1,\"limit\":12,\"offset\":0}}",
        skill_record()
    )
}
