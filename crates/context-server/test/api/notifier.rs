//! Tests for ChangeNotifier pub/sub system.

use super::notifier::{ChangeNotifier, UpdateMessage};
use context_core::update::UpdateStatus;
use context_core::{Task, TaskStatus};

fn sample_task() -> Task {
    Task {
        id: "task123".to_string(),
        list_id: "list123".to_string(),
        parent_id: None,
        title: "Sample task".to_string(),
        description: Some("Sample description".to_string()),
        status: TaskStatus::InProgress,
        priority: Some(1),
        tags: vec!["kanban".to_string()],
        external_refs: Vec::new(),
        created_at: Some("2026-01-01 00:00:00".to_string()),
        updated_at: Some("2026-01-01 00:00:00".to_string()),
        deleted_at: None,
    }
}

fn task_created_message() -> UpdateMessage {
    let task = sample_task();
    UpdateMessage::TaskCreated {
        task_id: task.id.clone(),
        list_id: task.list_id.clone(),
        status: task.status.clone(),
        parent_id: task.parent_id.clone(),
        task,
    }
}

fn task_updated_message() -> UpdateMessage {
    let task = sample_task();
    UpdateMessage::TaskUpdated {
        task_id: task.id.clone(),
        list_id: task.list_id.clone(),
        status: task.status.clone(),
        parent_id: task.parent_id.clone(),
        task,
    }
}

fn task_deleted_message() -> UpdateMessage {
    UpdateMessage::TaskDeleted {
        task_id: "task123".to_string(),
        list_id: "list123".to_string(),
        status: TaskStatus::InProgress,
        parent_id: Some("parent1".to_string()),
    }
}

#[tokio::test]
async fn test_multiple_subscribers_receive_same_message() {
    let notifier = ChangeNotifier::new();
    let mut sub1 = notifier.subscribe();
    let mut sub2 = notifier.subscribe();

    let msg = UpdateMessage::NoteCreated {
        note_id: "test123".to_string(),
    };

    notifier.notify(msg.clone());

    let received1 = sub1.recv().await.unwrap();
    let received2 = sub2.recv().await.unwrap();

    assert_eq!(received1, msg);
    assert_eq!(received2, msg);
}

#[tokio::test]
async fn test_notify_with_no_subscribers_does_not_panic() {
    let notifier = ChangeNotifier::new();

    // Should not panic
    notifier.notify(UpdateMessage::ProjectUpdated {
        project_id: "proj123".to_string(),
    });
}

#[tokio::test]
async fn test_all_message_types_are_cloneable() {
    let messages = vec![
        UpdateMessage::NoteCreated {
            note_id: "n1".to_string(),
        },
        UpdateMessage::NoteUpdated {
            note_id: "n2".to_string(),
        },
        UpdateMessage::NoteDeleted {
            note_id: "n3".to_string(),
        },
        UpdateMessage::ProjectCreated {
            project_id: "p1".to_string(),
        },
        UpdateMessage::ProjectUpdated {
            project_id: "p2".to_string(),
        },
        UpdateMessage::ProjectDeleted {
            project_id: "p3".to_string(),
        },
        UpdateMessage::RepoCreated {
            repo_id: "r1".to_string(),
        },
        UpdateMessage::RepoUpdated {
            repo_id: "r2".to_string(),
        },
        UpdateMessage::RepoDeleted {
            repo_id: "r3".to_string(),
        },
        UpdateMessage::TaskListCreated {
            task_list_id: "tl1".to_string(),
        },
        UpdateMessage::TaskListUpdated {
            task_list_id: "tl2".to_string(),
        },
        UpdateMessage::TaskListDeleted {
            task_list_id: "tl3".to_string(),
        },
        task_created_message(),
        task_updated_message(),
        task_deleted_message(),
    ];

    // All should clone without error
    for msg in &messages {
        let _cloned = msg.clone();
    }
}

#[tokio::test]
async fn test_messages_are_serializable() {
    let msg = task_created_message();

    // Should serialize to JSON
    let json = serde_json::to_string(&msg).unwrap();
    assert!(json.contains("TaskCreated"));
    assert!(json.contains("task123"));

    // Should deserialize back
    let deserialized: UpdateMessage = serde_json::from_str(&json).unwrap();
    assert_eq!(deserialized, msg);
}

#[test]
fn test_task_created_carries_targeting_fields() {
    let msg = task_created_message();

    let json = serde_json::to_value(&msg).unwrap();
    let data = &json["data"];

    assert_eq!(data["task_id"], "task123", "got: {json}");
    assert_eq!(data["list_id"], "list123", "got: {json}");
    assert_eq!(data["status"], "in_progress", "got: {json}");
    assert!(data["parent_id"].is_null(), "got: {json}");
    assert_eq!(data["task"]["id"], "task123", "got: {json}");
    assert_eq!(data["task"]["title"], "Sample task", "got: {json}");

    let deserialized: UpdateMessage = serde_json::from_value(json).unwrap();
    assert_eq!(deserialized, msg);
}

#[test]
fn test_task_updated_carries_targeting_fields() {
    let msg = task_updated_message();

    let json = serde_json::to_value(&msg).unwrap();
    let data = &json["data"];

    assert_eq!(data["task_id"], "task123", "got: {json}");
    assert_eq!(data["list_id"], "list123", "got: {json}");
    assert_eq!(data["status"], "in_progress", "got: {json}");
    assert!(data["parent_id"].is_null(), "got: {json}");
    assert_eq!(data["task"]["id"], "task123", "got: {json}");

    let deserialized: UpdateMessage = serde_json::from_value(json).unwrap();
    assert_eq!(deserialized, msg);
}

#[test]
fn test_task_deleted_carries_targeting_fields_without_task() {
    let msg = task_deleted_message();

    let json = serde_json::to_value(&msg).unwrap();
    let data = &json["data"];

    assert_eq!(data["task_id"], "task123", "got: {json}");
    assert_eq!(data["list_id"], "list123", "got: {json}");
    assert_eq!(data["status"], "in_progress", "got: {json}");
    assert_eq!(data["parent_id"], "parent1", "got: {json}");
    assert!(data.get("task").is_none(), "got: {json}");

    let deserialized: UpdateMessage = serde_json::from_value(json).unwrap();
    assert_eq!(deserialized, msg);
}

/// The frontend mirror declares the task variants with `task_id` only.
/// Serde must ignore the new fields so an old mirror keeps parsing new messages.
#[test]
fn test_task_id_only_mirror_ignores_extra_fields() {
    #[derive(serde::Deserialize)]
    struct TaskIdOnlyMirror {
        task_id: String,
    }

    let json = serde_json::json!({
        "task_id": "task123",
        "list_id": "list123",
        "status": "in_progress",
        "parent_id": "parent1",
        "task": { "id": "task123", "title": "Sample task" }
    });

    let mirror: TaskIdOnlyMirror = serde_json::from_value(json).unwrap();
    assert_eq!(mirror.task_id, "task123");
}

#[test]
fn test_update_state_changed_carries_status_and_optional_version() {
    let msg = UpdateMessage::UpdateStateChanged {
        status: UpdateStatus::Available,
        version: Some("0.9.0".to_string()),
    };

    let json = serde_json::to_string(&msg).unwrap();

    // The typed status must keep the wire text the SPA already parses.
    assert!(
        json.contains("\"type\":\"UpdateStateChanged\",\"data\":{\"status\":\"available\""),
        "got: {json}"
    );
    assert!(json.contains("\"version\":\"0.9.0\""), "got: {json}");

    let deserialized: UpdateMessage = serde_json::from_str(&json).unwrap();
    assert_eq!(deserialized, msg);
}

#[tokio::test]
async fn test_subscriber_receives_multiple_messages_in_order() {
    let notifier = ChangeNotifier::new();
    let mut sub = notifier.subscribe();

    let msg1 = UpdateMessage::NoteCreated {
        note_id: "note1".to_string(),
    };
    let msg2 = UpdateMessage::NoteUpdated {
        note_id: "note2".to_string(),
    };
    let msg3 = UpdateMessage::NoteDeleted {
        note_id: "note3".to_string(),
    };

    notifier.notify(msg1.clone());
    notifier.notify(msg2.clone());
    notifier.notify(msg3.clone());

    assert_eq!(sub.recv().await.unwrap(), msg1);
    assert_eq!(sub.recv().await.unwrap(), msg2);
    assert_eq!(sub.recv().await.unwrap(), msg3);
}

#[tokio::test]
async fn test_late_subscriber_does_not_receive_old_messages() {
    let notifier = ChangeNotifier::new();

    // Send message before subscribing
    notifier.notify(UpdateMessage::ProjectCreated {
        project_id: "old_project".to_string(),
    });

    // Subscribe after message sent
    let mut sub = notifier.subscribe();

    // Send new message
    let new_msg = UpdateMessage::ProjectUpdated {
        project_id: "new_project".to_string(),
    };
    notifier.notify(new_msg.clone());

    // Should only receive new message, not old one
    let received = sub.recv().await.unwrap();
    assert_eq!(received, new_msg);

    // No more messages should be available
    assert!(sub.try_recv().is_err());
}
