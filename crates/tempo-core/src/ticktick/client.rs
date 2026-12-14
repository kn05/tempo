use std::time::Duration;

use chrono::{DateTime, Utc};
use reqwest::Client;
use serde::{Deserialize, Deserializer, Serialize};
use thiserror::Error;

pub const TICKTICK_API_BASE: &str = "https://api.ticktick.com/open/v1";
pub const TICKTICK_FOCUS_TYPE_POMODORO: i32 = 0;
pub const TICKTICK_FOCUS_TYPE_TIMING: i32 = 1;

fn deserialize_null_default<'de, D, T>(deserializer: D) -> Result<T, D::Error>
where
    T: Default + Deserialize<'de>,
    D: Deserializer<'de>,
{
    let opt = Option::deserialize(deserializer)?;
    Ok(opt.unwrap_or_default())
}

#[derive(Debug, Error)]
pub enum TickTickError {
    #[error("HTTP request failed: {0}")]
    Http(#[from] reqwest::Error),
    #[error("TickTick API returned HTTP {status}: {body}")]
    Api { status: u16, body: String },
}

impl TickTickError {
    pub fn is_unauthorized(&self) -> bool {
        matches!(self, Self::Api { status: 401, .. })
    }

    pub fn is_not_found(&self) -> bool {
        matches!(self, Self::Api { status: 404, .. })
    }

    pub fn is_move_fallback_status(&self) -> bool {
        matches!(
            self,
            Self::Api {
                status: 400 | 404 | 405 | 422,
                ..
            }
        )
    }

    pub fn is_retryable(&self) -> bool {
        match self {
            Self::Http(_) => true,
            Self::Api { status, .. } => *status == 429 || *status >= 500,
        }
    }

    pub fn sanitized_message(&self) -> String {
        let raw = match self {
            Self::Http(err) => {
                if err.is_timeout() {
                    "TickTick API 요청 시간이 초과되었습니다.".to_string()
                } else if err.is_connect() {
                    "TickTick 서버에 연결할 수 없습니다 (오프라인 상태 확인).".to_string()
                } else {
                    format!("네트워크 오류: {err}")
                }
            }
            Self::Api { status: 401, .. } => {
                "TickTick 인증이 만료되었거나 유효하지 않습니다 (HTTP 401).".to_string()
            }
            Self::Api { status: 429, .. } => {
                "TickTick API 요청 한도를 초과했습니다 (HTTP 429). 잠시 후 자동 재시도합니다."
                    .to_string()
            }
            Self::Api { status, body } => {
                let snippet: String = body.trim().chars().take(180).collect();
                if snippet.is_empty() {
                    format!("TickTick API 오류 (HTTP {status})")
                } else {
                    format!("TickTick API 오류 (HTTP {status}): {snippet}")
                }
            }
        };
        raw.chars().take(240).collect()
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TickTickProjectDto {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub color: Option<String>,
    #[serde(default, deserialize_with = "deserialize_null_default")]
    pub sort_order: i64,
    #[serde(default, deserialize_with = "deserialize_null_default")]
    pub closed: bool,
    #[serde(default)]
    pub view_mode: Option<String>,
    #[serde(default)]
    pub kind: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TickTickTagDto {
    pub name: String,
    #[serde(default)]
    pub label: Option<String>,
    #[serde(default)]
    pub color: Option<String>,
    #[serde(default, deserialize_with = "deserialize_null_default")]
    pub sort_order: i64,
    #[serde(rename = "type", default, deserialize_with = "deserialize_null_default")]
    pub tag_type: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TickTickProjectDataDto {
    #[serde(default)]
    pub project: Option<TickTickProjectDto>,
    #[serde(default, deserialize_with = "deserialize_null_default")]
    pub tasks: Vec<TickTickTaskDto>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TickTickTaskDto {
    pub id: String,
    pub project_id: String,
    #[serde(default)]
    pub parent_id: Option<String>,
    pub title: String,
    #[serde(default)]
    pub content: Option<String>,
    #[serde(default, deserialize_with = "deserialize_null_default")]
    pub tags: Vec<String>,
    #[serde(default, deserialize_with = "deserialize_null_default")]
    pub status: i64,
    #[serde(default)]
    pub completed_time: Option<String>,
    #[serde(default)]
    pub start_date: Option<String>,
    #[serde(default)]
    pub due_date: Option<String>,
    #[serde(default)]
    pub time_zone: Option<String>,
    #[serde(default)]
    pub is_all_day: Option<bool>,
}

impl TickTickTaskDto {
    /// Returns the effective TickTick task status (`0` = open, `2` = completed, `-1` = abandoned).
    /// Treats tasks with a non-empty `completedTime` as completed even if `status` was omitted.
    pub fn effective_status(&self) -> i64 {
        if self.status != 0 {
            self.status
        } else if self
            .completed_time
            .as_deref()
            .is_some_and(|s| !s.trim().is_empty())
        {
            2
        } else {
            0
        }
    }

    pub fn is_open(&self) -> bool {
        self.effective_status() == 0
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CreateTaskRequest {
    pub title: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub project_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub parent_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub content: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub start_date: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub due_date: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub time_zone: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub is_all_day: Option<bool>,
    #[serde(skip_serializing_if = "Vec::is_empty", default)]
    pub tags: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateTaskRequest {
    pub id: String,
    pub project_id: String,
    pub title: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub content: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub start_date: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub due_date: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub time_zone: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub is_all_day: Option<bool>,
    /// Always serialize `tags` (including `[]`) so removing all tags locally clears them remotely.
    pub tags: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MoveTaskItem {
    pub from_project_id: String,
    pub to_project_id: String,
    pub task_id: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TaskFilterRequest {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub project_ids: Option<Vec<String>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub status: Option<Vec<i64>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub start_date: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub end_date: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CreateFocusRequest {
    #[serde(rename = "type")]
    pub focus_type: i32,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub task_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
    pub start_time: String,
    pub end_time: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pause_duration: Option<i32>,
    pub duration: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TickTickFocusDto {
    pub id: String,
    #[serde(rename = "type", default)]
    pub focus_type: Option<i32>,
    #[serde(default)]
    pub task_id: Option<String>,
    #[serde(default)]
    pub note: Option<String>,
    #[serde(default)]
    pub status: Option<i32>,
    #[serde(default)]
    pub start_time: Option<String>,
    #[serde(default)]
    pub end_time: Option<String>,
    #[serde(default)]
    pub pause_duration: Option<i32>,
    #[serde(default)]
    pub duration: Option<i64>,
}

/// Formats a Unix millisecond timestamp into TickTick's expected `yyyy-MM-dd'T'HH:mm:ss+0000` string.
pub fn format_ticktick_timestamp(ts_ms: i64) -> String {
    DateTime::<Utc>::from_timestamp_millis(ts_ms)
        .unwrap_or_else(Utc::now)
        .format("%Y-%m-%dT%H:%M:%S+0000")
        .to_string()
}

pub fn build_default_http_client() -> Client {
    Client::builder()
        .connect_timeout(Duration::from_secs(10))
        .timeout(Duration::from_secs(20))
        .build()
        .unwrap_or_else(|_| Client::new())
}

pub struct TickTickClient {
    http: Client,
    base_url: String,
    access_token: String,
}

impl TickTickClient {
    pub fn new(access_token: impl Into<String>) -> Self {
        Self::with_base_url(TICKTICK_API_BASE, access_token)
    }

    pub fn with_base_url(base_url: impl Into<String>, access_token: impl Into<String>) -> Self {
        Self::with_http_client(build_default_http_client(), base_url, access_token)
    }

    pub fn with_http_client(
        http: Client,
        base_url: impl Into<String>,
        access_token: impl Into<String>,
    ) -> Self {
        Self {
            http,
            base_url: base_url.into().trim_end_matches('/').to_string(),
            access_token: access_token.into(),
        }
    }

    pub async fn list_projects(&self) -> Result<Vec<TickTickProjectDto>, TickTickError> {
        let resp = self
            .http
            .get(format!("{}/project", self.base_url))
            .bearer_auth(&self.access_token)
            .send()
            .await?;
        Self::decode_json(resp).await
    }

    pub async fn list_tags(&self) -> Result<Vec<TickTickTagDto>, TickTickError> {
        let resp = self
            .http
            .get(format!("{}/tag", self.base_url))
            .bearer_auth(&self.access_token)
            .send()
            .await?;
        Self::decode_json(resp).await
    }

    pub async fn get_project_data(
        &self,
        project_id: &str,
    ) -> Result<TickTickProjectDataDto, TickTickError> {
        let resp = self
            .http
            .get(format!("{}/project/{project_id}/data", self.base_url))
            .bearer_auth(&self.access_token)
            .send()
            .await?;
        Self::decode_json(resp).await
    }

    pub async fn get_inbox_data(&self) -> Result<TickTickProjectDataDto, TickTickError> {
        self.get_project_data("inbox").await
    }

    pub async fn filter_tasks(
        &self,
        filter: &TaskFilterRequest,
    ) -> Result<Vec<TickTickTaskDto>, TickTickError> {
        let resp = self
            .http
            .post(format!("{}/task/filter", self.base_url))
            .bearer_auth(&self.access_token)
            .json(filter)
            .send()
            .await?;
        Self::decode_json(resp).await
    }

    pub async fn get_task(
        &self,
        project_id: &str,
        task_id: &str,
    ) -> Result<TickTickTaskDto, TickTickError> {
        let resp = self
            .http
            .get(format!(
                "{}/project/{project_id}/task/{task_id}",
                self.base_url
            ))
            .bearer_auth(&self.access_token)
            .send()
            .await?;
        Self::decode_json(resp).await
    }

    pub async fn create_task(
        &self,
        payload: &CreateTaskRequest,
    ) -> Result<TickTickTaskDto, TickTickError> {
        let resp = self
            .http
            .post(format!("{}/task", self.base_url))
            .bearer_auth(&self.access_token)
            .json(payload)
            .send()
            .await?;
        Self::decode_json(resp).await
    }

    pub async fn update_task(
        &self,
        task_id: &str,
        payload: &UpdateTaskRequest,
    ) -> Result<TickTickTaskDto, TickTickError> {
        let resp = self
            .http
            .post(format!("{}/task/{task_id}", self.base_url))
            .bearer_auth(&self.access_token)
            .json(payload)
            .send()
            .await?;
        Self::decode_json(resp).await
    }

    pub async fn move_tasks(&self, items: &[MoveTaskItem]) -> Result<(), TickTickError> {
        let resp = self
            .http
            .post(format!("{}/task/move", self.base_url))
            .bearer_auth(&self.access_token)
            .json(items)
            .send()
            .await?;
        let status = resp.status();
        if !status.is_success() {
            let body = resp.text().await.unwrap_or_default();
            return Err(TickTickError::Api {
                status: status.as_u16(),
                body,
            });
        }
        Ok(())
    }

    pub async fn complete_task(
        &self,
        project_id: &str,
        task_id: &str,
    ) -> Result<(), TickTickError> {
        let resp = self
            .http
            .post(format!(
                "{}/project/{project_id}/task/{task_id}/complete",
                self.base_url
            ))
            .bearer_auth(&self.access_token)
            .send()
            .await?;
        let status = resp.status();
        if !status.is_success() {
            let body = resp.text().await.unwrap_or_default();
            return Err(TickTickError::Api {
                status: status.as_u16(),
                body,
            });
        }
        Ok(())
    }

    pub async fn delete_task(
        &self,
        project_id: &str,
        task_id: &str,
    ) -> Result<(), TickTickError> {
        let resp = self
            .http
            .delete(format!(
                "{}/project/{project_id}/task/{task_id}",
                self.base_url
            ))
            .bearer_auth(&self.access_token)
            .send()
            .await?;
        let status = resp.status();
        if !status.is_success() {
            let body = resp.text().await.unwrap_or_default();
            return Err(TickTickError::Api {
                status: status.as_u16(),
                body,
            });
        }
        Ok(())
    }

    pub async fn create_focus(
        &self,
        payload: &CreateFocusRequest,
    ) -> Result<TickTickFocusDto, TickTickError> {
        let resp = self
            .http
            .post(format!("{}/focus", self.base_url))
            .bearer_auth(&self.access_token)
            .json(payload)
            .send()
            .await?;
        Self::decode_json(resp).await
    }

    pub async fn get_focus(
        &self,
        focus_id: &str,
        focus_type: i32,
    ) -> Result<TickTickFocusDto, TickTickError> {
        let resp = self
            .http
            .get(format!("{}/focus/{focus_id}", self.base_url))
            .query(&[("type", focus_type)])
            .bearer_auth(&self.access_token)
            .send()
            .await?;
        Self::decode_json(resp).await
    }

    pub async fn list_focuses(
        &self,
        from: &str,
        to: &str,
        focus_type: Option<i32>,
    ) -> Result<Vec<TickTickFocusDto>, TickTickError> {
        let mut req = self
            .http
            .get(format!("{}/focus", self.base_url))
            .query(&[("from", from), ("to", to)])
            .bearer_auth(&self.access_token);
        if let Some(ft) = focus_type {
            req = req.query(&[("type", ft)]);
        }
        let resp = req.send().await?;
        Self::decode_json(resp).await
    }

    pub async fn delete_focus(
        &self,
        focus_id: &str,
        focus_type: i32,
    ) -> Result<(), TickTickError> {
        let resp = self
            .http
            .delete(format!("{}/focus/{focus_id}", self.base_url))
            .query(&[("type", focus_type)])
            .bearer_auth(&self.access_token)
            .send()
            .await?;
        let status = resp.status();
        if !status.is_success() {
            let body = resp.text().await.unwrap_or_default();
            return Err(TickTickError::Api {
                status: status.as_u16(),
                body,
            });
        }
        Ok(())
    }

    async fn decode_json<T: for<'de> Deserialize<'de>>(
        resp: reqwest::Response,
    ) -> Result<T, TickTickError> {
        let status = resp.status();
        if !status.is_success() {
            let body = resp.text().await.unwrap_or_default();
            return Err(TickTickError::Api {
                status: status.as_u16(),
                body,
            });
        }
        Ok(resp.json::<T>().await?)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formats_ticktick_iso_timestamp() {
        assert_eq!(
            format_ticktick_timestamp(1_700_000_000_000),
            "2023-11-14T22:13:20+0000"
        );
    }

    #[test]
    fn serializes_subtask_request_with_camel_case_fields() {
        let req = CreateTaskRequest {
            title: "[Spec] 수행".into(),
            project_id: Some("proj1".into()),
            parent_id: Some("parent1".into()),
            content: None,
            start_date: Some("2026-11-24T09:00:00+0000".into()),
            due_date: Some("2026-11-24T10:00:00+0000".into()),
            time_zone: Some("Asia/Seoul".into()),
            is_all_day: Some(false),
            tags: vec!["tempo".into()],
        };
        let value = serde_json::to_value(&req).unwrap();
        assert_eq!(value["projectId"], "proj1");
        assert_eq!(value["parentId"], "parent1");
        assert_eq!(value["isAllDay"], false);
        assert!(value.get("content").is_none());
    }

    #[test]
    fn deserializes_live_ticktick_shapes_with_omitted_and_null_fields() {
        let project: TickTickProjectDto = serde_json::from_str(
            r#"{"id":"p1","name":"Study","color":null,"sortOrder":null,"closed":null}"#,
        )
        .unwrap();
        assert_eq!(project.id, "p1");
        assert!(!project.closed);
        assert_eq!(project.sort_order, 0);

        let inbox: TickTickProjectDataDto =
            serde_json::from_str(r#"{"tasks":[],"columns":[]}"#).unwrap();
        assert!(inbox.project.is_none());
        assert!(inbox.tasks.is_empty());

        let tag: TickTickTagDto =
            serde_json::from_str(r#"{"name":"dev","label":"Dev","sortOrder":1,"type":0}"#)
                .unwrap();
        assert_eq!(tag.name, "dev");
        assert_eq!(tag.label.as_deref(), Some("Dev"));
    }

    #[test]
    fn serializes_update_and_move_requests_preserving_empty_tags() {
        let update = UpdateTaskRequest {
            id: "task-1".into(),
            project_id: "proj-2".into(),
            title: "Updated title".into(),
            content: Some("Logged by tempo (00:30:00)".into()),
            start_date: Some("2026-11-24T09:00:00+0000".into()),
            due_date: Some("2026-11-24T09:30:00+0000".into()),
            time_zone: Some("Asia/Seoul".into()),
            is_all_day: Some(false),
            tags: vec![],
        };
        let value = serde_json::to_value(&update).unwrap();
        assert_eq!(value["id"], "task-1");
        assert_eq!(value["projectId"], "proj-2");
        assert_eq!(value["tags"], serde_json::json!([]));

        let move_item = MoveTaskItem {
            from_project_id: "proj-1".into(),
            to_project_id: "proj-2".into(),
            task_id: "task-1".into(),
        };
        let move_val = serde_json::to_value(&move_item).unwrap();
        assert_eq!(move_val["fromProjectId"], "proj-1");
        assert_eq!(move_val["toProjectId"], "proj-2");
        assert_eq!(move_val["taskId"], "task-1");
    }

    #[test]
    fn serializes_focus_timing_request_and_deserializes_response() {
        let req = CreateFocusRequest {
            focus_type: TICKTICK_FOCUS_TYPE_TIMING,
            task_id: Some("task-42".into()),
            note: Some("Timeline focus block".into()),
            start_time: "2026-12-03T09:00:00+0000".into(),
            end_time: "2026-12-03T09:35:00+0000".into(),
            pause_duration: None,
            duration: 2100,
        };
        let value = serde_json::to_value(&req).unwrap();
        assert_eq!(value["type"], 1);
        assert_eq!(value["taskId"], "task-42");
        assert_eq!(value["note"], "Timeline focus block");
        assert_eq!(value["startTime"], "2026-12-03T09:00:00+0000");
        assert_eq!(value["endTime"], "2026-12-03T09:35:00+0000");
        assert_eq!(value["duration"], 2100);
        assert!(value.get("pauseDuration").is_none());

        let dto: TickTickFocusDto = serde_json::from_str(
            r#"{"id":"focus-1","type":1,"taskId":"task-42","note":"Timeline focus block","status":2,"duration":2100}"#,
        )
        .unwrap();
        assert_eq!(dto.id, "focus-1");
        assert_eq!(dto.focus_type, Some(1));
        assert_eq!(dto.duration, Some(2100));
    }

    #[test]
    fn task_dto_treats_completed_time_and_non_zero_status_as_not_open() {
        let completed_by_time: TickTickTaskDto = serde_json::from_str(
            r#"{"id":"t1","projectId":"p1","title":"Done","completedTime":"2026-12-14T10:00:00.000+0000"}"#,
        )
        .unwrap();
        assert_eq!(completed_by_time.effective_status(), 2);
        assert!(!completed_by_time.is_open());

        let abandoned: TickTickTaskDto = serde_json::from_str(
            r#"{"id":"t2","projectId":"p1","title":"WontDo","status":-1}"#,
        )
        .unwrap();
        assert_eq!(abandoned.effective_status(), -1);
        assert!(!abandoned.is_open());

        let open: TickTickTaskDto = serde_json::from_str(
            r#"{"id":"t3","projectId":"p1","title":"Open","status":0,"completedTime":""}"#,
        )
        .unwrap();
        assert_eq!(open.effective_status(), 0);
        assert!(open.is_open());
    }
}
