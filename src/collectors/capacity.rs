#[derive(serde::Serialize, serde::Deserialize, Clone, Copy)]
pub struct Capacity {
    pub available: f64,
    pub used_percent: f64,
    pub free_percent: f64,
}
