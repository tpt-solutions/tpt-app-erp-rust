//! The job list shared by the invoicing and my-jobs screens. Both read `GET /fsm/jobs`, which the server answers
//! as `{"jobs": [...]}`: every job for an office or dispatch role, and only a technician's own jobs for a
//! technician. The job shape is the one the schedule board reads ([`crate::schedule::Job`]).

use serde::Deserialize;
use tpt_app_erp_core::api::ApiError;

use crate::schedule::Job;

/// The job list answer.
#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct JobList {
    pub jobs: Vec<Job>,
}

/// Decode the job list.
pub fn decode(text: &str) -> Result<JobList, ApiError> {
    serde_json::from_str(text).map_err(|e| ApiError::Decode(e.to_string()))
}

/// One line for a job: its id, its description, its window and its status.
pub fn job_text(job: &Job) -> String {
    format!(
        "{}: {} ({} to {}), {}",
        job.id, job.description, job.window_start, job.window_end, job.status
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_job_list_decodes_each_job() {
        let text = r#"{"jobs":[{"id":"j1","description":"Pump service","window_start":"2026-12-16T09:00:00","window_end":"2026-12-16T11:00:00","technician":"tom","status":"completed"}]}"#;
        let list = decode(text).expect("the server shape decodes");
        assert_eq!(list.jobs[0].id, "j1");
        assert!(job_text(&list.jobs[0]).contains("Pump service"));
    }

    #[test]
    fn a_malformed_list_is_a_decode_error_not_a_panic() {
        assert!(matches!(decode("not json"), Err(ApiError::Decode(_))));
    }
}
