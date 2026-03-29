#[derive(Debug, Default, Clone)]
pub struct JobContext {
    pub job_id: String,
}

impl JobContext {
    pub fn new(job_id: String) -> Self {
        Self { job_id }
    }
}
